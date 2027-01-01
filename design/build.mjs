// node design/build.mjs [out.html] — checks contrast, then writes design/mockups.html (one self-contained file).
import { readFileSync, writeFileSync } from 'node:fs';
import { screens, foundations } from './src/screens.mjs';
import { screens as data } from './src/data.mjs';
import { screens as agents } from './src/agents.mjs';
import { screens as logs } from './src/logs.mjs';
const at = p => new URL(p, import.meta.url), T = JSON.parse(readFileSync(at('tokens.json')));

const lum = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16) / 255).map(c => c <= .04045 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4).reduce((s, c, i) => s + c * [.2126, .7152, .0722][i], 0);
const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + .05) / (y + .05); };
const C = T.color, all = ['canvas', 'chrome', 'raised', 'hover'], pairs = [
  ...['text', 'text-2', 'text-3'].flatMap(f => [...all, 'human-tint', 'agent-tint'].map(b => [f, b, 4.5])),
  ...['human', 'agent', 'production', 'error', 'warning'].flatMap(f => ['canvas', 'chrome', 'raised', 'hover'].map(b => [f, b, 4.5])),
  ...['human', 'agent'].map(k => [`on-${k}`, k, 4.5]), ...['agent', 'production', 'error', 'warning'].map(k => [k, `${k}-tint`, 4.5]),
  ...['error-tint', 'warning-tint'].map(b => ['text', b, 4.5]), ...['syn-keyword', 'syn-string', 'syn-number'].flatMap(f => ['canvas', 'chrome', 'agent-tint'].map(b => [f, b, 4.5])),
  ...['canvas', 'chrome', 'raised'].map(b => ['line-strong', b, 3]), ...['error-mark', 'warning-mark', 'quiet-mark'].map(f => [f, 'canvas', 3]),
];
let bad = 0;
for (const [f, b, min] of pairs) for (const m of ['light', 'dark']) { const r = ratio(C[f][m], C[b][m]); if (r < min) { bad++; console.error(`contrast ${r.toFixed(2)} < ${min}: ${f} on ${b}, ${m}`); } }
if (bad) process.exit(1);

const vars = m => Object.entries(C).map(([k, v]) => `--${k}:${v[m]}`).join(';');
const css = `:root{--ui:${T.type.ui};--mono:${T.type.mono};--row:${T.row.regular}px}
:root,:root[data-theme=light]{color-scheme:light;${vars('light')}}
@media(prefers-color-scheme:dark){:root:not([data-theme]){color-scheme:dark;${vars('dark')}}}
:root[data-theme=dark]{color-scheme:dark;${vars('dark')}}
${Object.entries(T.row).map(([k, v]) => `:root[data-density=${k}]{--row:${v}px}`).join('')}
${['app', 'data', 'agents', 'logs'].map(f => readFileSync(at(`src/${f}.css`), 'utf8')).join('\n')}`;
const list = [...screens, ...data, ...agents, ...logs, foundations(T, ratio)];
const ids = list.map(s => s.id); if (new Set(ids).size !== ids.length) throw new Error('two screens share an id');
const html = `<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>Tandem mockups</title><style>${css}</style></head><body>
<div class="viewer"><nav aria-label="Screens">${list.map(s => `<a href="#${s.id}">${s.name}</a>`).join('')}</nav><span class="set" id="states"></span><span class="grow"></span>
<span class="set" id="density">${Object.keys(T.row).map(k => `<button data-v="${k}">${k}</button>`).join('')}</span><span class="set" id="theme"><button data-v="light">light</button><button data-v="dark">dark</button></span></div>
<div class="stage">${list.map(s => Object.entries(s.states).map(([n, h]) => `<article class="screen${s.sheet ? ' sheet' : ''}" data-s="${s.id}" data-n="${n}">${h}</article>`).join('')).join('')}</div><div id="tip"></div>
<script>${readFileSync(at('src/viewer.js'), 'utf8')}</script></body></html>`;
writeFileSync(process.argv[2] ?? at('mockups.html'), html);
console.log(`${pairs.length * 2} contrast checks pass, ${list.length} screens, ${(html.length / 1024).toFixed(0)} KB`);
