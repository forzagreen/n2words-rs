#!/usr/bin/env node
/**
 * Draws the benchmark charts in docs/assets from the results compare.mjs
 * saved, one light and one dark SVG per chart:
 *
 *   node benches/charts.mjs [docs/assets/benchmarks.json] [docs/assets]
 *
 * compare.mjs calls this itself with --charts; run it alone to redraw
 * without re-running the benchmark.
 */
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

// Validated (dataviz validator) against GitHub's light and dark page colors.
const THEMES = {
  light: { bar: '#6a4ce2', ink: '#191919', muted: '#666666', grid: '#e7e7e7', axis: '#c2c2c2' },
  dark: { bar: '#9887ef', ink: '#efefef', muted: '#9c9c9c', grid: '#30363d', axis: '#57606a' }
}

const FONT = 'system-ui, -apple-system, &quot;Segoe UI&quot;, Helvetica, Arial, sans-serif'
const WIDTH = 720
const BAND = 34 // row pitch
const BAR = 22 // bar thickness, <= 24
const RADIUS = 4 // rounded data end; square at the baseline
const TOP = 6
const AXIS = 28 // room for tick labels under the plot

const esc = s => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')

/** About five round ticks from 0 to at least `max`. */
function ticks (max) {
  const raw = max / 5
  const pow = 10 ** Math.floor(Math.log10(raw))
  const step = [1, 2, 2.5, 5, 10].map(m => m * pow).find(s => s >= raw)
  const out = []
  for (let v = 0; v <= max + step * 1e-9; v += step) out.push(+v.toPrecision(12))
  if (out.at(-1) < max) out.push(+(out.at(-1) + step).toPrecision(12))
  return out
}

/** A bar from the baseline, square there, with a rounded data end. */
function barPath (x, y, w, h) {
  const r = Math.min(RADIUS, w / 2, h / 2)
  return `M${x} ${y}h${w - r}a${r} ${r} 0 0 1 ${r} ${r}v${h - 2 * r}a${r} ${r} 0 0 1 ${-r} ${r}h${-(w - r)}z`
}

/**
 * A horizontal bar chart.
 * - rows: [{ label, value, strong? }], drawn top to bottom
 * - tick(v), value(v): axis and bar-end text
 * - reference: optional { value, label }, a dashed line (the 1× of a ratio)
 * - title, desc: the accessible name and the full data, for screen readers
 */
export function barChart ({ rows, tick, value, reference, labelWidth = 250, title, desc }, theme) {
  const t = THEMES[theme]
  const scale = ticks(Math.max(...rows.map(r => r.value), reference?.value ?? 0))
  const max = scale.at(-1)
  const x0 = labelWidth
  const plotW = WIDTH - x0 - 72 // room for the value past the longest bar
  const x = v => x0 + (v / max) * plotW
  const plotH = rows.length * BAND
  const height = TOP + plotH + AXIS + (reference ? 18 : 0)
  const id = title.toLowerCase().replace(/[^a-z0-9]+/g, '-')

  const out = []
  out.push(`<svg xmlns="http://www.w3.org/2000/svg" width="${WIDTH}" height="${height}" viewBox="0 0 ${WIDTH} ${height}" role="img" aria-labelledby="${id}-t ${id}-d" font-family="${FONT}">`)
  out.push(`<title id="${id}-t">${esc(title)}</title>`)
  out.push(`<desc id="${id}-d">${esc(desc ?? rows.map(r => `${r.label}: ${value(r.value)}`).join('; '))}</desc>`)

  // Gridlines and tick labels: recessive, behind the bars.
  for (const v of scale) {
    const gx = x(v)
    out.push(`<line x1="${gx}" y1="${TOP}" x2="${gx}" y2="${TOP + plotH}" stroke="${v === 0 ? t.axis : t.grid}" stroke-width="1"/>`)
    out.push(`<text x="${gx}" y="${TOP + plotH + 18}" text-anchor="middle" font-size="12" fill="${t.muted}">${esc(tick(v))}</text>`)
  }

  rows.forEach((r, i) => {
    const y = TOP + i * BAND + (BAND - BAR) / 2
    const mid = y + BAR / 2
    const weight = r.strong ? ' font-weight="700"' : ''
    out.push(`<g><title>${esc(`${r.label}: ${value(r.value)}`)}</title>`)
    out.push(`<text x="${x0 - 12}" y="${mid}" dy="0.35em" text-anchor="end" font-size="14" fill="${r.strong ? t.ink : t.muted}"${weight}>${esc(r.label)}</text>`)
    out.push(`<path d="${barPath(x0, y, Math.max(x(r.value) - x0, 1), BAR)}" fill="${t.bar}"/>`)
    out.push(`<text x="${x(r.value) + 8}" y="${mid}" dy="0.35em" font-size="13" fill="${t.ink}"${weight}>${esc(value(r.value))}</text>`)
    out.push('</g>')
  })

  if (reference) {
    const rx = x(reference.value)
    out.push(`<line x1="${rx}" y1="${TOP}" x2="${rx}" y2="${TOP + plotH}" stroke="${t.muted}" stroke-width="1.5" stroke-dasharray="4 3"/>`)
    out.push(`<text x="${rx}" y="${TOP + plotH + AXIS + 10}" text-anchor="middle" font-size="12" fill="${t.muted}">${esc(reference.label)}</text>`)
  }
  out.push('</svg>')
  return out.join('\n') + '\n'
}

const seconds = ms => {
  const s = ms / 1000
  return `${s < 1 ? s.toFixed(2) : s.toFixed(1)}s`
}
const plain = v => `${+v.toPrecision(3)}`
const RUST = 'n2words (Rust)'
const JS = 'n2words (JavaScript)'

/** The chart specs, from compare.mjs's saved results. */
export function charts (results) {
  const { cli, library, bulk } = results
  const speedups = library
    .map(r => ({ label: r.name, value: r.jsNs / r.rustNs }))
    .sort((a, b) => b.value - a.value)
  return {
    'bench-cli': {
      title: `Time to spell ${bulk.toLocaleString('en-US')} numbers with the CLI (lower is better)`,
      rows: [
        { label: RUST, value: cli.bulk.rust, strong: true },
        { label: JS, value: cli.bulk.js }
      ],
      tick: v => `${plain(v / 1000)}s`,
      value: seconds,
      labelWidth: 190
    },
    'bench-startup': {
      title: 'CLI start-up time, n2words 42 (lower is better)',
      rows: [
        { label: RUST, value: cli.startup.rust, strong: true },
        { label: JS, value: cli.startup.js }
      ],
      tick: v => `${plain(v)}ms`,
      value: v => `${v.toFixed(1)}ms`,
      labelWidth: 190
    },
    ...(cli.memory && {
      'bench-memory': {
        title: `CLI peak memory over ${bulk.toLocaleString('en-US')} numbers (lower is better)`,
        rows: [
          { label: RUST, value: cli.memory.rust, strong: true },
          { label: JS, value: cli.memory.js }
        ],
        tick: v => `${plain(v)} MiB`,
        value: v => `${v.toFixed(1)} MiB`,
        labelWidth: 190
      }
    }),
    'bench-library': {
      title: 'Library speed-up of Rust over JavaScript, per workload (higher is better)',
      rows: speedups,
      tick: v => `${plain(v)}×`,
      value: v => `${v.toFixed(1)}×`,
      reference: { value: 1, label: 'JavaScript = 1×' },
      labelWidth: 270
    }
  }
}

export function writeCharts (results, dir) {
  const written = []
  for (const [name, spec] of Object.entries(charts(results))) {
    for (const theme of ['light', 'dark']) {
      const file = join(dir, theme === 'light' ? `${name}.svg` : `${name}-dark.svg`)
      writeFileSync(file, barChart(spec, theme))
      written.push(file)
    }
  }
  return written
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const root = fileURLToPath(new URL('..', import.meta.url))
  const [, , input = join(root, 'docs/assets/benchmarks.json'), dir = join(root, 'docs/assets')] = process.argv
  for (const file of writeCharts(JSON.parse(readFileSync(input, 'utf8')), dir)) console.log(file)
}
