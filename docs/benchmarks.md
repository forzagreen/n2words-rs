# Benchmarks: Rust vs JavaScript

How this crate compares with [n2words](https://www.npmjs.com/package/n2words),
the JavaScript library it ports. Both produce the same words from the same
inputs, so the comparison is only about speed and memory.

## Summary

- **The command-line tool is where Rust helps most.** It starts in about 2 ms
  instead of about 48 ms (21× faster), spells a million numbers piped through
  stdin 2.2× faster, and stays under 3 MiB of memory where Node.js uses 49 to
  87 MiB (19 to 33× less).
- **As a library, the two are close.** After V8 has warmed up, Rust is 1.11×
  faster on the geometric mean of the workloads below, with a wide spread:
  2.75× faster on Chinese, 1.83× on the full mixed fixture set, but about 2×
  *slower* on small English cardinals and ordinals. V8 handles the short-lived
  strings and integers these conversions create very efficiently, and the port
  keeps the JavaScript library's structure, which allocates freely.

## Results

Measured on Intel Xeon @ 2.10 GHz (4 cores, Linux), with n2words 0.1.1 built by
rustc 1.97.0, and n2words 6.4.0 on Node.js 22.23.5.

### Library throughput

In-process, after a warm-up, fastest of 21 samples. Lower ns/call is better;
a speed-up above 1× means Rust is faster.

| Workload | Calls | JavaScript ns/call | Rust ns/call | Rust speed-up | Same words |
| --- | ---: | ---: | ---: | ---: | :---: |
| en-US cardinal 0..10k | 10,000 | 124.9 | 229.4 | **0.54×** | yes |
| en-US cardinal, 13-30 digit strings | 1,000 | 1,554.7 | 1,533.4 | **1.01×** | yes |
| en-US ordinal 1..10k | 10,000 | 108.6 | 233.1 | **0.47×** | yes |
| en-US currency 0.00..99.99 | 10,000 | 445.9 | 333.5 | **1.34×** | yes |
| fr-FR cardinal 0..10k | 10,000 | 241.8 | 224.4 | **1.08×** | yes |
| de-DE cardinal 0..10k | 10,000 | 93.9 | 133.9 | **0.70×** | yes |
| ru-RU cardinal 0..10k | 10,000 | 259.0 | 172.5 | **1.50×** | yes |
| ar-SA cardinal 0..10k | 10,000 | 503.5 | 448.7 | **1.12×** | yes |
| ja-JP cardinal 0..10k | 10,000 | 112.9 | 82.6 | **1.37×** | yes |
| zh-Hans-CN cardinal 0..10k | 10,000 | 256.2 | 93.1 | **2.75×** | yes |
| all fixtures (72 locales, 3 forms) | 14,767 | 474.0 | 259.1 | **1.83×** | no¹ |
| **Geometric mean** | | | | **1.11×** | |

¹ The fixtures in this repository carry corrections newer than the npm
release (Turkish and Azerbaijani ordinals, Serbian hundreds, ...), so 148 of
the 14,767 outputs differ. The time per call is unaffected.

### Command-line tool

Both CLIs take the same flags. Output goes to a file, as in
`seq 1 1000000 | n2words -l en-US > out.txt`.

| Task | JavaScript | Rust | Rust speed-up | Same output |
| --- | ---: | ---: | ---: | :---: |
| `n2words 42 -l en-US` (one start-up) | 47.7 ms | 2.2 ms | **21.32×** | yes |
| 1,000,000 values through stdin | 2,266 ms | 1,016 ms | **2.23×** | yes |
| Peak memory, one value | 48.9 MiB | 2.5 MiB | **19.30×** less | |
| Peak memory, 1,000,000 values | 86.8 MiB | 2.7 MiB | **32.55×** less | |

## Method

- **Same work on both sides.** [`benches/vs_js.rs`](../benches/vs_js.rs) and
  [`benches/js/bench.mjs`](../benches/js/bench.mjs) build the same inputs from
  the same formulas: integers 0 to 9,999, 1,000 integers of 13 to 30 digits
  passed as strings, amounts 0.00 to 99.99 as floats, and every case of every
  file in `tests/fixtures` with its options. Rust calls each language's typed
  functions (`en_us::to_cardinal`), or `Language::form(..).convert` for the
  fixtures; JavaScript calls the matching module's `toCardinal`.
- **Same words.** Each side hashes its outputs (FNV-1a over the UTF-8 text), and
  the report shows whether the hashes match.
- **Same timing.** Inputs and options are prepared before timing. Each workload
  warms up for at least 0.5 s, so V8 has optimized the code, then runs 21
  samples of at least 0.1 s each. The fastest sample is reported, since it is
  the one least disturbed by the rest of the machine. Process start-up is not
  included.
- **CLI.** Start-up is the median of 30 runs and bulk the median of 5. Peak
  memory is the process's own `VmHWM` from `/proc`, read once it has finished
  its input, so it is measured on Linux only.

Results depend on the machine, so run the benchmark yourself before relying on
a figure; the ratios are more stable than the absolute times.

## Reproducing

You need a Rust toolchain and Node.js 22 or newer.

```bash
(cd benches/js && npm ci)
node benches/compare.mjs
```

This prints the tables above as Markdown. Each half also runs on its own:

```bash
cargo bench --bench vs_js
```

```bash
(cd benches/js && node bench.mjs)
```
