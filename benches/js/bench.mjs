/**
 * The JavaScript half of benches/vs_js.rs: the same workloads, inputs and
 * timing method, run on the npm `n2words` package.
 *
 *   npm install && node bench.mjs [--json]
 *
 * `node ../compare.mjs` runs both halves and prints the comparison.
 */
import { readdirSync, readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { join } from 'node:path'

const WARMUP_MS = 500
const SAMPLE_MS = 100
const SAMPLES = 21

const load = code => import(`n2words/${code}`)

const range = (n, f) => Array.from({ length: n }, (_, i) => f(i))
const smallInts = range(10_000, i => i)
const bigInts = range(1_000, i => {
  const len = 13 + (i % 18)
  let s = ''
  for (let k = 0; k < len; k++) {
    let d = (i * 7 + k * 13 + ((i * k) % 11)) % 10
    if (k === 0 && d === 0) d = 1
    s += d
  }
  return s
})
const amounts = range(10_000, i => i / 100)

async function cardinal (name, code) {
  const { toCardinal } = await load(code)
  return { name, calls: smallInts.map(i => () => toCardinal(i)) }
}

const snakeToCamel = key => key.replace(/_([a-z])/g, (_, c) => c.toUpperCase())
const decode = input => (input !== null && typeof input === 'object' ? BigInt(input.bigint) : input)

async function fixtures () {
  const dir = fileURLToPath(new URL('../../tests/fixtures/', import.meta.url))
  const calls = []
  for (const file of readdirSync(dir).filter(f => f.endsWith('.json')).sort()) {
    const fixture = JSON.parse(readFileSync(join(dir, file), 'utf8'))
    const mod = await load(fixture.code)
    for (const form of ['cardinal', 'ordinal', 'currency']) {
      const fn = mod[`to${form[0].toUpperCase()}${form.slice(1)}`]
      for (const { input, options } of fixture[form] ?? []) {
        const value = decode(input)
        const opts = options && Object.fromEntries(Object.entries(options).map(([k, v]) => [snakeToCamel(k), v]))
        calls.push(opts ? () => fn(value, opts) : () => fn(value))
      }
    }
  }
  return { name: 'all fixtures (72 locales, 3 forms)', calls }
}

async function workloads () {
  const en = await load('en-US')
  return [
    await cardinal('en-US cardinal 0..10k', 'en-US'),
    { name: 'en-US cardinal, 13-30 digit strings', calls: bigInts.map(s => () => en.toCardinal(s)) },
    { name: 'en-US ordinal 1..10k', calls: smallInts.map(i => () => en.toOrdinal(i + 1)) },
    { name: 'en-US currency 0.00..99.99', calls: amounts.map(v => () => en.toCurrency(v)) },
    await cardinal('fr-FR cardinal 0..10k', 'fr-FR'),
    await cardinal('de-DE cardinal 0..10k', 'de-DE'),
    await cardinal('ru-RU cardinal 0..10k', 'ru-RU'),
    await cardinal('ar-SA cardinal 0..10k', 'ar-SA'),
    await cardinal('ja-JP cardinal 0..10k', 'ja-JP'),
    await cardinal('zh-Hans-CN cardinal 0..10k', 'zh-Hans-CN'),
    await fixtures()
  ]
}

/** FNV-1a (32-bit) over the UTF-8 outputs joined by `\n`, as vs_js.rs computes it. */
function digest (calls) {
  const bytes = Buffer.from(calls.map(call => call()).join('\n'), 'utf8')
  let hash = 0x811c9dc5
  for (const b of bytes) hash = Math.imul(hash ^ b, 0x01000193) >>> 0
  return hash.toString(16).padStart(8, '0')
}

let sink = 0
function pass (calls) {
  for (const call of calls) sink += call().length
}

/** Nanoseconds per conversion, from the fastest sample. */
function measure (calls) {
  const now = () => Number(process.hrtime.bigint())
  const start = now()
  let passes = 0
  while (now() - start < WARMUP_MS * 1e6) {
    pass(calls)
    passes++
  }
  const perPass = (now() - start) / passes
  const reps = Math.max(1, Math.floor((SAMPLE_MS * 1e6) / perPass))
  const samples = range(SAMPLES, () => {
    const t = now()
    for (let r = 0; r < reps; r++) pass(calls)
    return (now() - t) / reps / calls.length
  })
  return Math.min(...samples)
}

const json = process.argv.includes('--json')
if (!json) console.log(`${'workload'.padEnd(40)} ${'ns/op'.padStart(10)} ${'ops/s'.padStart(14)} ${'digest'.padStart(10)}`)
for (const { name, calls } of await workloads()) {
  const hash = digest(calls)
  const ns = measure(calls)
  if (json) console.log(JSON.stringify({ name, ops: calls.length, ns, digest: hash }))
  else console.log(`${name.padEnd(40)} ${ns.toFixed(1).padStart(10)} ${(1e9 / ns).toFixed(0).padStart(14)} ${hash.padStart(10)}`)
}
if (sink === -1) console.log(sink) // keep the outputs observable
