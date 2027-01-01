// Logs, pivots, workspaces, chart, grid edits, plan, SSH and updates. Phase 3 and 4 screens. Same shape as screens.mjs.
import { esc, ic, H, A, env, btn, off, bar, moreBtn, sql, marks, editor, grid, tab, tabs, source, tools, paramRow, rowTools, send, rtabs, sidebar, feedItem, panel, shell, stat, requests, budget } from './lib.mjs';
import { orders, orderCols, ordersSql, facts, logRows, sevName, field, modes, mid, tile, pad } from './screens.mjs';

/* ---- shared by the log screens ---- */
const win = o => shell({ doing: 'idle', follow: false, ...o });
const num = n => n.toLocaleString('en-US');
const left = (n, a) => `<span class="grow"></span><span title="Requests left this minute for project checkout-prod">Log requests left: ${n} of 40, agents ${a} of 20</span>`;
const t = (id, name, body, cls = '') => tile(name, body, id, '', cls);
const group = (name, tiles) => `<div><h2>${name}</h2><div class="tiles l-fit">${tiles.join('')}</div></div>`;
const note = (b, x, c = '') => `<div class="note ${c}"><b>${b}</b><span>${x}</span></div>`;
const row = (...x) => `<div class="r">${x.join('')}</div>`;
const inner = (...x) => `<div class="l-in">${x.join('')}</div>`;
const mono = x => `<span class="mono">${x}</span>`;

const fold = (on = 0) => ic(on ? 'down' : 'right');

// Logging query language: comments, strings with escapes, operators, severities. Same caret and tint marks as sql().
const lq = s => marks(esc(s).replace(/(--.*$)|(&quot;(?:\\&quot;|\\.|(?!&quot;).)*&quot;)|\b(AND|OR|NOT)\b|(?<==)([A-Z]+)\b/g, (m, c, q, k, n) =>
  c ? `<span class="c">${c}</span>` : q ? `<span class="s">${q}</span>` : k ? `<span class="k">${k}</span>` : `<span class="n">${n}</span>`));
const filter = (...lines) => editor(lines.map(l => Array.isArray(l) ? [l[0], { in: 1, ...l[1] }] : [l, { in: 1 }]), { hl: lq });

const logSource = (name = 'checkout-logs', e = 'production') => `<button class="btn">${ic('logs')}${name} ${env(e)}${ic('down')}</button>`;
const logTools = ({ range = '10:00 to 11:00, UTC+7', follow = 0, end = '', sev = 'Severity', off } = {}) => `<div class="tools">${logSource()}<button class="btn"${off ? ' disabled' : ''}>${ic('clock')}${range} ${ic('down')}</button><button class="btn">${sev} ${ic('down')}</button>${btn('Run', { c: 'main', k: '⌘↩' })}<span class="grow"></span>${end}<span class="toggle ${follow ? 'on' : ''}" title="Poll every 5 seconds"><i></i>Follow new entries</span><button class="btn">Copy or export ${ic('down')}</button></div>`;

// rows: [time, severity, service, message, { x: extra cell, open: html, cls }]. kind 'x' puts the extra cell after the service, 'off' after the time.
const logRow = kind => ([at, s, sv, m, o = {}]) => o.raw ? `<div class="log l-${kind} l-raw">${ic('warn')}<span class="l-span cut"><b>Could not be read, shown as received</b> <span class="mid">${esc(o.raw)}</span></span></div>`
  : `<div class="log l-${kind} ${o.open || o.on ? 'open' : ''} ${o.zero ? 'l-zero' : ''}">${fold(o.open)}<span class="dim">${at}</span>${kind === 'off' ? `<span class="num ${o.zero ? 'b' : 'mid'}">${o.x ?? ''}</span>` : ''}<span class="sv ${s}">${sevName[s]}</span><span class="mid cut">${sv}</span>${kind === 'x' ? `<span class="num">${o.x ?? ''}</span>` : ''}<span class="cut">${m.html || esc(m)}</span></div>${o.open || ''}`;
const logHead = (kind, x = '', end = '') => `<div class="l-head log l-${kind}"><span></span><span>Time</span>${kind === 'off' ? `<span class="num">${x}</span>` : ''}<span title="Severity">Sev</span><span>Service</span>${kind === 'x' ? `<span class="num">${x}</span>` : ''}<span class="r">Message${end ? `<span class="grow"></span>${end}` : ''}</span></div>`;
const logList = (kind, x, rows, end) => `<div class="logs l-list">${logHead(kind, x, end)}${rows.map(logRow(kind)).join('')}</div>`;

const key = (b, c) => `<span class="key">${['Error', 'Warning', 'Info'].map((n, k) => `<span><i style="background:var(--${['error', 'warning', 'quiet'][k]}-mark)"></i>${n} ${num(c[k])}</span>`).join('')}</span>`;
const sums = b => [0, 1, 2].map(k => b.reduce((a, x) => a + x[k], 0));
// Buckets cover `mins` from `from` (minutes after midnight). unloaded: share of the range that no request has reached yet.
function histogram(b, { from, mins, ticks, unloaded = 0, brush = '', keys = 1 }) {
  const c = sums(b), all = c[0] + c[1] + c[2], top = Math.max(...b.map(x => x[0] + x[1] + x[2])), w = mins / b.length, at = m => `${pad(Math.floor((from + m) / 60))}:${pad((from + m) % 60)}`;
  return `<div class="hist"><div class="r" style="margin-bottom:6px"><b class="sm">${num(all)} loaded entries</b><span class="dim sm">not the full count in Cloud Logging</span><span class="grow"></span>${keys ? key(b, c) : ''}</div>
  <div class="bars">${unloaded ? `<div class="l-hatch" style="width:${unloaded}%"><span>Not loaded yet</span></div>` : ''}${b.map((x, i) => `<div class="bk" data-tip="${at(i * w)} to ${at(i * w + w)}&#10;${(i + 1) / b.length * 100 <= unloaded ? 'Not loaded yet' : `Error ${x[0]}, warning ${x[1]}, info ${x[2]}`}">${['E', 'W', 'I'].map((k, j) => x[j] ? `<i class="${k}" style="height:${x[j] / top * 100}%"></i>` : '').join('')}</div>`).join('')}${brush}</div>
  <div class="ticks">${ticks.map(x => `<span>${x}</span>`).join('')}</div></div>`;
}
const foldedHist = (rows, span) => { const c = ['E', 'W', 'I'].map(s => rows.filter(r => r[1] === s).length); return `<div class="hist l-folded">${fold()}<b class="sm">${rows.length} loaded entries</b><span class="mid sm">${span}</span><span class="dim sm">not the full count in Cloud Logging</span><span class="grow"></span>${key(0, c)}</div>`; };
const logPane = ({ tabRow, from = '', tools, ed, body, bar = '' }) => `<section class="pane">${tabRow}<div class="work production">${tools}${from}${ed}${body}${bar}</div></section>`;
const from = (a, b, end = '') => `<div class="from"><span class="dim">Opened from</span><a href="#logs">${a}</a><span class="${/ /.test(b) ? '' : 'mono '}dim">${b}</span><span class="grow"></span>${end}</div>`;
const field2 = (k, v, { on, acts = '', pad: p = 22 } = {}) => `<div class="${on ? 'on' : ''}" style="padding-left:${p + (on ? 8 : 0)}px"><span class="dim">${k}:</span> ${v}${acts ? `<span class="acts">${acts}</span>` : ''}</div>`;
const str = s => `<span class="s">"${esc(s)}"</span>`;

/* ---- 1. add a Google Cloud source ---- */
const gcForm = (state) => { const no = state === 'missing'; return `<section class="pane">${tabs(tab('h', 'checkout-api errors', { icon: 'logs' }), tab('h', 'New source', { on: 1, icon: 'logs' }))}
  <div class="work production"><div class="form"><section><div class="r"><h2 class="grow">Google Cloud logs</h2><span class="seg"><span>PostgreSQL</span><span class="on">Google Cloud logs</span></span></div>
  ${no ? `<div class="rowf l-top"><span>gcloud</span><div class="l-stack">${note('gcloud not found', 'Tandem reads logs through the Google Cloud CLI. Choose the file, or install it and look again.', 'e')}
    <table class="l-places"><tbody>${[['Settings', 'nothing chosen'], ['PATH of your login shell', 'not in 9 folders'], ['/opt/homebrew/bin', 'no gcloud'], ['/usr/local/bin', 'no gcloud'], ['~/google-cloud-sdk/bin', 'no such folder']].map(([a, b], i) => `<tr><td class="${i > 1 ? 'mono' : ''}">${a}</td><td class="dim">${b}</td></tr>`).join('')}</tbody></table>
    ${row(btn('Choose file…', { c: 'main' }), btn('Look again'))}</div></div>`
    : `<div class="rowf l-top"><span>gcloud</span><div class="l-stack"><div class="r"><span class="mono cut grow">/opt/homebrew/bin/gcloud</span>${btn('Choose file…')}</div><span class="dim">Version 594.0.0, found through the PATH of your login shell</span></div></div>`}
  ${field('Label', 'billing-logs', 'g-l', '')}<div class="rowf"><span>Environment</span><span><span class="seg"><span>Local</span><span>Development</span><span>Staging</span><span class="on">Production</span></span></span></div>
  ${field('Project', 'billing-prod', 'g-p')}
  <div class="rowf"><span>Account</span>${no ? '<span class="dim">Accounts appear here once gcloud is found</span>' : `<span class="r"><button class="btn mono">linh@example.com ${ic('down')}</button><span class="dim cut">2 accounts known to gcloud</span></span>`}</div>
  <div class="l-sub"><h2>Central log bucket</h2><p class="mid">Only if this project’s logs are collected somewhere else. Leave empty to read from the project itself.</p></div>
  ${[['Location', 'asia-southeast1', 'g-lo'], ['Bucket', 'central-prod', 'g-b'], ['View', '_AllLogs', 'g-v']].map(([a, b, c]) => field(a, '', c).replace('value=""', `placeholder="${b}"`)).join('')}
  <div class="r" style="margin-top:4px">${btn('Save source', { c: no ? 'big' : 'main big' })}${btn('Read one entry', { c: 'big' }).replace('<button', no ? '<button disabled' : '<button')}</div>
  ${no ? '<p class="mid sm">You can save now and choose gcloud later. Until then this source cannot run.</p>' : `<ul class="checks"><li>${ic('ok')}<span>Read 1 entry in 1.4 s, from 11:02:40 today.</span></li><li>${ic('ok')}<span>${mono('linh@example.com')} may read logs in ${mono('billing-prod')}.</span></li><li>${ic('ok')}<span>Your gcloud settings are as they were. Tandem names project and account in every call.</span></li></ul>`}</section>
  <section><h2>What agents can do here</h2><ul class="modes">${[modes[0], ['Draft', 'Writes filters in tabs. You press Run.'], ['Read', 'Also runs filters on its own']].map(([n, d], i) => `<li class="${i === 2 ? 'on' : ''}"><span class="radio"></span><b>${n}</b><span class="mid">${d}</span></li>`).join('')}</ul>
  <p class="mid">Logs cannot be changed, so there is no write mode.</p>
  <div><h2 style="margin-bottom:6px">Requests to Google</h2><p class="mid">Google allows 60 reads a minute for a project, shared by everyone who uses it. Tandem keeps to 40 a minute, and agents to at most 20 of them.</p></div>
  <div><h2 style="margin-bottom:6px">Masked for agents</h2><p class="mid">Email addresses, tokens, API keys and card numbers are masked anywhere in a log entry. These fields are masked by name as well. You always see full values.</p><ul class="checks mono" style="margin-top:8px">${['jsonPayload.email', 'jsonPayload.phone', 'httpRequest.remoteIp'].map(c => `<li><span>${ic('ok')}</span>${c}</li>`).join('')}</ul></div></section></div></div></section>`; };
const logSourceScreen = { id: 'log-source', name: 'Log source', states: {
  'Tested': win({ side: sidebar(''), main: gcForm(), status: stat('Not saved yet') + budget }),
  'gcloud not found': win({ side: sidebar(''), main: gcForm('missing'), status: stat('Not saved yet', 'gcloud not found') + budget }),
} };

/* ---- 2. a log tab on its own ---- */
const logTabs = (name, ...more) => tabs(tab('h', name, { on: 1, icon: 'logs' }), ...more, tab('h', 'orders by status'), tab('a', 'attempts for 8841'));
const id8841 = m => /8841|capture failed/.test(m) ? '8841' : (m.match(/\/orders\/(\d{4})/) || [])[1] || '';
const partRows = [
  ['10:12:12.604', 'I', 'checkout-api', 'POST /orders/8838/capture'], ['10:12:11.870', 'I', 'storefront', 'GET /checkout/8841/done'],
  ['', '', '', '', { raw: '{"insertId":"1k9x2c4f8a1d2","logName":"projects/checkout-prod/logs/stdout","jsonPayload":{"message":"capture res' }],
  ['10:12:10.440', 'I', 'provider-gateway', { html: '<span class="dim">capture_id</span> cap_3QkV8841c <span class="dim">http_status</span> 200 <span class="dim">took_ms</span> 492' }, { x: '8841' }],
  ...logRows.map(([a, s, v, m]) => [a, s, v, m]),
].map(r => r[4] ? r : [...r, { x: id8841(r[3]) }]);
const scale = [[0, 2, 41], [0, 1, 39], [2, 2, 44], [3, 1, 42], [1, 0, 40], [1, 1, 38], [0, 2, 45], [0, 0, 41], [0, 1, 46], [1, 0, 40], [0, 1, 39], [0, 0, 43], [0, 1, 45], [0, 0, 41], [1, 1, 42], [0, 0, 44], [0, 1, 37], [0, 0, 41], [0, 0, 40], [0, 1, 46], [0, 0, 39]];
const partB = (() => {
  const in10 = partRows.filter(r => r[0].startsWith('10:11')).length;
  const b = [...Array(5)].map(() => [0, 0, 0]).concat([[0, 0, in10], [88, 34, 71], [71, 27, 66], [37, 18, 58]], scale);
  const s = sums(b); b[b.length - 1][2] += 0; let miss = 2000 - s[0] - s[1] - s[2];
  for (let i = 9; miss > 0; i = i === 29 ? 9 : i + 1) { b[i][2]++; miss--; }
  return b;
})();
const followRows = [
  ['11:02:58.114', 'I', 'checkout-api', 'capture skipped for order 8861: idempotency key already used'], ['11:02:57.902', 'I', 'payment-worker', 'retry 2 started'], ['11:02:55.310', 'W', 'payment-worker', 'queue depth 96'],
  ['11:02:54.771', 'I', 'checkout-api', 'POST /orders/8861/capture'], ['11:02:52.046', 'I', 'checkout-api', 'order 8859 marked paid'], ['11:02:51.630', 'I', 'checkout-api', 'capture skipped for order 8859: idempotency key already used'],
  ['11:02:51.208', 'I', 'payment-worker', 'retry 2 started'], ['11:02:49.980', 'E', 'checkout-api', 'capture failed: provider returned 504'], ['11:02:48.377', 'I', 'checkout-api', 'POST /orders/8859/capture'],
  ['11:02:45.019', 'I', 'checkout-api', 'GET /orders/8859'], ['11:02:41.662', 'I', 'checkout-api', 'order 8855 marked paid'], ['11:02:40.118', 'I', 'checkout-api', 'POST /orders/8855/capture'],
  ['11:02:38.540', 'W', 'payment-worker', 'queue depth 104'], ['11:02:36.205', 'I', 'payment-worker', 'sweeper released 3 orders'], ['11:02:33.871', 'I', 'checkout-api', 'GET /orders/8853'],
  ['11:02:31.446', 'I', 'checkout-api', 'order 8853 marked paid'], ['11:02:30.093', 'I', 'checkout-api', 'POST /orders/8853/capture'], ['11:02:27.715', 'I', 'checkout-api', 'GET /orders/8849'],
  ['11:02:24.300', 'I', 'checkout-api', 'order 8849 marked paid'], ['11:02:22.958', 'I', 'checkout-api', 'POST /orders/8849/capture'], ['11:02:20.611', 'W', 'payment-worker', 'queue depth 118'], ['11:02:18.027', 'I', 'checkout-api', 'GET /orders/8847'],
].map(r => [...r, {}]);
const followB = [[0, 1, 24], [0, 0, 22], [2, 3, 26], [9, 8, 30], [38, 14, 33], [31, 12, 29], [17, 9, 27], [8, 6, 24], [5, 4, 26], [3, 3, 23], [1, 2, 25], [1, 1, 22], [0, 2, 24], [0, 0, 23], [0, 1, 26], [1, 0, 22], [0, 1, 21], [0, 0, 24], [0, 1, 25], [0, 0, 22], [1, 1, 23], [0, 0, 24], [0, 1, 20], [0, 0, 23], [0, 0, 22], [0, 1, 25], [0, 0, 21], [0, 0, 22], [1, 4, 26], [1, 3, 19]];

const hourB = [[0, 1, 22], [0, 0, 25], [1, 2, 21], [0, 1, 24], ...followB.slice(2, 28)];

// Trace and surroundings: the extra column is the distance to the entry it was opened from.
const ms = s => { const [h, m, x] = s.split(':'); return Math.round((+h * 3600 + +m * 60 + +x) * 1000); };
const dist = (a, zero) => { const d = ms(a) - ms(zero); return d === 0 ? '0' : `${d < 0 ? '−' : '+'}${Math.abs(d) < 10000 ? `${num(Math.abs(d))} ms` : `${(Math.abs(d) / 1000).toFixed(1)} s`}`; };
const ZERO = '10:12:07.412';
const away = (rows, extra = {}) => rows.map(([a, s, v, m]) => [a, s, v, m, { x: dist(a, ZERO), zero: a === ZERO, ...(a === ZERO ? { on: 1 } : {}), ...(extra[a] || {}) }]);
const traceRows = [
  ['10:12:10.031', 'I', 'checkout-api', 'order 8841 marked paid'], ['10:12:09.958', 'W', 'checkout-api', 'duplicate capture accepted for order 8841'], ['10:12:09.950', 'I', 'provider-gateway', 'captured cap_3QkV8841c, 99,000 VND'],
  ['10:12:09.411', 'I', 'payment-worker', 'retry 3 scheduled by sweeper'], [ZERO, 'E', 'checkout-api', 'capture failed: lock timeout on payments'], ['10:12:07.398', 'I', 'provider-gateway', 'captured cap_3QkV8841b, 99,000 VND'],
  ['10:12:07.120', 'I', 'payment-worker', 'retry 2 started'], ['10:12:06.870', 'E', 'checkout-api', 'capture failed: lock timeout on payments'], ['10:12:06.302', 'W', 'payment-worker', 'slow statement, 2,004 ms'],
  ['10:12:05.977', 'E', 'checkout-api', 'capture failed: lock timeout on payments'], ['10:12:04.118', 'E', 'checkout-api', 'capture failed: lock timeout on payments'], ['10:12:03.702', 'I', 'provider-gateway', 'capture requested, cap_3QkV8841a'], ['10:12:03.640', 'I', 'checkout-api', 'POST /orders/8841/capture'],
];
const captureJson = `<div class="json l-json"><div><span class="dim">insertId:</span> ${str('1k9x2c4f8a19e')}</div><div>${ic('down')} <span class="dim">jsonPayload</span></div>${field2('message', str('captured cap_3QkV8841b, 99,000 VND'))}
  ${field2('capture_id', str('cap_3QkV8841b'), { on: 1, acts: btn('Add to filter') + btn('Exclude') + btn('Show as column') + btn('Open payment by reference', { c: 'main' }) })}${field2('took_ms', '<span class="n">3180</span>')}<div>${ic('right')} <span class="dim">resource</span> <span class="dim">{ cloud_run_revision }</span></div></div>`;
const aroundRows = [
  ['10:12:33.902', 'I', 'POST /orders/8843/capture'], ['10:12:31.447', 'I', 'GET /orders/8843'], ['10:12:28.050', 'I', 'order 8838 marked paid'], ['10:12:24.716', 'I', 'POST /orders/8838/capture'], ['10:12:19.233', 'I', 'GET /orders/8838'],
  ['10:12:12.604', 'I', 'POST /orders/8838/capture'], ['10:12:10.752', 'I', 'migration 0231 done, lock on payments held for 11,882 ms'], ['10:12:10.031', 'I', 'order 8841 marked paid'], ['10:12:09.958', 'W', 'duplicate capture accepted for order 8841'],
  [ZERO, 'E', 'capture failed: lock timeout on payments'], ['10:12:06.870', 'E', 'capture failed: lock timeout on payments'], ['10:12:05.977', 'E', 'capture failed: lock timeout on payments'], ['10:12:04.118', 'E', 'capture failed: lock timeout on payments'],
  ['10:12:03.640', 'I', 'POST /orders/8841/capture'], ['10:12:02.215', 'I', 'GET /orders/8841'], ['10:12:00.551', 'I', 'POST /orders/8838/capture'], ['10:11:59.902', 'I', 'POST /orders/8836/capture'], ['10:11:58.870', 'I', 'migration 0231 started: ALTER TABLE payments'],
  ['10:11:58.406', 'I', 'revision checkout-api-00412 is starting'], ['10:11:57.204', 'I', 'POST /orders, created 8841'], ['10:11:49.338', 'I', 'GET /orders/8836'], ['10:11:42.590', 'I', 'POST /orders, created 8838'],
].map(([a, s, m]) => [a, s, 'checkout-api', m]);
const logStatus = (...a) => stat('checkout-logs', ...a);
const logTab = { id: 'log-tab', name: 'Log tab', states: {
  'Partly loaded': win({ side: sidebar('checkout-logs'), status: logStatus('2,000 entries loaded', 'Back to 10:11:57.204', 'Last request 2.3 s') + budget, main: logPane({ tabRow: logTabs('checkout, all services'), tools: logTools(),
    ed: filter('resource.type="cloud_run_revision"', ['resource.labels.project_id="checkout-prod"', { by: 'h' }]),
    body: histogram(partB, { from: 600, mins: 60, ticks: ['10:00', '10:15', '10:30', '10:45', '11:00'], unloaded: 717.2 / 36 }) + logList('x', `${btn(ic('close'), { c: 'bare' }).replace('<button', '<button title="Hide column jsonPayload.order_id" aria-label="Hide column order_id"')}order_id`, partRows),
    bar: `<div class="bar"><span>Loaded back to <b>10:11:57.204</b>. Nothing before that is loaded yet.</span><span class="grow"></span><span class="dim">Asks for up to 1,000 more</span>${btn('Load older', { c: 'main' })}</div>` }) }),
  'Following while scrolled': win({ doing: 'waiting for log requests', side: '', status: logStatus(`${num(sums(followB).reduce((a, b) => a + b))} entries loaded`, 'Following, last request 3 s ago') + requests(7, 0), main: logPane({ tabRow: logTabs('captures after the fix'), tools: logTools({ range: 'Last 1 hour, UTC+7', follow: 1 }),
    ed: filter('resource.labels.service_name=("checkout-api" OR "payment-worker")'), body: histogram(followB, { from: 604, mins: 60, ticks: ['10:04', '10:19', '10:34', '10:49', '11:04'] }) + logList('plain', '', followRows, btn('12 new entries', { c: 'main', i: 'asc' })) }),
    right: panel('Activity', `<ul class="feed">${[['live', A, 'Run on <b>checkout-logs</b> refused, no requests left for agents', '11:03', '<span class="more">Told to wait 24 s. Your own runs still work.</span>'], ['', A, 'Ran a filter on <b>checkout-logs</b>, 1,000 entries', '11:03', '<span class="more">Received 50 of 1,000 entries, email masked</span>'],
      ['', H, 'You started following <b>captures after the fix</b>', '10:58', ''], ['', A, 'Opened <b>504s since the fix</b>', '10:57', '<span class="more q">“Checking whether the 504s are a separate problem.”</span>'], ['', H, 'You opened <b>payments by order</b> from a log entry', '10:44', '']].map(([c, ...r]) => feedItem(...r, c)).join('')}</ul>`) }),
  'Trace': win({ side: sidebar('checkout-logs'), status: logStatus('13 entries, all loaded', '1.9 s') + budget, main: logPane({ tabRow: tabs(tab('h', 'checkout-api errors', { icon: 'logs' }), tab('h', 'trace 4bf92f35', { on: 1, icon: 'logs' }), tab('h', 'orders by status')), tools: logTools({ range: '09:42 to 10:42, UTC+7' }),
    from: from('log entry 10:12:07.412', 'trace', '<span class="dim">30 minutes before and after</span>'), ed: filter('trace="projects/checkout-prod/traces/4bf92f3577b34da6"'), body: foldedHist(traceRows, '10:12:03.640 to 10:12:10.031') + logList('off', 'From entry', away(traceRows, { '10:12:07.398': { open: captureJson } })),
    bar: '<div class="bar"><span class="mid">Every entry with this trace in the range is loaded. Three services took part.</span></div>' }) }),
  'Around one entry': win({ side: sidebar('checkout-logs'), status: logStatus('22 entries, all loaded', '1.6 s') + budget, main: logPane({ tabRow: tabs(tab('h', 'checkout-api errors', { icon: 'logs' }), tab('h', 'around 10:12:07', { on: 1, icon: 'logs' }), tab('h', 'orders by status')), tools: logTools({ range: '10:11:37 to 10:12:37, UTC+7' }),
    from: from('log entry 10:12:07.412', 'same resource, no other condition', `<span class="dim">30 s before and after</span>${btn('Wider, 60 s each side')}`), ed: filter('resource.type="cloud_run_revision"', 'resource.labels.service_name="checkout-api"'), body: foldedHist(aroundRows, '10:11:42.590 to 10:12:33.902') + logList('off', 'From entry', away(aroundRows)) }) }),
} };

/* ---- 3. log states ---- */
const pop = (items, style = '', cls = '') => `<ul class="pop l-pop ${cls}" style="${style}">${items.join('')}</ul>`;
const li = (a, end = '', cls = '') => `<li class="${cls}">${a}${end ? `<span class="end">${end}</span>` : ''}</li>`;
const smallTools = (...x) => `<div class="tools">${x.join('')}</div>`;
const timeBtn = (x, off) => `<button class="btn"${off ? ' disabled' : ''}>${ic('clock')}${x} ${ic('down')}</button>`;
const runBtn = btn('Run', { c: 'main', k: '⌘↩' });
const shortLogs = (rows, kind = 'plain') => `<div class="logs l-short">${rows.map(logRow(kind)).join('')}</div>`;
const follower = on => `<span class="toggle ${on ? 'on' : ''}"><i></i>Follow new entries</span>`;
const logStates = { id: 'log-states', name: 'Log states', sheet: 1, states: { Default: `<div><h1>States of a log tab</h1><p class="mid">First use, empty, loading and streaming look as on the States screen, which also has “Login has expired”.</p></div>
  ${group('Filter and time range', [
    t('LOG-3', 'Time picker', smallTools(timeBtn('Last 1 hour, UTC+7'), `<button class="btn">Severity ${ic('down')}</button>`, runBtn) + `<div class="pop l-pop l-time" style="top:34px;left:12px"><ul>${['Last 15 minutes', 'Last 1 hour', 'Last 6 hours', 'Last 24 hours', 'Last 7 days'].map((x, i) => li(`<span class="l-tick">${i === 1 ? ic('ok') : ''}</span>${x}`, i === 1 ? '10:04 to 11:04 at the last run' : '', i === 1 ? 'on' : '')).join('')}</ul>
      <div class="l-range"><label class="rowf" for="t-f"><span>From</span><input id="t-f" class="field mono" value="2027-01-01 10:00"></label><label class="rowf" for="t-t"><span>To</span><input id="t-t" class="field mono" value="2027-01-01 11:00"></label>
      <p class="dim sm">UTC+7, as in Settings. Sent as ${mono('03:00Z')} to ${mono('04:00Z')}.</p><div>${btn('Use this range', { c: 'main' })}</div></div></div>`, 'l-h350'),
    t('LOG-2', 'Severity menu', smallTools(timeBtn('10:00 to 11:00, UTC+7'), `<button class="btn">Severity ${ic('down')}</button>`, runBtn) + `<div class="l-push">${filter('resource.type="cloud_run_revision"', ['severity>=ERROR', { by: 'h' }])}</div>` + pop([li(`<span class="l-tick"></span>Any severity`, 'removes the line'), ...[['Info', 'INFO'], ['Warning', 'WARNING'], ['Error', 'ERROR'], ['Critical', 'CRITICAL']].map(([a, b]) => li(`<span class="l-tick">${b === 'ERROR' ? ic('ok') : ''}</span>${a} and above`, mono(`severity&gt;=${b}`), b === 'ERROR' ? 'on' : ''))], 'top:34px;left:40px;width:326px') + `<div class="bar"><span class="mid">Writes ${mono('severity&gt;=ERROR')} into line 2. The text is what runs.</span></div>`),
    t('LOG-3', 'Range set in the filter', smallTools(timeBtn('Range set in filter', 1), `<button class="btn">Severity ${ic('down')}</button>`, runBtn) + filter('resource.type="cloud_run_revision"', 'timestamp&gt;="2027-01-01T03:10:00Z"'.replace('&gt;', '>'), ['timestamp<"2027-01-01T03:15:00Z"', { by: 'h' }]) + inner('<p>Your filter sets <span class="mono">timestamp</span>, so the time picker is off. Remove lines 2 and 3 to use it again.</p>', '<p class="mid">Reads 10:10:00 to 10:15:00, UTC+7.</p>')),
    t('LOG-4', 'Range set by dragging', smallTools(timeBtn('10:10 to 10:18, UTC+7'), btn('Back to 10:00 to 11:00')) + histogram(hourB, { from: 600, mins: 60, ticks: ['10:00', '10:15', '10:30', '10:45', '11:00'], keys: 0, brush: `<div class="brush" style="left:${5 / 30 * 100}%;width:${4 / 30 * 100}%"></div>` }) + `<div class="bar"><span class="grow mid">Run to load only the 8 minutes you marked.</span>${runBtn}</div>`),
    t('LOG-2', 'Filter error', filter('resource.type="cloud_run_revision"', ['severity>=ERROR ⟪ANDD⟫ textPayload:504', { by: 'h' }]) + inner(note('Google rejected the filter', 'Unparseable filter: syntax error at line 2, column 17, token ‘ANDD’', 'e'), '<p class="mid">Nothing was loaded. The entries from your last run were kept.</p>', row(btn('Go to the error', { c: 'main' }), btn('Send to agent', { k: '⌘⇧A' })))),
    t('LOG-6', 'Added from a field, not run yet', filter('resource.type="cloud_run_revision"', 'severity>=ERROR', ['textPayload="lock \\"payments\\"\\nheld"‸', { by: 'h', cur: 1 }]) + inner('<p>Line 3 was added from a log entry. Quotes and line breaks in the value are escaped.</p>') + `<div class="bar"><span class="grow mid">The entries below are from the filter before this.</span>${runBtn}</div>`),
  ])}
  ${group('Google Cloud does not answer as hoped', [
    t('LOG-10', 'No permission', mid('linh@example.com may not read logs in checkout-prod', 'Ask whoever manages the project for the role Logs Viewer, then try again.<br><br><code>roles/logging.viewer</code>', btn('Copy role name', { c: 'main' }) + btn('Try again'))),
    t('LOG-10', 'Unknown project', mid('Google does not know the project “checkout-prd”', 'It does not exist, or linh@example.com cannot see it. Check the project id in the source.', btn('Edit source', { c: 'main' }) + btn('Try again'))),
    t('LOG-10', 'API is off', mid('The Logging API is off in checkout-staging', 'Someone who manages the project can turn it on. It takes a few minutes to work.<br><br><code>gcloud services enable logging.googleapis.com \\<br>--project=checkout-staging</code>', btn('Copy command', { c: 'main' }) + btn('Try again')), 'l-wide'),
    t('LOG-10', 'gcloud is silent', mid('gcloud gave no answer for 60 s', 'Tandem ended it, and nothing was loaded. If it happens again, run the same command in your terminal to see what it waits for.', btn('Run again', { c: 'main' }) + btn('Copy gcloud command'))),
    t('LOG-2', 'Empty answer, but failed', mid('gcloud failed', 'It sent an empty list and then ended with code 1, so this does not mean there are no entries.<br><br><code>503 The service is currently unavailable.</code>', btn('Run again', { c: 'main' }) + btn('Show what gcloud said'))),
    t('LOG-5', 'Entry without a message, entry that cannot be read', shortLogs([['10:12:10.440', 'I', 'provider-gateway', { html: '<span class="dim">capture_id</span> cap_3QkV8841c' }, {}], ['', '', '', '', { raw: '{"insertId":"1k9x2c4f8a1d2","jsonPayl' }], ...logRows.slice(0, 2).map(r => r.slice(0, 4))]) + '<div class="bar"><span class="mid">1 of 916 entries could not be read. The others are complete.</span></div>'),
  ])}
  ${group('Following, and the request budget', [
    t('LOG-8', 'Stopped after 30 minutes', smallTools(timeBtn('Last 1 hour, UTC+7'), '<span class="grow"></span>', follower(0)) + shortLogs(followRows.slice(0, 4)) + `<div class="bar l-two"><span class="grow"><b>Following stopped at 11:33.</b> No input for 30 minutes.</span>${btn('Follow again', { c: 'main' })}</div>`),
    t('LOG-8', 'Two tabs follow already', smallTools(timeBtn('Last 1 hour, UTC+7'), '<span class="grow"></span>', follower(0)) + inner('<p><b>Two tabs already follow checkout-prod</b></p><p class="mid">More would use up the requests for everything else. Stop one to follow here.</p>', `<ul class="l-list2">${['captures after the fix', 'payment-worker'].map(n => `<li>${H}<span class="grow cut">${n}</span>${btn('Stop it and follow here')}</li>`).join('')}</ul>`)),
    t('LOG-8, LOG-9', 'Following, no requests left', smallTools(timeBtn('Last 1 hour, UTC+7'), '<span class="grow"></span>', follower(1)) + shortLogs(followRows.slice(0, 4)) + `<div class="bar l-two"><span class="grow"><b>No requests left until 11:04:12.</b> Then it catches up, without a gap.</span></div>`),
    t('LOG-9', 'No requests left for your run', mid('Your run starts in 0:18', 'This minute’s 40 requests to checkout-prod are used. It starts by itself, so you can go on working.', btn('Cancel', { k: '⌘.' }))),
    t('LOG-9', 'No requests left for the agent', `<ul class="feed">${feedItem(A, 'Run on <b>checkout-logs</b> refused, no requests left for agents', '11:03', '<span class="more">Told to wait 24 s. It has used its 20 for this minute. Your own runs still work.</span>', 'live')}${feedItem(A, 'Ran a filter on <b>checkout-logs</b>, 1,000 entries', '11:03', '<span class="more">Received 50 of 1,000 entries, email masked</span>')}</ul><footer class="status l-foot">${requests(11, 0)}</footer>`),
    t('LOG-9', 'Google says the limit is reached', mid('Google’s limit for checkout-prod is reached', 'Others read from this project too, and everyone shares 60 requests a minute. Your run starts again by itself in 0:41.', btn('Cancel', { k: '⌘.' }))),
  ])}
  ${group('Take logs elsewhere', [
    t('LOG-11', 'Copy or export', smallTools('<span class="grow"></span>', follower(0), `<button class="btn">Copy or export ${ic('down')}</button>`) + pop(['<li class="l-g">Entry 10:12:07.412</li>', li('Copy as JSON', '', 'on'), '<li class="l-g">This filter and range</li>', li('Copy gcloud command', 'quoted for the shell'), li('Copy Logs Explorer link'), '<li class="l-g">916 loaded entries</li>', li('Export…', '<kbd>⌘⇧S</kbd>')], 'top:34px;right:10px;width:306px'), 'l-h250'),
    t('LOG-11', 'The command that is copied', inner(`<p class="mid">Returns the same entries in a terminal.</p><pre class="codeb l-wrap">${esc(`gcloud logging read '(
resource.type="cloud_run_revision"
severity>=ERROR
)
AND timestamp>="2027-01-01T03:00:00Z"
AND timestamp<"2027-01-01T04:00:00Z"' \\
  --project=checkout-prod --order=desc \\
  --account=linh@example.com --limit=1000`)}</pre>`)),
    t('LOG-11', 'Export', inner('<div class="rowf"><span>Entries</span><span class="seg l-self"><span>1 selected</span><span class="on">916 loaded</span></span></div>', '<div class="rowf"><span>Format</span><span class="seg l-self"><span>CSV</span><span class="on">JSON</span><span>Markdown</span></span></div>', '<p class="mid">Not the full count in Cloud Logging. To get more, load older entries first.</p>', '<p class="mid">Nothing is masked in the file. It can contain email addresses and tokens.</p>', row(btn('Export 916 entries', { c: 'main' }), btn('Do not export', { k: 'Esc' })))),
  ])}` } };

/* ---- 4. pivot rules ---- */
const ruleList = [
  ['Open payments by order', 'jsonPayload.order_id', 'payments on prod-replica'], ['Open order', 'jsonPayload.order_id', 'orders on prod-replica'], ['Open attempts by payment', 'jsonPayload.payment_id', 'payment_attempts on prod-replica'],
  ['Xem hoàn tiền', 'jsonPayload.refund_id', 'refunds on prod-replica'], ['Open refund by capture', 'jsonPayload.capture_id', 'Column refunds.capture_ref is gone', 1], ['Open invoice', 'jsonPayload.invoice_id', 'Source billing-replica was removed', 1],
];
const rulePane = ({ on, draft, body }) => `<section class="pane">${tabs(tab('h', 'checkout-api errors', { icon: 'logs' }), tab('h', 'Pivot rules', { on: 1, icon: '' }))}<div class="l-split"><div class="l-rules"><div class="sec">Pivot rules ${btn('New rule', { i: 'plus' })}</div>
  <ul>${draft ? `<li class="on"><b class="cut">${draft}</b><span class="mono cut dim">jsonPayload.capture_id</span><span class="cut mid">Not saved yet</span></li>` : ''}${ruleList.map(([n, f, s, bad]) => `<li class="${n === on ? 'on' : ''}"><b class="cut">${n}</b><span class="mono cut dim">${f}</span><span class="cut ${bad ? 'bad' : 'mid'}">${bad ? ic('warn') : ''}<span class="cut">${s}</span></span></li>`).join('')}</ul></div><div class="l-rule">${body}</div></div></section>`;
const edBox = (lines, c = '') => `<div class="l-edbox ${c}">${editor(lines)}</div>`;
const rrow = (l, x) => `<div class="rowf l-top"><span>${l}</span>${x}</div>`;
const input = (id, v, c = 'mono', label = '') => `<input id="${id}" class="field ${c}" value="${esc(v)}"${label ? ` aria-label="${label}"` : ''}>`;
const ruleForm = ({ name, fieldPath, lines, bad, err = '', back, backText, trial, foot, head = '', acts = '' }) => `${head}<div class="l-body"><div class="r"><h2 class="grow">${name}</h2>${acts}</div>
  ${rrow('Name', `<div class="l-stack">${input('r-n', name, '')}<span class="dim">This is the text of the button beside the field.</span></div>`)}
  ${rrow('Log field', `<div>${input('r-f', fieldPath)}</div>`)}
  ${rrow('Opens in', `<div>${source('prod-replica', 'production')}</div>`)}
  ${rrow('Statement', `<div class="l-stack">${edBox(lines, bad ? 'l-bad' : '')}${err || '<span class="dim">One read with one parameter. The value is always bound, never pasted into the text.</span>'}</div>`)}
  ${rrow('Way back', `<div class="l-stack">${back}<span class="dim">${backText}</span></div>`)}</div>
  ${trial}<div class="bar l-footer">${foot}</div>`;
const payRow = [['9128', '8841', 'captured', 'cap_3QkV8841c', '99000', '2027-01-01 10:12:09+07']];
const payCols = [['id', 'int8', { num: 1 }], ['order_id', 'int8', { num: 1, fk: 1 }], ['status', 'payment_status'], ['provider_ref', 'text'], ['amount_vnd', 'numeric', { num: 1 }], ['captured_at', 'timestamptz']];
const refSql = ['SELECT id, order_id, status, provider_ref,', '       amount_vnd, captured_at', 'FROM payments', 'WHERE provider_ref = :capture_id;‸'];
const ruleAct = btn('Duplicate') + btn('Delete');
const pivotRules = { id: 'pivot-rules', name: 'Pivot rules', states: {
  'New rule tried': win({ side: sidebar(''), status: stat('6 rules, 2 not offered', 'Rule not saved yet') + budget, main: rulePane({ draft: 'Open payment by reference', body: ruleForm({ name: 'Open payment by reference', fieldPath: 'jsonPayload.capture_id', head: from('log entry 10:12:09.950', 'jsonPayload.capture_id'),
    lines: refSql.map((l, i) => [l, { in: 1, by: 'h', cur: i === 3 }]), back: `<button class="btn l-self mono">payments.provider_ref ${ic('down')}</button>`, backText: 'Cells in this column offer “Find in checkout-logs”, filtered by the log field.',
    trial: `<div class="l-trial"><div class="r"><b>Try it</b><label class="mono" for="r-v">:capture_id</label><input id="r-v" class="field mono" value="cap_3QkV8841c" style="width:150px"><span class="dim cut">text, from the log entry</span><span class="grow"></span>${btn('Try with this value')}</div></div><div class="l-trialrows">${grid(payCols, payRow)}</div>`,
    foot: `<span>${ic('ok')}</span><span class="grow">1 row in 6 ms, the same rows the button will open.</span>${btn('Discard')}${btn('Save rule', { c: 'main' })}` }) }) }),
  'Cannot be saved': win({ side: sidebar(''), status: stat('6 rules, 2 not offered', 'Rule not saved yet') + budget, main: rulePane({ draft: 'Open payment by reference', body: ruleForm({ name: 'Open payment by reference', fieldPath: 'jsonPayload.capture_id', head: from('log entry 10:12:09.950', 'jsonPayload.capture_id'), bad: 1, err: note('This is not a read', 'The statement is a DELETE. A rule runs as soon as you press its button, so it can only read.', 'e'),
    lines: [['⟪DELETE⟫ FROM payments', { in: 1, by: 'h' }], ['WHERE provider_ref = :capture_id;‸', { in: 1, by: 'h', cur: 1 }]], back: `<button class="btn l-self mono">payments.provider_ref ${ic('down')}</button>`, backText: 'Cells in this column offer “Find in checkout-logs”, filtered by the log field.',
    trial: `<div class="l-trial"><div class="r"><b>Try it</b><label class="mono" for="r-v2">:capture_id</label><input id="r-v2" class="field mono" value="cap_3QkV8841c" style="width:150px"><span class="dim cut">text, from the log entry</span><span class="grow"></span>${off(btn('Try with this value'))}</div></div>`,
    foot: `<span class="grow">Change the statement to a SELECT, then try it once to save.</span>${btn('Discard')}${off(btn('Save rule', { c: 'main' }))}` }) }) }),
  'Broken rule': win({ side: sidebar(''), status: stat('6 rules, 2 not offered') + budget, main: rulePane({ on: 'Open refund by capture', body: ruleForm({ name: 'Open refund by capture', fieldPath: 'jsonPayload.capture_id', acts: ruleAct, bad: 1, head: bar('<b>This rule is not offered.</b><span>Column refunds.capture_ref no longer exists on prod-replica. The button stays hidden until the rule works again.</span>', '', 'w'),
    err: note('42703', 'column r.capture_ref does not exist. Similar columns: provider_ref, captured_by', 'e'), lines: [['SELECT r.id, r.payment_id, r.amount_vnd, r.created_at', { in: 1, by: 'h' }], ['FROM refunds r', { in: 1, by: 'h' }], ['WHERE ⟪r.capture_ref⟫ = :capture_id;', { in: 1, by: 'h' }]],
    back: `<button class="btn l-self mono l-badline">refunds.capture_ref ${ic('down')}</button>`, backText: 'This column is gone too. Choose another, or none.',
    trial: `<div class="l-trial"><div class="r"><b>Try it</b><label class="mono" for="r-v3">:capture_id</label><input id="r-v3" class="field mono" value="cap_3QkV8841c" style="width:150px"><span class="dim cut">text</span><span class="grow"></span>${btn('Try with this value')}</div></div>`,
    foot: `<span class="grow">Last worked on 2026-12-29.</span>${off(btn('Save changes', { c: 'main' }))}` }) }) }),
} };

/* ---- 5. pivot and workspace states ---- */
const ddTable = (rows, sel) => `<div class="l-peek">${grid(...rows, { cell: sel })}</div>`;
const pivotTabs = (...x) => tabs(...x).replace(/<div class="tab" title="New tab[^]*?<\/div>/, '');
const params = (n, v, type, bad = '') => `<div class="params"><label class="mono" for="s-${n}${v.length}">:${n}</label><input id="s-${n}${v.length}" class="field mono ${bad ? 'l-badline' : ''}" value="${esc(v)}" style="width:130px"><span class="dim cut">${type}</span></div>`;
const dlg = (h, body, foot) => `<div class="l-dialog"><h3>${h}</h3>${body}<div class="r">${foot}</div></div>`;
const pivotStates = { id: 'pivot-states', name: 'Pivot and workspace states', sheet: 1, states: { Default: `<div><h1>States of pivots and workspaces</h1><p class="mid">The ordinary way from a log field to rows, and from a cell with a rule to logs, is on “Logs beside SQL”.</p></div>
  ${group('From a log entry to rows', [
    t('PIV-2', 'Value has the wrong type', `<div class="from"><span class="dim">Opened from</span><a href="#logs">log entry 10:14:22.871</a></div>${editor([['SELECT id, status FROM payments', { in: 1 }], ['WHERE order_id = :order_id;', { in: 1 }]])}${params('order_id', 'web-8841', 'int8, from the log entry', 1)}` + inner(note('Not run', '“web-8841” is not an int8. Change the value, then run.', 'e'), row(runBtn))),
    t('PIV-2', 'No rows, and the replica is late', `<div class="from"><span class="dim">Opened from</span><a href="#logs">log entry 11:02:59.480</a></div>` + mid('No row in orders with id 8902', 'prod-replica is 42 s behind, so the row may not have arrived yet.', btn('Run again', { c: 'main', k: '⌘↩' }))),
    t('PIV-2', 'You edited the tab of this rule', pivotTabs(tab('h', 'payments by order'), tab('h', 'payments by order 2', { on: 1 })) + `<div class="from"><span class="dim">Opened from</span><a href="#logs">log entry 10:12:07.412</a></div>` + inner('<p class="mid">A new tab, because you changed the text of “payments by order”.</p>') + ddTable([payCols.slice(0, 4), [['9127', '8841', 'captured', 'cap_3QkV8841b'], ['9128', '8841', 'captured', 'cap_3QkV8841c']]])),
  ])}
  ${group('From a cell to logs', [
    t('PIV-3', 'Cell without a rule', ddTable([[['id', 'int8', { num: 1 }], ['status', 'payment_status'], ['last_error', 'text']], [['9121', 'capture_failed', 'provider returned 504'], ['9124', 'capture_failed', 'lock timeout']]], (y, x) => y === 1 && x === 2 ? 'sel a1' : '') + pop([li('Search logs for “lock timeout”', '<kbd>⌥↩</kbd>', 'on'), '<li class="l-g">In checkout-logs, used last. 15 minutes around 10:12:04.</li>', li('Make a pivot rule from this column…'), li('Copy', '<kbd>⌘C</kbd>')], 'top:90px;left:40px;width:324px')),
    t('PIV-3', 'Time cell', ddTable([[['id', 'int8', { num: 1 }], ['captured_at', 'timestamptz']], [['9127', '2027-01-01 10:12:07+07'], ['9128', '2027-01-01 10:12:09+07']]], (y, x) => y === 0 && x === 1 ? 'sel a1' : '') + pop([li('Logs around 10:12:07', '<kbd>⌥↩</kbd>', 'on'), '<li class="l-g">In checkout-logs, 5 minutes each side</li>', li('Copy', '<kbd>⌘C</kbd>'), li('Add a note', '<kbd>⌥⌘N</kbd>')], 'top:62px;left:80px;width:270px')),
    t('PIV-3', 'Logs around a time', `<div class="from"><span class="dim">Opened from</span><a href="#logs">payments by order, row 1</a><span class="mono dim">captured_at</span></div>${smallTools(timeBtn('10:07:07 to 10:17:07, UTC+7'), runBtn)}${filter('')}` + shortLogs(logRows.slice(2, 5).map(r => r.slice(0, 4))) + '<div class="bar"><span class="mid">No filter, only the range. 1,000 entries loaded.</span></div>'),
    t('PIV-3', 'Time without a zone', dlg('Which zone is settled_at in?', `<p class="mid">The column is a ${mono('timestamp')}, which stores no zone. Tandem asks once for prod-replica and remembers the answer.</p><ul class="modes l-zone"><li class="on"><span class="radio"></span><b>UTC</b><span class="mid">10:12:07 means 17:12:07, UTC+7</span></li><li><span class="radio"></span><b>UTC+7</b><span class="mid">10:12:07 means 10:12:07, UTC+7</span></li></ul>`, btn('Show logs around it', { c: 'main' }) + btn('Not now', { k: 'Esc' }))),
    t('PIV-3', 'Awkward value, no entries', `<div class="from"><span class="dim">Opened from</span><a href="#logs">refunds today, row 4</a><span class="mono dim">reason</span></div>${filter('"a\\"b\\\\c"')}` + mid('No entries contain a"b\\c', 'Searched 09:57 to 10:27 in checkout-logs.', btn('Search the last 24 hours', { c: 'main' }))),
  ])}
  ${group('Workspaces', [
    t('TAB-5', 'New workspace', dlg('New workspace', `${field('Name', 'Đối soát tháng 12', 'w-n', '')}<p class="mid">It starts without tabs or notes. Sources, history and saved queries are the same everywhere. “Checkout incident” is closed and kept as it is.</p>`, btn('Create and open', { c: 'main' }) + btn('Stay here', { k: 'Esc' }))),
    t('TAB-5', 'Delete a workspace', dlg('Delete “Slow search”?', '<p class="mid">Its 5 tabs and 2 notes are deleted. This cannot be undone. Sources, history and saved queries stay.</p>', btn('Delete 5 tabs and 2 notes') + btn('Keep it', { c: 'focus', k: 'Esc' }))),
    t('TAB-5', 'The agent asks for a closed workspace', `<ul class="feed">${feedItem(A, 'Asked for a result from <b>Slow search</b>, which is closed', '11:08', '<span class="more">Was told the result is no longer available</span>', 'live')}${feedItem(H, 'You opened <b>Checkout incident</b>', '11:07', '<span class="more">4 tabs, 5 notes</span>')}${feedItem(A, 'Query on <b>products</b> cancelled by switching', '11:07', '<span class="more">After 3.2 s, in Slow search</span>')}</ul>`),
  ])}` } };

/* ---- 6. the incident workspace ---- */
const ordersPane = (over = '', badge = 'running') => `<section class="pane">${tabs(tab('h', 'orders by status', { on: 1 }), tab('a', 'attempts for 8841', { badge }), tab('h', 'fix order 8841', { badge: '<span class="mid">not committed</span>' }), tab('h', 'checkout-api errors', { icon: 'logs' }))}
  <div class="work production">${tools({ right: send })}${editor(ordersSql)}
  ${paramRow('w-s', 'since', '2027-01-01 10:00:00+07', 'timestamptz')}
  <div class="res">${rtabs('Results', rowTools)}<div class="scroll">${grid(orderCols, orders)}</div></div></div>${over}</section>`;
const wsMenu = `<ul class="pop l-ws"><li class="l-g">Workspaces</li>${[['Checkout incident', 'open, 4 tabs, 5 notes', 1], ['Hoàn tiền trùng, tháng 12', '6 tabs, 11 notes'], ['Slow search', '5 tabs, 2 notes'], ['Everyday', '9 tabs']].map(([n, d, on]) => li(`<span class="l-tick">${on ? ic('ok') : ''}</span>${n}`, d, on ? 'on' : '')).join('')}
  <li class="l-rule1"><span class="l-tick">${ic('plus')}</span>New workspace…</li><li><span class="l-tick"></span>Rename Checkout incident…</li><li><span class="l-tick"></span>Delete Checkout incident…</li><li class="l-rule1"><span class="l-tick"></span>Write an incident summary…</li><li class="l-g l-rule1">Claude Code sees only the open one</li></ul>`;
const withMenu = s => s.replace(/(<button class="btn bare")(><b>Checkout incident<\/b>.*?<\/button>)/, (_, a, b) => `<span class="l-anchor">${a} aria-expanded="true"${b}${wsMenu}</span>`);
const switchQ = `<div class="l-dialog l-float" role="dialog" aria-label="Switch workspace"><h3>Switch to “Slow search”?</h3><p class="mid">Nothing continues out of sight, so this happens first:</p>
  <ul class="l-list2"><li>${A}<span class="grow"><b>Query on payment_attempts is cancelled</b><br><span class="mid">attempts for 8841, running for 1.8 s</span></span>${btn('Go to the tab')}</li><li>${H}<span class="grow"><b>1 changed row in orders is rolled back</b><br><span class="mid">fix order 8841, transaction open for 2:10 on staging-primary</span></span>${btn('Go to the tab')}</li></ul>
  <p class="mid">Tabs, text and notes of “Checkout incident” are kept.</p><div class="r">${btn('Cancel, roll back and switch', { c: 'big' })}${btn('Stay here', { c: 'big focus', k: 'Esc' })}</div></div>`;
const summaryText = values => `# Checkout incident
2027-01-01, 10:30 to 10:42, UTC+7

## 10:30 Note by you, tab "orders by status"
Dùng lại câu này cho báo cáo sự cố.

\`\`\`sql
SELECT o.id, o.created_at, o.status, c.full_name, c.email,
       o.total_vnd, p.provider, p.last_error
FROM orders o
JOIN customers c ON c.id = o.customer_id
LEFT JOIN payments p ON p.order_id = o.id
WHERE o.status = 'capturing'
  AND o.created_at >= :since
ORDER BY o.created_at DESC;
\`\`\`

## 10:31 Note by you, total_vnd of order 8855
Đối chiếu lại với cổng thanh toán.
${values ? '\n| id | status | email | total_vnd |\n| --- | --- | --- | --- |\n| 8855 | capturing | khue.vd@example.com | 1050000 |\n' : ''}
## 10:33 Note by you, order 8841
Khách gọi lên tổng đài lúc 10:20, bị trừ tiền hai lần. Ưu tiên đơn này.
${values ? '\n| id | status | email | total_vnd |\n| --- | --- | --- | --- |\n| 8841 | capturing | vy.dk@example.com | 99000 |\n' : ''}
## 10:33 Note by Claude Code, status of order 8841
Still "capturing", but the provider has two captures for it:
cap_3QkV8841b and cap_3QkV8841c.

## 10:40 Note by you, log entry 10:12:07.412
Bắt đầu ngay sau khi migration 0231 khóa bảng payments.
${values ? '\n    10:12:07.412 ERROR checkout-api capture failed: lock timeout on payments\n' : ''}
## 10:42 Committed on staging-primary, 37 rows
Written by Claude Code, approved and committed by you.

\`\`\`sql
UPDATE orders
SET status = 'payment_failed', updated_at = now()
WHERE status = 'capturing'
  AND created_at < now() - interval '10 minutes';
\`\`\``;
const check = (id, l, d, on, off) => `<li><input type="checkbox" id="${id}"${on ? ' checked' : ''}><label for="${id}"><b>${l}</b><br><span class="mid">${d}</span></label></li>`;
const mdLines = s => esc(s).split('\n').map(l => `<span class="${/^#/.test(l) ? 'b' : /^```/.test(l) ? 'dim' : ''}">${l || ' '}</span>`).join('\n');
const summary = v => `<section class="pane">${tabs(tab('h', 'orders by status'), tab('a', 'attempts for 8841'), tab('h', 'Summary', { on: 1, icon: '' }))}<div class="l-split"><div class="l-opts"><h2>Incident summary</h2><p class="mid">In order of time, from this workspace.</p>
  <ul class="l-checks">${check('i-n', 'Notes', '4 by you, 1 by Claude Code', 1)}${check('i-s', 'Their statements', '1 statement', 1)}${check('i-w', 'Committed writes', '1, with who approved it', 1)}${check('i-r', 'Row values', 'The 2 rows that have notes', v)}${check('i-l', 'Log lines', 'The 1 entry that has a note', v)}</ul>
  ${v ? note('Full values', 'The text now contains 2 email addresses. The agent never sees them, but readers of this text will.') : '<p class="mid">Without the last two, the text holds no values except those in notes and statements.</p>'}
  <div class="r">${btn('Copy Markdown', { c: 'main' })}${btn('Save as file…')}</div></div><div class="l-md"><pre class="mono">${mdLines(summaryText(v))}</pre></div></div></section>`;
const busy = stat('Connected', 'PostgreSQL 16.4', '34 rows, all loaded', '184 ms', 'Revision 12') + budget;
const incident = { id: 'incident', name: 'Incident workspace', states: {
  'Workspace menu': withMenu(win({ doing: 'running a query on payment_attempts', main: ordersPane(), status: busy })),
  'Question when switching': win({ doing: 'running a query on payment_attempts', main: ordersPane(switchQ), status: busy }),
  'Summary': win({ main: summary(0), status: stat('5 notes', '1 committed write', 'Nothing is saved until you choose') + budget }),
  'Summary with values': win({ main: summary(1), status: stat('5 notes', '1 committed write', 'Nothing is saved until you choose') + budget }),
} };

/* ---- 7. chart. Series are neutral: lightness steps --series-1 to 4, plus line pattern and names at the line ends. ---- */
const withChart = ['Results', 'Chart', 'Plan', 'Raw'];
const sqlPane = ({ tabRow, e = 'production', src = 'prod-replica', commit, ed, par = '', res }) => `<section class="pane">${tabRow}<div class="work ${e === 'production' ? 'production' : 'other'}">${tools({ name: src, e, commit, right: send })}${ed}${par}<div class="res">${res}</div></div></section>`;
const chip = (n, name, line) => `<span class="l-chip ${line ? 'line' : ''}"><i class="l-s${n}"></i>${name}<button aria-label="Remove ${name}" title="Remove">${ic('close')}</button></span>`;
const chartBar = ({ kind, across, up, end }) => `<div class="l-cbar"><span class="seg">${['Bars', 'Line'].map(k => `<span class="${k === kind ? 'on' : ''}">${k}</span>`).join('')}</span><span class="dim">Across</span><button class="btn mono">${across} ${ic('down')}</button><span class="dim">Up</span>${up.map((n, i) => chip(i + 1, n, kind === 'Line')).join('')}${btn('Add column', { c: 'bare', i: 'plus' })}<span class="grow"></span>${end}</div>`;
const yGrid = (max, step) => Array.from({ length: max / step + 1 }, (_, i) => `<div class="l-y" style="bottom:${i * step / max * 100}%"><span>${num(i * step)}</span></div>`).join('');
const plot = (ys, body, xs, foot = '') => `<div class="l-chart" tabindex="0" role="img" aria-label="Chart. Arrow keys move between points, the Results tab has every value."><div class="l-plot">${ys}${body}</div><div class="l-xs">${xs}</div></div>${foot}`;
const errRows = [['lock_timeout', 412, 118], ['provider_504', 96, 71], ['card_declined', 74, 69], ['rate_limited', 31, 22], [null, 18, 17], ['invalid_amount', 9, 9], ['network_reset', 6, 6]];
const barPlot = plot(yGrid(500, 100), `<div class="l-bars">${errRows.map(([n, a, b], i) => `<div class="l-band ${i === 0 ? 'on' : ''}" data-tip="${n ?? 'NULL'}&#10;${a} attempts&#10;${b} orders"><i class="l-s1" style="height:${a / 5}%">${i === 0 ? `<b>${a}</b>` : ''}</i><i class="l-s2" style="height:${b / 5}%">${i === 0 ? `<b>${b}</b>` : ''}</i>${i === 0 ? `<div class="l-tip"><span class="dim mono">lock_timeout</span><span><i class="l-s1"></i><b>412</b> attempts</span><span><i class="l-s2"></i><b>118</b> orders</span></div>` : ''}</div>`).join('')}</div>`,
  errRows.map(([n]) => `<span>${n ?? '<span class="null">NULL</span>'}</span>`).join(''));
// This tab loads 10,000 rows at a time, chosen at "Load more". 10,000 loaded minutes, drawn as the highest of every 25 rows, as the note under the chart says.
const noise = i => { const x = Math.sin(i * 12.9898) * 43758.5453; return x - Math.floor(x); };
const minute = i => { const h = (i / 60) % 24, day = 22 + 20 * Math.sin((h - 8) / 24 * 2 * Math.PI) + 7 * Math.sin((h - 9) / 12 * 2 * Math.PI); const cap = Math.max(0, Math.round(day + 9 * noise(i))); return [cap, Math.round(cap * .06 + 2.2 * noise(i + 7) + (i > 6010 && i < 6130 ? 24 * Math.sin((i - 6010) / 120 * Math.PI) : 0))]; };
const pts = Array.from({ length: 400 }, (_, k) => [0, 1].map(s => Math.max(...Array.from({ length: 25 }, (_, j) => minute(k * 25 + j)[s]))));
const path = s => pts.map((p, i) => `${i ? 'L' : 'M'}${(i / 399 * 1000).toFixed(1)} ${(1000 - p[s] / 60 * 1000).toFixed(0)}`).join('');
const cross = 243, tip = pts[cross], tipAt = i => { const m = i * 25; return `2026-12-0${1 + Math.floor(m / 1440)} ${pad(Math.floor(m % 1440 / 60))}:${pad(m % 60)}`; };
const linePlot = plot(yGrid(60, 20), `<svg class="l-lines" viewBox="0 0 1000 1000" preserveAspectRatio="none" aria-hidden="true"><path class="l-p2" d="${path(1)}"/><path class="l-p1" d="${path(0)}"/></svg>
  <div class="l-cross" style="left:${cross / 399 * 100}%"><u class="l-s1" style="bottom:${tip[0] / .6}%"></u><u class="l-s2" style="bottom:${tip[1] / .6}%"></u><div class="l-tip"><span class="dim mono">${tipAt(cross)} to ${tipAt(cross + 1).slice(11)}</span><span><i class="l-s1"></i><b>${tip[0]}</b> captured</span><span><i class="l-s2 l-dash"></i><b>${tip[1]}</b> timed_out</span></div></div>
  <div class="l-ends"><span style="bottom:${pts[399][0] / .6}%">captured</span><span style="bottom:${pts[399][1] / .6}%">timed_out</span></div><div class="l-cut"><span>Loaded rows end here</span></div>`,
  [1, 2, 3, 4, 5, 6, 7].map(d => `<span style="left:${(d - 1) * 1440 / 9999 * 100}%">12-0${d}</span>`).join(''));
const chartScreen = { id: 'chart', name: 'Chart', states: {
  'Bars': win({ side: sidebar('payment_attempts'), status: stat('Connected', 'PostgreSQL 16.4', '7 rows, all loaded', '96 ms', 'Revision 3') + budget, main: sqlPane({ tabRow: tabs(tab('h', 'orders by status'), tab('h', 'failures by code', { on: 1 }), tab('a', 'attempts for 8841')),
    ed: editor([['SELECT error_code, count(*) AS attempts,', { in: 1, by: 'h' }], ['       count(DISTINCT order_id) AS orders', { in: 1, by: 'h' }], ['FROM payment_attempts JOIN payments p ON p.id = payment_id', { in: 1 }], ["WHERE payment_attempts.status <> 'captured'", { in: 1, by: 'h' }], ['GROUP BY error_code ORDER BY attempts DESC;', { in: 1 }]]),
    res: rtabs('Chart', btn('Export', { c: 'bare' }), withChart) + chartBar({ kind: 'Bars', across: 'error_code', up: ['attempts', 'orders'], end: '<span class="mid">All 7 rows</span>' }) + barPlot }) }),
  'Line of a partial result': win({ side: sidebar('payment_attempts'), status: stat('Connected', 'PostgreSQL 16.4', '10,000 rows, more available', '412 ms', 'Revision 2') + budget, main: sqlPane({ tabRow: tabs(tab('h', 'orders by status'), tab('h', 'captures per minute', { on: 1 }), tab('a', 'attempts for 8841')),
    ed: editor([['SELECT minute, captured, timed_out', { in: 1, by: 'h' }], ['FROM capture_stats', { in: 1, by: 'h' }], ["WHERE minute >= timestamptz '2026-12-01 00:00+07'", { in: 1, by: 'h' }], ['ORDER BY minute;', { in: 1, by: 'h' }]]),
    res: rtabs('Chart', btn('Export', { c: 'bare' }), withChart) + bar('<b>Not the whole result.</b><span>10,000 rows, up to 2026-12-07 22:39. More exist and are not in the chart.</span>', moreBtn('Load 10,000 more'), 'w') + chartBar({ kind: 'Line', across: 'minute', up: ['captured', 'timed_out'], end: '<span class="mid">First 10,000 rows</span>' }).replace('l-s2', 'l-s2 l-dash') + linePlot + '<p class="l-cfoot dim sm">Each point is the highest of 25 rows. Every value is on the Results tab.</p>' }) }),
} };

/* ---- 8. edit rows in the grid ---- */
const edCols = [['id', 'int8, key', { num: 1 }], ['customer_id', 'int8', { num: 1, fk: 1 }], ['status', 'order_status'], ['total_vnd', 'numeric', { num: 1 }], ['note', 'text'], ['created_at', 'timestamptz'], ['updated_at', 'timestamptz']];
const was = (a, b) => ({ html: `<span class="old">${a}</span> → <span class="new">${b}</span>` });
const nul = '<span class="null">NULL</span>', emp = '<span class="empty">empty</span>';
const edRows = ({ editing } = {}) => [
  [{ html: '<span class="dim">default</span>' }, '20411', 'new', '99000', { html: emp }, { html: '<span class="dim">default</span>' }, { html: '<span class="dim">default</span>' }],
  ['8847', '20398', 'paid', '466000', null, '2027-01-01 10:12:56+07', '2027-01-01 10:13:20+07'], ['8843', '20377', 'paid', '2159000', '', '2027-01-01 10:12:32+07', '2027-01-01 10:12:51+07'],
  ['8841', '20411', was('capturing', 'paid'), '99000', editing ? { html: '<span class="l-cell"><input aria-label="note of order 8841" value="Đã hoàn tiền lần hai"></span>' } : was(nul, 'Đã hoàn tiền lần hai'), '2027-01-01 10:11:57+07', '2027-01-01 10:12:10+07'],
  ['8837', '20405', 'payment_failed', '741000', was('kiểm tra lại', nul), '2027-01-01 10:11:22+07', '2027-01-01 10:41:22+07'], ['8835', '20398', 'payment_failed', '1057000', null, '2027-01-01 10:10:58+07', '2027-01-01 10:41:22+07'],
  ['8831', '20377', 'payment_failed', '332000', '', '2027-01-01 10:10:23+07', '2027-01-01 10:41:22+07'], ['8829', '20364', 'payment_failed', '1304000', 'đơn thử', '2027-01-01 10:09:59+07', '2027-01-01 10:41:22+07'],
  ['8825', '20352', 'payment_failed', '2166000', null, '2027-01-01 10:09:24+07', '2027-01-01 10:41:22+07'], ['8823', '20349', 'payment_failed', '107000', null, '2027-01-01 10:08:49+07', '2027-01-01 10:41:22+07'],
];
const edClass = (y, x) => y === 0 && x > 0 && x < 5 || y === 3 && (x === 2 || x === 4) || y === 4 && x === 4 ? 'l-edit' : y === 7 ? 'l-gone' : '';
// The row number makes room for a word, so a changed row is not told apart by tint alone.
const edGrid = o => { let s = `<div class="l-edgrid">${grid(edCols, edRows(o), { cell: edClass, first: 0 })}</div>`; for (const [y, w, c] of [[0, 'new', ''], [3, o?.conflict ? `${ic('warn')}conflict` : 'edited', o?.conflict ? 'bad' : ''], [4, 'edited', ''], [7, 'deleted', '']]) s = s.replace(`<td class="i">${y}</td>`, `<td class="i l-mark ${c}"><span>${w}</span></td>`); return s; };
const edSql = `UPDATE public.orders
SET status = 'paid', note = 'Đã hoàn tiền lần hai'
WHERE id = 8841 AND status = 'capturing' AND note IS NULL;

UPDATE public.orders SET note = NULL
WHERE id = 8837 AND note = 'kiểm tra lại';

INSERT INTO public.orders (customer_id, status, total_vnd, note)
VALUES (20411, 'new', 99000, '');

DELETE FROM public.orders
WHERE id = 8829 AND customer_id = 20364 AND status = 'payment_failed' AND total_vnd = 1304000
  AND note = 'đơn thử' AND created_at = '2027-01-01 10:09:59+07' AND updated_at = '2027-01-01 10:41:22+07';`;
const edTabs = tabs(tab('h', 'orders by status'), tab('h', 'orders', { on: 1, badge: '<span class="mid">4 changes</span>' }), tab('h', 'checkout-api errors', { icon: 'logs' }));
const edPane = (o, under) => sqlPane({ tabRow: edTabs, e: 'staging', src: 'staging-primary', commit: 'Automatic', ed: editor([['SELECT * FROM public.orders;', { in: 1, by: 'h' }]]), res: rtabs('Results', `<span class="mid">One table with its key, so cells can be edited</span>${btn('Add row', { c: 'bare' })}${btn('Delete row', { c: 'bare' })}${btn('Filter', { c: 'bare' })}`, withChart) + `<div class="scroll">${edGrid(o)}</div>` + under });
const edStatus = (...x) => stat('Connected', 'PostgreSQL 16.4', '500 rows, more available', ...x) + budget;
const rowEdit = { id: 'row-edit', name: 'Edit rows', states: {
  'Pending edits': win({ side: sidebar('staging-primary'), status: edStatus('4 changes not sent'), main: edPane({ editing: 1 }, `<div class="bar"><span class="grow"><b>4 changes not sent:</b> 2 rows edited, 1 new, 1 deleted</span><span class="dim">Empty text and NULL are two different things</span>${btn('Set to NULL')}<span class="sep"></span>${btn('Discard all')}${btn('Review SQL', { c: 'main' })}</div>`) }),
  'Review the SQL': win({ side: sidebar('staging-primary'), status: edStatus('4 changes not sent'), main: edPane({}, `<div class="l-review"><div class="r"><h2 class="grow">4 changes as SQL</h2>${env('staging')}${btn('Open in a tab')}</div><pre class="codeb">${sql(edSql)}</pre><p class="mid">Runs as one transaction, then commits automatically, as set for this tab. UPDATE compares the old values, DELETE the whole row, so nobody’s newer change is lost.</p><div class="r">${btn('Run and commit 4 changes', { c: 'main big' })}${btn('Keep editing', { c: 'big' })}</div></div>`) }),
  'Row changed meanwhile': win({ side: sidebar('staging-primary'), status: edStatus('4 changes not sent'), main: edPane({ conflict: 1 }, `<div class="l-review">${note('Nothing was written', 'Order 8841 was changed by someone else after you loaded it. All 4 changes are still here.', 'e')}
    <table class="grid l-cmp"><thead><tr><th>Order 8841</th><th>When you loaded it<small>10:48:03</small></th><th>Now<small>11:02:17</small></th><th>Your change</th></tr></thead><tbody>${[['status', 'capturing', '<b>refunded</b>', 'paid'], ['note', nul, nul, 'Đã hoàn tiền lần hai'], ['updated_at', '10:12:10+07', '<b>11:01:40+07</b>', '<span class="dim">not changed by you</span>']].map(r => `<tr>${r.map((c, i) => `<td${i ? '' : ' class="l-name"'}>${c}</td>`).join('')}</tr>`).join('')}</tbody></table>
    <div class="r">${btn('Drop my change to 8841', { c: 'big' })}${btn('Replace “refunded” with “paid”', { c: 'big' })}<span class="grow"></span><span class="mid">The other 3 changes wait for your choice.</span></div></div>`) }),
} };

/* ---- 9. plan as a tree ---- */
// [depth, step, detail, own ms, total ms, rows, loops, estimated rows, pages, cost]. Rows and times are per process, as PostgreSQL reports them.
const planRows = [
  [0, 'Sort', 'count(*) DESC', .1, 1263.2, 7, 1, 5, 164872, '225,841.07'], [1, 'Finalize HashAggregate', 'provider, error_code', .2, 1263.1, 7, 1, 5, 164872, '225,841.01'], [2, 'Gather', '2 of 2 workers started', 20.4, 1262.9, 18, 1, 10, 164872, '225,840.94'],
  [3, 'Partial HashAggregate', 'provider, error_code', .8, 1242.5, 6, 3, 5, 164872, '224,839.94'], [4, 'Parallel Hash Join', 'pa.payment_id = p.id', 24.4, 1241.7, 312, 3, 5, 164872, '224,839.88'],
  [5, 'Parallel Seq Scan on payment_attempts', '', 1118.4, 1118.4, 1204, 3, 1180, 161060, '219,910.50'], [5, 'Parallel Hash', '', 2.7, 98.9, 1371, 3, 16, 3812, '4,926.20'], [6, 'Parallel Index Scan on payments', 'payments_created_at_idx', 96.2, 96.2, 1371, 3, 16, 3812, '4,926.20'],
];
const ms1 = n => n.toLocaleString('en-US', { minimumFractionDigits: 1, maximumFractionDigits: 1 });
const off10 = (a, e) => a / e >= 10 ? `<span class="l-flag">${Math.round(a / e)} times too low</span>` : '';
const planTree = real => `<div class="l-plan ${real ? '' : 'l-est'}" role="tree"><div class="l-prow l-phead"><span>Step</span>${real ? '<span>Own time, ms</span><span class="num">Total, ms</span><span class="num">Rows</span><span>Estimated rows</span><span class="num">Buffers</span>' : '<span class="num">Estimated rows</span><span class="num">Cost</span>'}</div>
  ${planRows.map(([d, n, x, own, tot, r, l, e, pg, cost], i) => `<div class="l-prow ${real && i === 5 ? 'on' : ''}" role="treeitem" aria-level="${d + 1}"><span class="l-step" style="padding-left:${d * 12}px">${i === 5 || i === 7 ? '<span class="l-tick"></span>' : ic('down')}<b class="cut">${n}</b>${real && i === 5 ? '<span class="l-flag dark">slowest</span>' : ''}<span class="dim cut mono">${real ? x : x.replace('2 of 2 workers started', '2 workers planned')}</span></span>${real
    ? `<span class="l-own"><span class="l-track"><i style="width:${Math.max(own / 1118.4 * 100, .6)}%"></i></span><span class="num">${ms1(own)}</span></span><span class="num">${ms1(tot)}</span><span class="num">${num(r)}${l > 1 ? ` <span class="dim">× ${l}</span>` : ''}</span><span class="r"><span class="num l-e">${num(e)}</span>${off10(r, e)}</span><span class="num">${num(pg)}</span>`
    : `<span class="num">${num(e)}</span><span class="num">${cost}</span>`}</div>`).join('')}</div>`;
const planText = `->  Parallel Seq Scan on payment_attempts pa  (cost=0.00..219910.50 rows=1180 width=20) (actual time=0.031..1118.402 rows=1204 loops=3)
      Filter: (status = 'timed_out'::attempt_status)
      Rows Removed by Filter: 3765463
      Buffers: shared hit=9820 read=151240`;
const planEd = editor([['SELECT p.provider, pa.error_code, count(*)', { in: 1, by: 'a' }], ['FROM payment_attempts pa JOIN payments p ON p.id = pa.payment_id', { in: 1, by: 'a' }], ["WHERE pa.status = 'timed_out' AND p.created_at >= :since", { in: 1, by: 'h' }], ['GROUP BY 1, 2 ORDER BY 3 DESC;', { in: 1, by: 'a' }]]);
const planPar = paramRow('pl-s', 'since', '2027-01-01 10:00:00+07', 'timestamptz');
const planTabs = tabs(tab('h', 'orders by status'), tab('h', 'timeouts by provider', { on: 1 }), tab('a', 'attempts for 8841'));
const planHead = (text, end) => rtabs('Plan', `<span class="seg l-seg20"><span class="on">Tree</span><span>Text</span></span>${btn('Copy as text', { c: 'bare' })}${end}`, withChart) + `<div class="l-psum">${text}</div>`;
const planScreen = { id: 'plan-tree', name: 'Plan tree', states: {
  'With real times': win({ side: sidebar('payment_attempts'), status: stat('Connected', 'PostgreSQL 16.4', 'Plan with real times', '1,264 ms', 'Revision 4') + budget, main: sqlPane({ tabRow: planTabs, ed: planEd, par: planPar,
    res: planHead('<b>1,263.2 ms</b> to run, 0.6 ms to plan. <b>89%</b> of it in one step, which reads 11.3M rows to keep 3,612.', btn('Explain without running')) + `<div class="scroll">${planTree(1)}</div><div class="l-pdetail"><div class="r"><b class="grow">Parallel Seq Scan on payment_attempts, as PostgreSQL wrote it</b><span class="dim">× 3 is two workers and the main process. Times and rows are the average of each.</span></div><pre class="codeb l-wrap">${esc(planText)}</pre></div>` }) }),
  'Estimates only': win({ side: sidebar('payment_attempts'), status: stat('Connected', 'PostgreSQL 16.4', 'Plan from estimates', '3 ms', 'Revision 4') + budget, main: sqlPane({ tabRow: planTabs, ed: planEd, par: planPar,
    res: planHead('<b>Nothing was run.</b> These are the planner’s guesses, so there is no slowest step to mark.', btn('Run with real times')) + `<div class="scroll">${planTree(0)}</div>` }) }),
} };

/* ---- 10. chart and edit states, SSH, updates ---- */
const sshForm = ({ alias, keyBy }) => `<div class="rowf"><span>Connect</span><span class="seg l-self"><span>Directly</span><span class="on">Through SSH</span></span></div>${alias
  ? `<div class="rowf"><span>SSH server</span><button class="btn mono l-self">bastion ${ic('down')}</button></div><p class="mid l-ind">From ~/.ssh/config: ${mono('linh@bastion.example.com:22')}, key from the SSH agent. Changes there apply here.</p>`
  : `<div class="rowf"><span>SSH server</span><span class="r">${input('s-h', 'bastion.example.com', 'mono', 'SSH host')}<input id="s-p" aria-label="SSH port" class="field mono" value="22" style="width:52px;flex:none"></span></div>${field('SSH user', 'linh', 's-u')}<div class="rowf"><span>Key</span><span class="seg l-self"><span>SSH agent</span><span class="on">Key file</span></span></div>${field('File', '~/.ssh/id_ed25519', 's-k')}<div class="rowf"><span>Passphrase</span><span class="r"><input id="s-w" aria-label="Passphrase" type="password" class="field" value="xxxxxxxxxx"><span class="dim nowrap" style="flex:none">Kept in the keychain</span></span></div>`}`;
const fp = (l, v) => `<div class="l-fp"><span class="dim">${l}</span><code>${v}</code></div>`;
const steps = (...x) => `<ul class="checks">${x.map(([i, s]) => `<li><span class="${i === 'x' ? 'bad' : i ? '' : 'dim'}">${i ? ic(i) : '<span class="l-tick"></span>'}</span><span class="${i ? '' : 'dim'}">${s}</span></li>`).join('')}</ul>`;
const upd = (body, foot) => `<div class="l-push"></div><div class="pop l-pop l-upd"><div>${body}</div><div class="r">${foot}</div></div><footer class="status l-foot">${stat('Connected', 'PostgreSQL 16.4')}<span class="grow"></span><span><b>Update ready</b></span></footer>`;
const lateStates = { id: 'connect-extras', name: 'SSH, edits, updates', sheet: 1, states: { Default: `<div><h1>SSH, grid edits, chart and updates</h1><p class="mid">Part of the source form, the results panel and the status bar.</p></div>
  ${group('SSH tunnel', [
    t('SRC-7', 'Entered by hand', inner(sshForm({}))),
    t('SRC-7', 'Alias from the SSH config', inner(sshForm({ alias: 1 }), row(btn('Save source', { c: 'main' }), btn('Test connection')), steps(['ok', 'SSH: connected to bastion in 61 ms'], ['ok', 'PostgreSQL: connected in 44 ms, version 16.4']))),
    t('SRC-7', 'First time, unknown host key', dlg('Is this the right server?', `<p class="mid">Tandem has not seen ${mono('bastion.example.com')} before. Compare this with what its administrator gave you. You are asked once.</p>${fp('ED25519 key', 'SHA256:q3Vb0uZ1kfW8mYt5cRr2LxN7hJdE4oPaSg6iTnUvX9w')}`, btn('Trust this key and connect') + btn('Do not connect', { c: 'focus', k: 'Esc' }))),
    t('SRC-7', 'Host key has changed', dlg('The host key of bastion.example.com has changed', `${note('Not connected', 'The server was rebuilt, or someone is between you and it. Ask its administrator.', 'e')}${fp('Trusted since 2026-11-03', 'SHA256:q3Vb0uZ1kfW8mYt5cRr2LxN7hJdE4oPaSg6iTnUvX9w')}${fp('Sent just now', 'SHA256:Hn2yT8sKd0VgQe5uBm7XjCa1LzWf9RoI3pMx6EkYt4c')}<p class="mid">If the new key is right, forget the old one in this source’s settings.</p>`, btn('Copy both keys', { c: 'main' }) + btn('Close'))),
    t('SRC-7', 'SSH failed', inner(steps(['x', '<b>SSH: bastion.example.com refused your key</b><br><span class="mid">Permission denied (publickey). Choose another key file or add this key to the SSH agent.</span>'], ['', 'PostgreSQL: not tried']), row(btn('Choose another key', { c: 'main' }), btn('Test connection')))),
    t('SRC-7', 'SSH works, PostgreSQL failed', inner(steps(['ok', 'SSH: connected to bastion in 61 ms'], ['x', '<b>PostgreSQL: nothing answers at db-1.internal:5432</b><br><span class="mid">Seen from bastion, the connection was refused. Check host and port of the database, not of SSH.</span>']), row(btn('Edit host and port', { c: 'main' }), btn('Test connection')))),
  ])}
  ${group('Edit rows and chart', [
    t('GRID-12', 'Rows that cannot be edited', rtabs('Results', `<span class="mid">Read only</span>`, ['Results', 'Chart']) + mid('These rows come from 3 tables', 'Cells can be edited when a result is one table and includes its primary key.', btn('Open order 8841 in orders', { c: 'main' }))),
    t('GRID-12', 'Empty text and NULL', `<div class="l-peek l-edgrid">${grid([['id', 'int8, key', { num: 1 }], ['note', 'text']], [['8843', { html: `<span class="l-cell"><input aria-label="note of order 8843" value="" placeholder="empty text"></span>` }], ['8841', { html: `<span class="old">lần hai</span> → ${nul}` }], ['8837', 'kiểm tra lại']], { cell: (y, x) => x === 1 && y < 2 ? 'l-edit' : '' })}</div>` + inner('<p class="mid">Clearing a cell leaves empty text. NULL needs its own button, and typing the word NULL stays a word.</p>', row(btn('Set to NULL')))),
    t('GRID-12', 'Review on production', inner(`<div class="r"><b class="grow">1 change as SQL</b>${env('production')}</div>`, `<pre class="codeb l-wrap">${sql(edSql.split('\n\n')[0])}</pre>`, '<p class="mid">Runs in a transaction that stays open until you commit or roll back.</p>', row(btn('Run without committing', { c: 'main' }), btn('Keep editing')))),
    t('GRID-11', 'Nothing to draw', rtabs('Chart', '', ['Results', 'Chart']) + mid('No column with numbers', 'A chart needs one numeric column for its height. This result has text and times only. Count or add up something in the query.')),
    t('GRID-11', 'Four series, the most there can be', `<div class="l-cbar l-wrapbar">${['captured', 'timed_out', 'declined', 'voided'].map((n, i) => chip(i + 1, n)).join('')}<span class="dim">Four at most</span></div><div class="l-mini">${[[86, 31, 18, 9], [74, 62, 22, 7], [91, 12, 16, 8], [88, 6, 19, 5]].map(g => `<div class="l-band">${g.map((v, i) => `<i class="l-s${i + 1}" style="height:${v}%"></i>`).join('')}</div>`).join('')}</div><div class="l-xs l-minix">${['10:00', '10:10', '10:20', '10:30'].map(x => `<span>${x}</span>`).join('')}</div>`),
  ])}
  ${group('Updates', [
    t('APP-9', 'Ready', upd('<p><b>Tandem 1.4.1 is ready</b></p><p class="mid">It is checked, and installs when you quit. You have 1.4.0.</p>', btn('Quit and install', { c: 'main' }) + btn('What changed'))),
    t('APP-9', 'Ready, but a transaction is open', upd('<p><b>Tandem 1.4.1 waits for your transaction</b></p><p class="mid">1 row in orders on staging-primary is not committed. Commit or roll back first, then quit.</p>', btn('Go to the tab', { c: 'main' }))),
    t('APP-9', 'Package not accepted', upd('<p><b>Tandem 1.4.1 was not installed</b></p><p class="mid">Its signature is wrong, so the download was deleted. You still have 1.4.0, and nothing was changed.</p>', btn('Download again', { c: 'main' }) + btn('Copy details')).replace('Update ready', 'Update failed')),
    t('APP-9', 'Failed while installing', upd('<p><b>Tandem 1.4.1 could not start</b></p><p class="mid">The old version, 1.4.0, was started instead. Your tabs and history are as you left them.</p>', btn('Try again when I quit', { c: 'main' }) + btn('Copy details')).replace('Update ready', 'Update failed')),
    t('APP-9', 'In Settings', inner('<p><span class="toggle on"><i></i>Look for updates once a day</span></p>', '<p class="mid">Sends only the version you have, 1.4.0. Last looked today at 09:12.</p>', row(btn('Look now')))),
  ])}` } };

export const screens = [logSourceScreen, logTab, logStates, pivotRules, pivotStates, incident, chartScreen, rowEdit, planScreen, lateStates];
