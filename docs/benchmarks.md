# Benchmarks: Rust vs JavaScript

How this crate compares with [n2words](https://www.npmjs.com/package/n2words),
the JavaScript library it ports. Both produce the same words from the same
inputs, so the comparison is only about speed and memory.

## Summary

- **The library is 2.3× faster** on the geometric mean of the workloads below,
  and faster on every one of them: from 1.6× (Japanese) to 3.3× (Chinese), and
  2.4× on the full mixed set of 14,767 fixture cases across all 72 locales.
- **The command-line tool is 9.4× faster on a million numbers**, starts in
  2.4 ms instead of 56 ms (23×), and stays under 3 MiB of memory where Node.js
  uses 49 to 86 MiB (18 to 29× less).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/bench-cli-dark.svg">
  <img alt="Time to spell 1,000,000 numbers with the CLI: n2words (Rust) 0.23s, n2words (JavaScript) 2.1s" src="assets/bench-cli.svg" width="720">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/bench-library-dark.svg">
  <img alt="Library speed-up of Rust over JavaScript per workload, from 3.3× (zh-Hans-CN cardinal) to 1.6× (ja-JP cardinal); JavaScript = 1×" src="assets/bench-library.svg" width="720">
</picture>

## Results

Measured on Intel Xeon @ 2.10 GHz (4 cores, Linux), with n2words 0.1.1 built by
rustc 1.97.0, and n2words 6.4.0 on Node.js 22.23.5.

### Library throughput

In-process, after a warm-up, fastest of 21 samples. Lower ns/call is better;
a speed-up above 1× means Rust is faster.

| Workload | Calls | JavaScript ns/call | Rust ns/call | Rust speed-up | Same words |
| --- | ---: | ---: | ---: | ---: | :---: |
| en-US cardinal 0..10k | 10,000 | 139.6 | 45.8 | **3.05×** | yes |
| en-US cardinal, 13-30 digit strings | 1,000 | 1,486.3 | 554.4 | **2.68×** | yes |
| en-US ordinal 1..10k | 10,000 | 108.2 | 46.5 | **2.33×** | yes |
| en-US currency 0.00..99.99 | 10,000 | 478.0 | 216.0 | **2.21×** | yes |
| fr-FR cardinal 0..10k | 10,000 | 251.3 | 82.1 | **3.06×** | yes |
| de-DE cardinal 0..10k | 10,000 | 94.7 | 49.5 | **1.91×** | yes |
| ru-RU cardinal 0..10k | 10,000 | 263.1 | 138.4 | **1.90×** | yes |
| ar-SA cardinal 0..10k | 10,000 | 515.7 | 313.4 | **1.65×** | yes |
| ja-JP cardinal 0..10k | 10,000 | 90.5 | 56.4 | **1.60×** | yes |
| zh-Hans-CN cardinal 0..10k | 10,000 | 193.5 | 59.2 | **3.27×** | yes |
| all fixtures (72 locales, 3 forms) | 14,767 | 435.4 | 179.3 | **2.43×** | no¹ |
| **Geometric mean** | | | | **2.31×** | |

¹ The fixtures in this repository carry corrections newer than the npm
release (Turkish and Azerbaijani ordinals, Serbian hundreds, ...), so 148 of
the 14,767 outputs differ. The time per call is unaffected.

### Command-line tool

Both CLIs take the same flags. Output goes to a file, as in
`seq 1 1000000 | n2words -l en-US > out.txt`.

| Task | JavaScript | Rust | Rust advantage | Same output |
| --- | ---: | ---: | ---: | :---: |
| `n2words 42 -l en-US` (one start-up) | 55.7 ms | 2.4 ms | **23.19×** faster | yes |
| 1,000,000 values through stdin | 2,124 ms | 226 ms | **9.42×** faster | yes |
| Peak memory, one value | 48.5 MiB | 2.7 MiB | **18.05×** less | |
| Peak memory, 1,000,000 values | 86.2 MiB | 2.9 MiB | **29.43×** less | |

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/bench-startup-dark.svg">
  <img alt="CLI start-up time: n2words (Rust) 2.4ms, n2words (JavaScript) 55.7ms" src="assets/bench-startup.svg" width="720">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/bench-memory-dark.svg">
  <img alt="CLI peak memory over 1,000,000 numbers: n2words (Rust) 2.9 MiB, n2words (JavaScript) 86.2 MiB" src="assets/bench-memory.svg" width="720">
</picture>

## Where the speed comes from

A straight port of the JavaScript code was *slower* than V8 on the simplest
workloads (about 2× on small English numbers), because it built words the
JavaScript way: many short-lived strings. V8 allocates those almost for free;
in Rust each one is a trip to the allocator. Three changes fixed that, with no
change to any output:

- **No `format!` on the hot path.** Joining words with `format!` went through
  the formatting machinery and grew its buffer several times, which cost more
  than the conversion itself. The crate-internal `cat!` macro joins the pieces
  into one string allocated at its exact length.
- **One buffer per result.** Builders start with room for a typical result
  instead of growing from empty, the cardinal result is built in the buffer
  that spelled the number instead of being copied into a second one. The
  English and German segment builders append to the caller's buffer instead of
  returning their own strings, French builds each segment in one buffer
  instead of joining a list, and Arabic keeps its fixed words borrowed (`Cow`)
  instead of copying each one.
- **A buffered CLI.** The CLI wrote each line straight to stdout. It now
  buffers its output and flushes whenever its input runs dry, so a million
  values take a few large writes, while a program that feeds it one value at a
  time still gets each answer at once.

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
node benches/compare.mjs --charts
```

This prints the tables above as Markdown and, with `--charts`, saves the
results to `docs/assets/benchmarks.json` and redraws the charts. To redraw the
charts from saved results without re-running the benchmark:

```bash
node benches/charts.mjs
```

Each half of the library benchmark also runs on its own:

```bash
cargo bench --bench vs_js
```

```bash
(cd benches/js && node bench.mjs)
```
