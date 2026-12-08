//! Throughput benchmark against the JavaScript library.
//!
//! `benches/js/bench.mjs` runs the same workloads, with the same inputs and
//! the same timing method, on the npm `n2words` package; `node
//! benches/compare.mjs` runs both and prints the comparison. Run this one
//! alone with `cargo bench --bench vs_js` (`-- --json` for machine output).
//!
//! Every workload is timed in-process, so neither side pays for process
//! start-up: a warm-up of at least 0.5 s, then 21 samples of at least 0.1 s
//! each, reporting the fastest as nanoseconds per conversion (the fastest
//! sample is the one least disturbed by the rest of the machine). Each workload
//! also prints an FNV-1a hash of its outputs, so the comparison can confirm
//! that both libraries produced the same words.

use n2words::{FormKind, Number, language};
use std::hint::black_box;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const WARMUP: Duration = Duration::from_millis(500);
const SAMPLE: Duration = Duration::from_millis(100);
const SAMPLES: usize = 21;

/// One prepared call: what to convert and how.
type Call = Box<dyn Fn() -> String>;

struct Workload {
    name: &'static str,
    calls: Vec<Call>,
}

/// 0..10 000, the everyday range.
fn small_ints() -> impl Iterator<Item = i64> {
    0..10_000
}

/// 1 000 integers of 13 to 30 digits, as strings, built from the same
/// formula as `bench.mjs`.
fn big_ints() -> Vec<String> {
    (0..1_000u32)
        .map(|i| {
            let len = 13 + i % 18;
            (0..len)
                .map(|k| {
                    let d = (i * 7 + k * 13 + (i * k) % 11) % 10;
                    let d = if k == 0 && d == 0 { 1 } else { d };
                    char::from(b'0' + d as u8)
                })
                .collect()
        })
        .collect()
}

/// 0.00..99.99, two decimals.
fn amounts() -> impl Iterator<Item = f64> {
    (0..10_000).map(|i| f64::from(i) / 100.0)
}

macro_rules! cardinal {
    ($name:literal, $module:ident) => {
        Workload {
            name: $name,
            calls: small_ints()
                .map(|i| Box::new(move || n2words::$module::to_cardinal(i).unwrap()) as Call)
                .collect(),
        }
    };
}

fn workloads() -> Vec<Workload> {
    vec![
        cardinal!("en-US cardinal 0..10k", en_us),
        Workload {
            name: "en-US cardinal, 13-30 digit strings",
            calls: big_ints()
                .into_iter()
                .map(|s| Box::new(move || n2words::en_us::to_cardinal(&s).unwrap()) as Call)
                .collect(),
        },
        Workload {
            name: "en-US ordinal 1..10k",
            calls: small_ints()
                .map(|i| Box::new(move || n2words::en_us::to_ordinal(i + 1).unwrap()) as Call)
                .collect(),
        },
        Workload {
            name: "en-US currency 0.00..99.99",
            calls: amounts()
                .map(|v| Box::new(move || n2words::en_us::to_currency(v).unwrap()) as Call)
                .collect(),
        },
        cardinal!("fr-FR cardinal 0..10k", fr_fr),
        cardinal!("de-DE cardinal 0..10k", de_de),
        cardinal!("ru-RU cardinal 0..10k", ru_ru),
        cardinal!("ar-SA cardinal 0..10k", ar_sa),
        cardinal!("ja-JP cardinal 0..10k", ja_jp),
        cardinal!("zh-Hans-CN cardinal 0..10k", zh_hans_cn),
        fixtures(),
    ]
}

/// Every case of every fixture file (all languages, forms and options),
/// through the by-code API, as the JavaScript side calls each module.
fn fixtures() -> Workload {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .expect("tests/fixtures exists")
        .map(|e| e.expect("readable entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    paths.sort();

    let mut calls: Vec<Call> = Vec::new();
    for path in paths {
        let text = std::fs::read_to_string(&path).expect("readable fixture");
        let fixture: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
        let lang = language(fixture["code"].as_str().unwrap()).expect("known language");
        for kind in FormKind::ALL {
            let Some(cases) = fixture[kind.to_string()].as_array() else {
                continue;
            };
            let form = lang.form(kind).expect("implemented form");
            for case in cases {
                let number = to_number(&case["input"]);
                // Leaked so the options are built once, outside the timing,
                // as the JavaScript side builds its option objects.
                let options: Vec<(&'static str, &'static str)> = case["options"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(k, v)| {
                        let v = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
                        (&*k.clone().leak(), &*v.leak())
                    })
                    .collect();
                calls.push(Box::new(move || form.convert(&number, &options).unwrap()));
            }
        }
    }
    Workload {
        name: "all fixtures (72 locales, 3 forms)",
        calls,
    }
}

fn to_number(value: &serde_json::Value) -> Number<'static> {
    match value {
        serde_json::Value::Number(n) => match (n.as_i64(), n.as_u64()) {
            (Some(i), _) => Number::from(i),
            (_, Some(u)) => Number::from(u),
            _ => Number::from(n.as_f64().unwrap()),
        },
        serde_json::Value::String(s) => Number::from(s.clone()),
        serde_json::Value::Object(o) => Number::from(
            o["bigint"]
                .as_str()
                .unwrap()
                .parse::<num_bigint::BigInt>()
                .unwrap(),
        ),
        other => panic!("unsupported fixture input {other}"),
    }
}

/// FNV-1a (32-bit) over the outputs joined by `\n`, as `bench.mjs` computes it.
fn digest(calls: &[Call]) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for (i, call) in calls.iter().enumerate() {
        let sep: &[u8] = if i == 0 { b"" } else { b"\n" };
        for &b in sep.iter().chain(call().as_bytes()) {
            hash = (hash ^ u32::from(b)).wrapping_mul(0x0100_0193);
        }
    }
    hash
}

fn pass(calls: &[Call]) {
    for call in calls {
        black_box(call());
    }
}

/// Nanoseconds per conversion, from the fastest sample.
fn measure(calls: &[Call]) -> f64 {
    let start = Instant::now();
    let mut passes = 0u32;
    while start.elapsed() < WARMUP {
        pass(calls);
        passes += 1;
    }
    let per_pass = start.elapsed() / passes;
    let reps = (SAMPLE.as_nanos() / per_pass.as_nanos().max(1)).max(1) as u32;

    (0..SAMPLES)
        .map(|_| {
            let t = Instant::now();
            for _ in 0..reps {
                pass(calls);
            }
            t.elapsed().as_nanos() as f64 / f64::from(reps) / calls.len() as f64
        })
        .fold(f64::INFINITY, f64::min)
}

fn main() {
    // `cargo bench` passes `--bench`; only `--json` matters here.
    let json = std::env::args().any(|a| a == "--json");
    if !json {
        println!(
            "{:<40} {:>10} {:>14} {:>10}",
            "workload", "ns/op", "ops/s", "digest"
        );
    }
    for w in workloads() {
        let digest = digest(&w.calls);
        let ns = measure(&w.calls);
        if json {
            println!(
                "{}",
                serde_json::json!({ "name": w.name, "ops": w.calls.len(), "ns": ns, "digest": format!("{digest:08x}") })
            );
        } else {
            println!(
                "{:<40} {:>10.1} {:>14.0} {:>10}",
                w.name,
                ns,
                1e9 / ns,
                format!("{digest:08x}")
            );
        }
    }
}
