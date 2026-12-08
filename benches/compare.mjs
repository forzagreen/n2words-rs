#!/usr/bin/env node
/**
 * Benchmarks n2words (Rust, this crate) against n2words (JavaScript, npm) and
 * prints a Markdown report.
 *
 *   (cd benches/js && npm ci) && node benches/compare.mjs
 *
 * Three views:
 * 1. Library throughput: `cargo bench --bench vs_js` and `benches/js/bench.mjs`
 *    time the same calls on the same inputs, in-process, after a warm-up
 *    (fastest of 21 samples).
 * 2. CLI start-up: one `n2words 42 -l en-US` invocation, median of 30.
 * 3. CLI bulk: 1,000,000 values piped through stdin into a file, median of 5.
 * 4. CLI peak memory, after one value and after the 1,000,000 (Linux only).
 *
 * Every comparison also checks that both sides printed the same words.
 */
import { execFileSync, spawn, spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { closeSync, existsSync, mkdtempSync, openSync, readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import os from 'node:os'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('..', import.meta.url))
const jsDir = join(root, 'benches/js')
const exe = process.platform === 'win32' ? '.exe' : ''
const rustCli = join(root, 'target/release/n2words' + exe)
const jsCli = join(jsDir, 'node_modules/n2words/bin/n2words.js')

if (!existsSync(join(jsDir, 'node_modules/n2words'))) {
  console.error('Install the JavaScript side first: (cd benches/js && npm ci)')
  process.exit(1)
}

const log = msg => process.stderr.write(msg + '\n')
const median = xs => [...xs].sort((a, b) => a - b)[xs.length >> 1]
const ratio = (js, rs) => `**${(js / rs).toFixed(2)}×**`
const fmt = (n, digits = 0) => n.toLocaleString('en-US', { maximumFractionDigits: digits, minimumFractionDigits: digits })
const jsonLines = text => text.trim().split('\n').map(line => JSON.parse(line))

// 1. Library throughput ------------------------------------------------------
log('Library: cargo bench --bench vs_js ...')
const rust = jsonLines(execFileSync('cargo', ['bench', '--quiet', '--bench', 'vs_js', '--', '--json'], { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] }))
log('Library: node benches/js/bench.mjs ...')
const js = jsonLines(execFileSync(process.execPath, ['bench.mjs', '--json'], { cwd: jsDir, encoding: 'utf8' }))

// 2-3. CLI -------------------------------------------------------------------
log('CLI: building the release binary ...')
execFileSync('cargo', ['build', '--quiet', '--release', '--bin', 'n2words'], { cwd: root, stdio: 'inherit' })
const clis = { rust: [rustCli], js: [process.execPath, jsCli] }

const tmp = mkdtempSync(join(os.tmpdir(), 'n2words-bench-'))
const sha = file => createHash('sha256').update(readFileSync(file)).digest('hex')

/** One run with stdout to a file, as in `... | n2words > out.txt`. */
function timeRun ([cmd, ...args], input) {
  const file = join(tmp, 'out.txt')
  const fd = openSync(file, 'w')
  const t = process.hrtime.bigint()
  const r = spawnSync(cmd, args, { input, stdio: ['pipe', fd, 'pipe'], maxBuffer: 1 << 30 })
  const ms = Number(process.hrtime.bigint() - t) / 1e6
  closeSync(fd)
  if (r.status !== 0) throw new Error(`${cmd} exited ${r.status}: ${r.stderr}`)
  return { ms, out: sha(file) }
}

function startup (cli) {
  const args = [...cli, '42', '-l', 'en-US']
  for (let i = 0; i < 3; i++) timeRun(args)
  const runs = Array.from({ length: 30 }, () => timeRun(args))
  return { ms: median(runs.map(r => r.ms)), out: runs[0].out }
}

const BULK = 1_000_000
const bulkInput = Array.from({ length: BULK }, (_, i) => i + 1).join('\n') + '\n'
function bulk (cli) {
  const args = [...cli, '-l', 'en-US']
  timeRun(args, bulkInput)
  const runs = Array.from({ length: 5 }, () => timeRun(args, bulkInput))
  return { ms: median(runs.map(r => r.ms)), out: runs[0].out }
}

/**
 * Peak resident memory in MiB (Linux only, else null): feeds `input` on stdin
 * but holds stdin open, waits until the process has gone quiet, reads its
 * VmHWM from /proc, then lets it exit. VmHWM counts only the program's own
 * memory, unlike a parent's rusage, which also counts the pre-exec fork.
 */
async function peakRss ([cmd, ...args], input) {
  if (process.platform !== 'linux') return null
  const child = spawn(cmd, args, { stdio: ['pipe', 'ignore', 'inherit'] })
  const exited = new Promise(resolve => child.on('exit', resolve))
  child.stdin.write(input)
  const status = `/proc/${child.pid}/status`
  const hwm = () => Number(/VmHWM:\s+(\d+)/.exec(readFileSync(status, 'utf8'))[1])
  let last = -1
  let cpu = -1
  for (;;) {
    await new Promise(resolve => setTimeout(resolve, 250))
    const stat = readFileSync(`/proc/${child.pid}/stat`, 'utf8').split(') ')[1].split(' ')
    const ticks = Number(stat[11]) + Number(stat[12]) // utime + stime
    const kb = hwm()
    if (kb === last && ticks === cpu) break
    last = kb
    cpu = ticks
  }
  child.stdin.end()
  await exited
  return last / 1024
}

log('CLI: start-up ...')
const start = { rust: startup(clis.rust), js: startup(clis.js) }
log(`CLI: ${fmt(BULK)} values through stdin ...`)
const many = { rust: bulk(clis.rust), js: bulk(clis.js) }
log('CLI: peak memory ...')
const mem = {
  startRust: await peakRss([...clis.rust, '-l', 'en-US'], '42\n'),
  startJs: await peakRss([...clis.js, '-l', 'en-US'], '42\n'),
  bulkRust: await peakRss([...clis.rust, '-l', 'en-US'], bulkInput),
  bulkJs: await peakRss([...clis.js, '-l', 'en-US'], bulkInput)
}
rmSync(tmp, { recursive: true })

// Report ---------------------------------------------------------------------
const rustVersion = execFileSync('rustc', ['--version'], { encoding: 'utf8' }).trim()
const jsVersion = JSON.parse(execFileSync(process.execPath, ['-p', 'JSON.stringify(require("./node_modules/n2words/package.json").version)'], { cwd: jsDir, encoding: 'utf8' }))
const crateVersion = /^version = "(.+)"/m.exec(execFileSync('cargo', ['pkgid'], { cwd: root, encoding: 'utf8' }).replace(/.*[#@]/, 'version = "').trim() + '"')[1]
const cpu = os.cpus()[0]?.model.trim() ?? 'unknown CPU'

const out = []
out.push(`Machine: ${cpu}, ${os.cpus().length} cores, ${os.platform()} ${os.release()}`)
out.push(`Rust: n2words ${crateVersion}, ${rustVersion}. JavaScript: n2words ${jsVersion}, Node.js ${process.version}.`)
out.push('')
out.push('### Library throughput (in-process, warmed up, fastest of 21 samples)')
out.push('')
out.push('| Workload | Calls | JavaScript ns/call | Rust ns/call | Rust speed-up | Same words |')
out.push('| --- | ---: | ---: | ---: | ---: | :---: |')
let mismatched = false
for (const r of rust) {
  const j = js.find(x => x.name === r.name)
  const same = j.digest === r.digest
  mismatched ||= !same
  out.push(`| ${r.name} | ${fmt(r.ops)} | ${fmt(j.ns, 1)} | ${fmt(r.ns, 1)} | ${ratio(j.ns, r.ns)} | ${same ? 'yes' : 'no¹'} |`)
}
const geo = Math.exp(rust.reduce((s, r) => s + Math.log(js.find(x => x.name === r.name).ns / r.ns), 0) / rust.length)
out.push(`| **Geometric mean** | | | | **${geo.toFixed(2)}×** | |`)
if (mismatched) {
  out.push('')
  out.push('¹ The fixtures in this repository carry corrections newer than the npm release benchmarked, so a few outputs differ.')
}
out.push('')
out.push('### Command-line tool')
out.push('')
out.push('| Task | JavaScript | Rust | Rust speed-up | Same output |')
out.push('| --- | ---: | ---: | ---: | :---: |')
out.push(`| \`n2words 42 -l en-US\` (one start-up) | ${fmt(start.js.ms, 1)} ms | ${fmt(start.rust.ms, 1)} ms | ${ratio(start.js.ms, start.rust.ms)} | ${start.js.out === start.rust.out ? 'yes' : 'no'} |`)
out.push(`| ${fmt(BULK)} values through stdin | ${fmt(many.js.ms)} ms | ${fmt(many.rust.ms)} ms | ${ratio(many.js.ms, many.rust.ms)} | ${many.js.out === many.rust.out ? 'yes' : 'no'} |`)
if (mem.startRust != null) {
  out.push(`| Peak memory, one value | ${fmt(mem.startJs, 1)} MiB | ${fmt(mem.startRust, 1)} MiB | ${ratio(mem.startJs, mem.startRust)} less | |`)
  out.push(`| Peak memory, ${fmt(BULK)} values | ${fmt(mem.bulkJs, 1)} MiB | ${fmt(mem.bulkRust, 1)} MiB | ${ratio(mem.bulkJs, mem.bulkRust)} less | |`)
}
console.log(out.join('\n'))
