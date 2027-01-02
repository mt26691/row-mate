// node design/build.mjs [out.html] — checks contrast, then writes design/mockups.html (one self-contained file).
import { readFileSync, writeFileSync } from 'node:fs';
import { screens, foundations } from './src/screens.mjs';
import { screens as data } from './src/data.mjs';
import { screens as tabs } from './src/tabs.mjs';
import { screens as agents } from './src/agents.mjs';
import { screens as firstAgent } from './src/first-agent.mjs';
import { screens as logs } from './src/logs.mjs';
import { screens as firstLogs } from './src/first-logs.mjs';
import { screens as cloud } from './src/cloud.mjs';
import { screens as bigquery } from './src/bigquery.mjs';
const at = p => new URL(p, import.meta.url), T = JSON.parse(readFileSync(at('tokens.json')));

const lum = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16) / 255).map(c => c <= .04045 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4).reduce((s, c, i) => s + c * [.2126, .7152, .0722][i], 0);
const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + .05) / (y + .05); };
const C = T.color, all = ['canvas', 'chrome', 'raised', 'hover'], pairs = [
  ...['text', 'text-2', 'text-3'].flatMap(f => [...all, 'human-tint', 'agent-tint'].map(b => [f, b, 4.5])),
  ...['human', 'agent', 'production', 'error', 'warning'].flatMap(f => ['canvas', 'chrome', 'raised', 'hover'].map(b => [f, b, 4.5])),
  ...['human', 'agent'].map(k => [`on-${k}`, k, 4.5]), ...['agent', 'production', 'error', 'warning'].map(k => [k, `${k}-tint`, 4.5]),
  ...['error-tint', 'warning-tint'].map(b => ['text', b, 4.5]), ...['syn-keyword', 'syn-string', 'syn-number'].flatMap(f => ['canvas', 'chrome', 'agent-tint', 'human-tint'].map(b => [f, b, 4.5])),
  ...['canvas', 'chrome', 'raised'].map(b => ['line-strong', b, 3]), ...['error-mark', 'warning-mark', 'quiet-mark', 'series-1', 'series-2', 'series-3', 'series-4'].map(f => [f, 'canvas', 3]),
];
// The app's build takes only #RRGGBB, so how strong the veil is stands in its description. A card must stand out from it by its surface or by its edge.
const veil = T.color.veil.use.match(/at (\d+) % in light and (\d+) % in dark/), part = { light: veil[1] / 100, dark: veil[2] / 100 };
const under = (c, m) => '#' + [1, 3, 5].map(i => Math.round(parseInt(C[c][m].slice(i, i + 2), 16) * (1 - part[m]) + parseInt(C.veil[m].slice(i, i + 2), 16) * part[m]).toString(16).padStart(2, '0')).join('');
let bad = 0;
for (const b of ['canvas', 'chrome']) for (const m of ['light', 'dark']) { const r = Math.max(...['raised', 'line-strong'].map(c => ratio(C[c][m], under(b, m)))); if (r < 1.6) { bad++; console.error(`contrast ${r.toFixed(2)} < 1.6: a card on the veil over ${b}, ${m}`); } }
for (const [f, b, min] of pairs) for (const m of ['light', 'dark']) { const r = ratio(C[f][m], C[b][m]); if (r < min) { bad++; console.error(`contrast ${r.toFixed(2)} < ${min}: ${f} on ${b}, ${m}`); } }
if (bad) process.exit(1);

const vars = m => Object.entries(C).map(([k, v]) => `--${k}:${v[m]}${k === 'veil' ? Math.round(part[m] * 255).toString(16).padStart(2, '0') : ''}`).join(';');
const css = `:root{--ui:${T.type.ui};--mono:${T.type.mono};--row:${T.row.regular}px}
:root,:root[data-theme=light]{color-scheme:light;${vars('light')}}
@media(prefers-color-scheme:dark){:root:not([data-theme]){color-scheme:dark;${vars('dark')}}}
:root[data-theme=dark]{color-scheme:dark;${vars('dark')}}
${Object.entries(T.row).map(([k, v]) => `:root[data-density=${k}]{--row:${v}px}`).join('')}
${['app', 'data', 'tabs', 'agents', 'logs', 'cloud'].map(f => readFileSync(at(`src/${f}.css`), 'utf8')).join('\n')}`;
const list = [...screens, ...data, ...tabs, ...agents, ...firstAgent, ...logs, ...firstLogs, ...cloud, ...bigquery, foundations(T, ratio)];
const ids = list.map(s => s.id); if (new Set(ids).size !== ids.length) throw new Error('two screens share an id');
// The phase in which a screen is built first. States that come later are marked in DESIGN.md.
const phases = {
  'Phase 1': 'solo tabs split first-use source-form object own-transaction run-all export history settings states tab-states schema-states source-states google-cloud google-again google-states first-logs first-logs-source first-logs-states bigquery bigquery-form bigquery-states editor-states run-states grid-tools foundations',
  'Phase 2': 'first-agent first-agent-states workspace agent-edit approval masked-read requests approval-cards write-endings agents agent-setup masking allow-function audit-log versions run-changed working-together activity-notes',
  'Phase 3': 'logs log-source log-tab log-states pivot-rules pivot-states incident',
  'Phase 4': 'chart row-edit plan-tree connect-extras',
};
const placed = Object.values(phases).join(' ').split(' '), lost = ids.filter(i => !placed.includes(i)).concat(placed.filter(i => !ids.includes(i)));
if (lost.length) throw new Error(`not in exactly one phase list: ${lost}`);
list.sort((a, b) => placed.indexOf(a.id) - placed.indexOf(b.id));
const html = `<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>Tandem mockups</title><style>${css}</style></head><body>
<div class="viewer"><select id="screen" aria-label="Screen">${Object.entries(phases).map(([p, l]) => `<optgroup label="${p}">${l.split(' ').map(i => `<option value="${i}">${list.find(s => s.id === i).name}</option>`).join('')}</optgroup>`).join('')}</select><span class="set" id="states"></span><span class="grow"></span>
<span class="set" id="density">${Object.keys(T.row).map(k => `<button data-v="${k}">${k}</button>`).join('')}</span><span class="set" id="theme"><button data-v="light">light</button><button data-v="dark">dark</button></span></div>
<div class="stage">${list.map(s => Object.entries(s.states).map(([n, h]) => `<article class="screen${s.sheet ? ' sheet' : ''}" data-s="${s.id}" data-n="${n}">${h}</article>`).join('')).join('')}</div><div id="tip"></div>
<script>${readFileSync(at('src/viewer.js'), 'utf8')}</script></body></html>`;
writeFileSync(process.argv[2] ?? at('mockups.html'), html);
console.log(`${pairs.length * 2 + 4} contrast checks pass, ${list.length} screens, ${(html.length / 1024).toFixed(0)} KB`);
