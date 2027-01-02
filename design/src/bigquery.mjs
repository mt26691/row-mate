// BigQuery: a source that is paid by the bytes it reads. Export screens in the shape screens.mjs uses.
// The number beside Run is quiet until a run would do something else than run.
import { esc, ic, env, btn, off, tick, close, safe, veil, sql, editor, grid, rtabs, source, rowTools, bar } from './lib.mjs';
import { field, mid } from './screens.mjs';
import { grp, strip, t1, menu, k, seg, ask, st, li, side, head, win, pane, prog, T, group, sheet, acts } from './data.mjs';

/* ---- pieces ---- */
const mono = s => `<span class="mono">${s}</span>`, ring = '<i class="t-ring"></i>', bad = `<span class="bad r">${ic('bad')}</span>`, warn = `<span class="warn r">${ic('warn')}</span>`;
// GoogleSQL: names stand in backticks, text also in double quotes.
const gsql = s => s.split(/(`[^`]*`|"[^"]*")/).map(p => p[0] === '`' ? esc(p) : p[0] === '"' ? `<span class="s">${esc(p)}</span>` : sql(p)).join('');
const ed = (ls, o = {}) => editor(ls.map(l => typeof l === 'string' ? [l, { in: 1 }] : l), { hl: gsql, ...o });
// What stands beside Run. Both always have the same width, so that Cancel never moves.
const num = (t, { c = '', tip = '' } = {}) => `<span class="bq-num ${c}" role="status"${tip ? ` title="${tip}"` : ''}>${t}</span>`;
const reads = (size, word = 'Reads', money = '') => `<span>${word} <b>${size}</b>${money ? `<span class="dim">, ${money[0] === '$' ? 'about ' : ''}${money}</span>` : ''}</span>`;
const runBtn = (asks, x = String) => x(btn(asks ? 'Run…' : 'Run', { c: 'main bq-run', k: '⌘↩' }));
const tools = ({ n = '', asks, busy, name = 'shop-events' } = {}) => `<div class="tools">${source(name, 'production')}<span class="sep"></span>${runBtn(asks, busy ? off : String)}${num(n.html ?? n, n)}${(busy ? String : off)(btn('Cancel', { c: 'bare', k: '⌘.' }))}<span class="grow"></span></div>`;
const res = (on, right = '', names = ['Results', 'Raw']) => rtabs(on, right, names);
const billed = (b = '1.2 GiB') => `<span class="mid" title="Today on shop-events: 3.4 GiB in 41 runs, counted by Tandem on this machine">Billed ${b}</span><span class="sep bq-gap"></span>`;

/* ---- the source shop-events ---- */
const T1 = ['ev', 'FROM `shop-events-prod.web_events.events_*`'];
const evSql = [['-- Khách của đơn 8841 đã bấm thanh toán mấy lần?', {}], 'SELECT event_at, event_name, page, device, params', T1[1], "WHERE _TABLE_SUFFIX >= '20261226'", '  AND order_id = 8841', 'ORDER BY event_at;‸'];
const yearSql = [['-- Có bao nhiêu khách bấm thanh toán hai lần?', {}], 'SELECT *', T1[1], "WHERE event_name = 'press_pay'", 'LIMIT 500;‸'];
const evCols = [['event_at', 'TIMESTAMP'], ['event_name', 'STRING'], ['page', 'STRING'], ['device', 'STRUCT'], ['params', 'ARRAY']];
const phone = '{"type": "phone", "os": "Android 16"}';
const none = '<span title="Empty or NULL: BigQuery stores both in the same way">[]</span>';
const evRows = [['10:11:31.048213', 'view_cart', '/cart', '[]'], ['10:11:44.771904', 'view_checkout', '/checkout', '[]'], ['10:11:52.306158', 'choose_payment', '/checkout', '[{"key": "method", "value": "card"}]'], ['10:11:57.912447', 'press_pay', '/checkout/8841', '[{"key": "method", "value": "card"}, {"key": "amount_vnd", "value": "458010"}]'],
  ['10:11:58.004682', 'show_waiting', '/checkout/8841', '[]'], ['10:12:11.530071', 'view_done', '/checkout/8841/done', '[{"key": "status", "value": "paid"}]'], ['10:12:40.265390', 'view_order', '/orders/8841', '[]']].map(([t, n, p, a]) => [`2027-01-01 ${t}+07`, n, p, { html: esc(phone) }, { html: a === '[]' ? none : esc(a) }]);
const preCols = [['event_at', 'TIMESTAMP'], ['event_name', 'STRING'], ['session_id', 'STRING'], ['order_id', 'INT64', { num: 1 }], ['page', 'STRING'], ['device', 'STRUCT']];
const preRows = [['00:00:03.118406', 'view_product', 's-20d1a7', null, '/p/binh-giu-nhiet'], ['00:00:03.640027', 'view_home', 's-7be410', null, '/'], ['00:00:04.052913', 'search', 's-7be410', null, '/search'], ['00:00:07.377150', 'press_pay', 's-91c02e', '8297', '/checkout/8297'], ['00:00:07.805264', 'view_product', 's-20d1a7', null, '/p/ao-mua'], ['00:00:09.191738', 'view_cart', 's-5f3308', null, '/cart'],
  ['00:00:11.460095', 'view_done', 's-91c02e', '8297', '/checkout/8297/done'], ['00:00:12.023581', 'view_home', 's-c4d9e1', null, '/'], ['00:00:12.714362', 'view_checkout', 's-5f3308', null, '/checkout'], ['00:00:15.283940', 'search', 's-c4d9e1', null, '/search'], ['00:00:16.556017', 'view_product', 's-c4d9e1', null, '/p/den-ban'], ['00:00:18.097625', 'choose_payment', 's-5f3308', null, '/checkout'], ['00:00:21.831449', 'press_pay', 's-5f3308', '8298', '/checkout/8298']]
  .map(([t, n, s, o, p], i) => [`2027-01-01 ${t}+07`, n, s, o, p, { html: esc(i % 3 ? '{"type": "desktop", "os": "Windows"}' : phone) }]);

const nest = (n, t, c = '') => `<li class="d4 ${c}"><span class="cut mono sm">${n}</span><span class="end t-soft">${t}</span></li>`;
const bcol = (n, t, ch = '') => `<li class="d3">${ch ? ic(ch) : ''}<span class="cut mono sm">${n}</span><span class="end t-soft">${t}</span></li>`;
const closed = [['', 'right', 'db', 'prod-replica', 1], ['', 'right', 'db', 'prod-primary', 1], ['', 'right', 'db', 'staging-primary', 0], ['', 'right', 'db', 'checkout_dev', 0]];
const evTree = [...closed, grp('shop-events-prod', 1, { open: 1 }), ['', 'down', 'db', 'shop-events', 1], ['d1', 'right', 'schema', 'billing_export', 0, ''], `<li class="d1 dim">${ic('right')}${ic('schema')}<span class="cut">marketing</span><span class="end">no access</span></li>`,
  ['d1', 'down', 'schema', 'web_events', 0, '7'], ['d2', 'right', 'table', 'carts', 0, ''], ['d2', 'down', 'table', 'events_', 0, '1,097 days'], ['d4', '', '', 'events_20270101', 0, ''], ['d4', '', '', 'events_20261231', 0, ''], ['d4', '', '', 'events_20261230', 0, ''],
  ['d2', 'right', 'table', 'orders_mirror', 0, ''], ['d2', 'right', 'table', 'sessions_', 0, '1,097 days'], ['d2', 'right', 'view', 'press_pay_daily', 0, 'view']];
const evSide = on => side(on, evTree), bst = (...a) => st('BigQuery, paid by shop-events-prod', ...a);
const evTabs = (...more) => strip(t1('clicks of 8841', { on: 1 }), t1('orders by status'), ...more);

/* ---- windows ---- */
const done = pane(evTabs(), `${tools({ n: reads('1.2 GiB', 'Reads', '$0.01') })}${ed(evSql)}<div class="res">${res('Results', billed() + rowTools)}<div class="scroll">${grid(evCols, evRows, { cell: (y, c) => y === 3 && c === 0 ? 'sel a1' : '' })}</div></div>`);
const nestedView = `<aside class="d-view" aria-label="Value"><header>${seg('Value', 'Value', 'Row')}<span class="grow"></span>${btn('Copy', { c: 'bare', k: '⌘C' })}${close('Close the viewer')}</header><div class="d-sub"><b>params</b><span class="dim grow">ARRAY of STRUCT, row 4</span><span class="dim">2 elements</span></div><pre>[
  {
    "key": <span class="s">"method"</span>,
    "value": <span class="s">"card"</span>
  },
  {
    "key": <span class="s">"amount_vnd"</span>,
    "value": <span class="s">"458010"</span>
  }
]</pre></aside>`;
const nested = pane(evTabs(), `${tools({ n: reads('1.2 GiB', 'Reads', '$0.01') })}${ed(evSql)}<div class="res">${res('Results', `${billed()}${btn('Filter', { c: 'bare' })}${btn('Columns', { c: 'bare' })}${btn('Export', { c: 'bare' })}`)}<div class="d-split"><div class="scroll">${grid(evCols.slice(2), evRows.map(r => r.slice(2)), { cell: (y, c) => y === 3 && c === 2 ? 'sel a1' : '' })}</div>${nestedView}</div></div>`);
// Stored rows, not a result: another tab, a frame of their own, no row numbers, and a sentence that stays.
const previewBox = (title, body, right = '') => `<div class="bq-pre"><header><b>${title}</b><span>Not the result of the statement above.</span><span class="grow"></span>${right}</header>${body}</div>`;
const preview = pane(strip(t1('events_20270101', { on: 1 }), t1('clicks of 8841')), `${tools({ n: reads('317 MiB', 'Reads', 'under $0.01') })}${ed(['SELECT *', 'FROM `shop-events-prod.web_events.events_20270101`;‸'])}
  <div class="res">${res('Preview', `<span class="dim bq-gap">500 stored rows, more available</span>${btn('Load more')}`, ['Preview'])}${previewBox('Preview of events_20270101, free.', `<div class="scroll">${grid(preCols, preRows).replaceAll(/<t[hd] class="i">[^<]*<\/t[hd]>/g, '')}</div>`)}</div>`);
const facts = rows => `<dl class="facts">${rows.map(([a, b]) => `<dt>${a}</dt><dd>${b}</dd>`).join('')}</dl>`;
const costly = ask('Read 340 GiB in BigQuery?', 'production', `${facts([['Source', 'shop-events, paid by shop-events-prod'], ['Price', 'about <b>$2.08</b>, at the $6.25 per TiB that you set'], ['Tables', `${mono('web_events.events_*')}, 1,097 days`], ['Today so far', '3.4 GiB in 41 runs, counted by Tandem on this machine']])}
  <div class="note g-quiet"><span><b class="gc-plain">LIMIT 500 does not make it cheaper.</b> Naming the columns you need does, and fewer days: <code>_TABLE_SUFFIX >= '20261226'</code></span></div>`, `${btn('Read 340 GiB', { c: 'big' })}${safe('Do not run')}<span class="grow"></span>${btn('Change the limits…', { c: 'bare' })}`);
const question = pane(strip(t1('clicks of 8841'), t1('double clicks', { on: 1 }), t1('orders by status')), `${tools({ n: { html: reads('340 GiB', 'Reads', '$2.08'), c: 'bq-asks' }, asks: 1 })}${ed(yearSql)}<div class="res">${res('Results')}${mid('Nothing has run here yet', 'Run asks first, because this reads more than 20 GiB.')}</div>`, { over: veil(costly) });
const later = pane(evTabs(), `${tools()}${ed(evSql)}<div class="res">${mid('BigQuery has these rows until about 18:40 tomorrow', 'Tandem was closed meanwhile. The query ran once and is paid for. Loading its rows costs nothing.', btn('Load rows, free', { c: 'main' }) + btn('Run again'))}</div>`);
const bq = { id: 'bigquery', name: 'BigQuery', states: {
  'Rows, and what they cost': win({ side: evSide('events_'), main: done, status: bst('7 rows, all loaded', '4.1 s') }),
  'Preview of a table': win({ side: evSide('events_20270101'), main: preview, status: bst('Nothing has run here', 'Table with 412,000 rows, 317 MiB') }),
  'Question before an expensive run': win({ side: evSide('events_'), main: question, status: bst('Not run') }),
  'A nested value': win({ side: evSide('events_'), main: nested, status: bst('7 rows, all loaded', '4.1 s', 'Selected 1') }),
  'After a restart': win({ side: side('', [...closed, grp('shop-events-prod', 1, { open: 1 }), ['', 'right', 'db', 'shop-events', 1]]), main: later, status: bst('7 rows, not loaded') }),
} };

/* ---- the source form ---- */
const f2 = (v, unit, label, c = '') => `<span class="r"><input class="field mono ${c}" aria-label="${label}" ${c.includes('wrong') ? 'aria-invalid="true"' : ''} value="${v}" style="width:64px;flex:none"><span class="mid">${unit}</span></span>`;
const limit = (title, text, h) => `<li><b>${title}</b><p>${text}</p>${h}</li>`;
const limits = ({ ask: a = f2('20', 'GiB', 'Ask above') } = {}) => `<ul class="d-set bq-set">${limit('Ask above', 'A run that reads more asks first. It is also the most that BigQuery may read without a question.', a)}${limit('Refuse above', 'Nothing is sent. Only this form can change it.', f2('1', 'TiB', 'Refuse above'))}${limit('Price per TiB', 'Empty shows no money. Regions differ, and with reserved capacity a query costs nothing extra.', `<span class="r"><span class="mid">$</span><input class="field mono" aria-label="Price per TiB" value="6.25" style="width:64px;flex:none"></span>`)}
  ${limit('Check what a statement reads', '1 s after your last key. This sends unfinished text to Google, and costs nothing.', seg('While I write', 'While I write', 'When I press Run'))}</ul>`;
const okRows = [['ok', '<b>14 datasets</b> can be listed in shop-events-prod.'], ['ok', '<b>linh@example.com may run queries</b>, paid by shop-events-prod. Checked with SELECT 1, free.']];
const checks = rows => `<ul class="checks">${rows.map(([i, t]) => `<li><span class="${i === 'bad' ? 'bad' : i === 'warn' ? 'warn' : ''}">${ic(i)}</span><span>${t}</span></li>`).join('')}</ul>`;
const form = `<div class="form"><section><h2>New source</h2><div class="rowf"><span>Kind</span><span>${seg('BigQuery', 'PostgreSQL', 'BigQuery', 'Google Cloud logs')}</span></div>
  <div class="rowf"><span>Account</span><span class="r"><button class="btn">linh@example.com ${ic('down')}</button><span class="dim cut">the active one in gcloud</span></span></div>
  <div class="rowf"><span>Project</span><span class="r"><button class="btn"><b>shop-events-prod</b> ${ic('down')}</button><span class="dim cut">pays for every query</span></span></div>
  ${field('Label', 'shop-events', 'bq-l', '')}
  <div class="rowf"><label for="bq-g">Group</label><span class="d-combo"><input id="bq-g" class="field" role="combobox" aria-expanded="false" value="shop-events-prod">${ic('down')}</span></div>
  <div class="rowf d-top"><span>Environment</span><span>${seg('Production', 'Local', 'Development', 'Staging', 'Production')}<span class="d-msg">Chosen because of “prod” in the project.</span></span></div>
  <div class="l-sub"><h2>Only if you need them</h2></div>
  <label class="rowf" for="bq-d"><span>Dataset</span><input id="bq-d" class="field mono" placeholder="for names without a dataset"></label>
  <div class="rowf"><label for="bq-m">More projects</label><input id="bq-m" class="field mono" placeholder="whose data is shown, for example shop-prod"></div>
  <div class="r" style="margin-top:4px">${btn('Save source', { c: 'main big' })}${btn('Test, free', { c: 'big' })}</div>${checks(okRows)}<p class="mid">No password and no region. Tandem signs in through gcloud, and BigQuery finds the region from the data.</p></section>
  <section><h2>What a run may read</h2><p class="mid">BigQuery bills the bytes that a statement reads, not the rows it returns.</p>${limits()}<p class="mid">This version only reads. Agents do not see this source.</p></section></div>`;
const formScreen = { id: 'bigquery-form', name: 'BigQuery source', states: {
  'Tested': win({ side: side('', closed), status: st('Not saved yet', 'bq 2.1.42 from /opt/homebrew/bin'), main: pane(strip(t1('orders by status'), t1('New source', { on: 1, icon: 'db' })), form, { prod: 0 }) }),
} };

/* ---- everything else ---- */
const line = (n, asks, when, does) => `<li><span class="r">${runBtn(asks)}${num(n.html ?? n, n)}</span><span>${when}</span><span class="mid">${does}</span></li>`;
const numbers = `<ul class="bq-lines"><li class="bq-h"><span>Beside Run</span><span>When</span><span>What Run does</span></li>${[
  [`${ring}Checking`, 0, '1 s after your last key. Before that the place is empty, because the old number no longer fits the text.', 'Waits for the check'],
  [reads('1.2 GiB'), 0, 'Up to 20 GiB, and no price in the source', 'Runs. BigQuery itself stops it at 20 GiB'],
  [reads('1.2 GiB', 'Reads', '$0.01'), 0, 'With a price per TiB in the source', 'The same'],
  [reads('18 GiB', 'Reads at most'), 0, 'Clustered table. The tooltip says: it can be much less', 'The same'],
  [reads('3.1 GiB', 'Reads at least'), 0, 'BigQuery knows only a part', 'The same'],
  ['From the cache, free', 0, 'The same text ran within a day, and its tables have not changed', 'Runs'],
  [{ html: reads('0 B'), tip: 'With row policies BigQuery always says 0 B. The limit of 20 GiB still holds.' }, 0, 'The tooltip says: with row policies BigQuery always says 0 B. The limit of 20 GiB still holds.', 'Runs'],
  [{ html: reads('340 GiB', 'Reads', '$2.08'), c: 'bq-asks' }, 1, 'More than 20 GiB. The number is bold, and Run gets its dots', 'Asks: Read 340 GiB'],
  [{ html: 'BigQuery cannot say', c: 'bq-asks' }, 1, 'A table outside BigQuery, for example', 'Asks, with the limit of 20 GiB'],
  [{ html: `${warn}${reads('2.4 TiB')}`, c: 'bq-asks' }, 1, 'More than 1 TiB. The only amber here', 'Sends nothing, and leads to the limits'],
  [{ html: `${bad}Error in line 2`, tip: 'F2 goes to it' }, 0, 'Found by the check. The word is underlined, F2 goes to it', 'Goes to the error. Nothing is charged'],
  ['Checked when you run', 0, 'The source says “When I press Run”', 'Checks, then as above'],
  ['Not checked, no network', 0, 'Google could not be reached', 'Checks first']].map(a => line(...a)).join('')}</ul>`;
const say = (title, text, server, b) => `<div class="l-in bq-no"><p><b>${title}</b></p><p class="mid">${text}</p>${server ? `<p class="mono sm dim">${server}</p>` : ''}${b ? acts(b) : ''}</div>`;
const no = (name, ...a) => T('BQ-10', name, say(...a));
const strips = rows => `<div class="d-strips">${rows.map(([a, b]) => `<div><p>${a}</p>${b}</div>`).join('')}</div>`;
const rail = (title, sub, h, ...t) => `<div><h2 style="margin-bottom:2px">${title}</h2><p class="mid" style="margin-bottom:10px">${sub}</p><div class="t-rail" style="--h:${h}px">${t.join('')}</div></div>`;
const S = (id, name, rows, extra = '') => T(id, name, `<aside class="side">${head('Sources')}<ul class="tree">${rows.map(r => typeof r === 'string' ? r : li(r, '')).join('')}</ul>${extra}</aside>`);
const srcRow = ['', 'down', 'db', 'shop-events', 1], ds = ['d1', 'down', 'schema', 'web_events', 0, '7'];
const hint = t => `<li class="t-hint" style="padding-left:62px">${t}</li>`;
const day = n => ['d4', '', '', `events_${n}`, 0, ''];
const radio = (on, n, d, c = '') => `<li class="f-mode ${c}" role="menuitemradio" aria-checked="${!!on}"${c ? ' aria-disabled="true"' : ''}><span class="${on ? 'on' : ''} r"><span class="radio"></span></span><b>${n}</b><span class="mid">${d}</span></li>`;
const modeMenu = `<div class="pop f-menu" role="menu" style="left:92px;top:34px"><ul><li role="menuitem">New tab here<span class="end">${k('⌘T')}</span></li><li role="menuitem">Read the datasets again<span class="end">12 min ago</span></li><li class="d-rule"></li><li class="d-head">What agents can do here</li>${radio(1, 'Off', 'They do not know this source')}${radio(0, 'Draft', 'Not here yet', 'd-no')}</ul><div class="d-foot">Tandem cannot yet tell what to mask in BigQuery.</div><ul><li role="menuitem">Edit…</li><li role="menuitem">Copy…</li><li role="menuitem">Group…<span class="end">${k('⌘G')}</span></li><li class="d-rule"></li><li role="menuitem">Remove…<span class="end">${k('⌫')}</span></li></ul></div>`;
const valCols = [['id', 'STRUCT'], ['tags', 'ARRAY'], ['amount', 'BIGNUMERIC', { num: 1 }], ['note', 'STRING']];
const lost = '<span class="empty ws">1 of 2 fields is missing</span>';

const states = sheet('bigquery-states', 'BigQuery, one by one', 'BigQuery, one by one', 'The number beside Run in every state, what a run can say, the tree, and every refusal. Words and keys are in DESIGN.md under BigQuery.',
  `<div><h2>The number beside Run</h2>${numbers}</div>`,
  group('Instead of a run', 204,
    T('BQ-5', 'Above the second limit', mid('2.4 TiB is more than shop-events allows', 'Its limit is 1 TiB. Nothing was sent, and nothing was charged.', btn('Open the source settings') + btn('Go to the statement'))),
    T('BQ-5', 'BigQuery cannot say how much', ask('Run without knowing how much it reads?', 'production', `<p>${mono('billing_export.rates')} is a table outside BigQuery. Tandem tells BigQuery to stop at 20 GiB, and then nothing is charged.</p>`, btn('Run, 20 GiB at most', { c: 'big' }) + safe('Do not run'))),
    T('BQ-5', 'A model is billed on its own', ask('Run AI.GENERATE?', 'production', '<p>Google bills models separately. The 1.2 GiB beside Run do not contain that, and the limit of 20 GiB may not stop it.</p>', btn('Run with the model', { c: 'big' }) + safe('Do not run'))),
    T('BQ-5', 'The tables grew since the check', mid('Nothing was charged', 'It would read more than the 374 GiB you agreed to, because the tables have grown.', btn('Check again', { c: 'main' }))),
    T('BQ-6', 'Not a SELECT', mid('This version only reads. This is an <code>INSERT</code>.', 'It was not run, and nothing was charged.', btn('Go to the statement'))),
    T('BQ-6, BQ-9', 'Other things that do not run', strips([['Several statements that depend on each other', bar('<b>This is a script of 3 statements.</b> This version runs one SELECT at a time.', btn('Go to the second'))], ['A parameter', bar('<b>Tandem cannot fill in parameters for BigQuery yet.</b> Write the value in place of @order_id.', btn('Go to it'))]]))),
  group('While it runs', 312,
    T('BQ-6', 'From Run to the rows', strips([['Before it is sent', `${prog}${bar('Checking what this reads')}`], ['BigQuery has it', `${prog}${bar('Waiting in BigQuery for 2 s', btn('Cancel', { k: '⌘.' }))}`], ['It works', `${prog}${bar('Running in BigQuery for 6 s', btn('Cancel', { k: '⌘.' }))}`], ['It is done there', `${prog}${bar('Reading the first 500 rows')}`]])),
    T('BQ-6', 'Cancelled', strips([['At once', bar('<b>Cancelled after 6 s.</b> BigQuery may still charge up to 1.2 GiB.', btn('Run again'))], ['When BigQuery has said what it billed', bar('<b>Cancelled after 6 s.</b> BigQuery billed 310 MiB.', btn('Run again'))], ['No answer to Cancel for 30 s', bar('<b>BigQuery does not react to Cancel.</b> The query may go on, and is paid for.', btn('Cancel again') + btn('Copy the job’s id'), 'w')]])),
    T('BQ-6', 'The network is lost', strips([['While it runs', bar('<b>The query goes on in BigQuery.</b> The connection to Google is lost. Tandem asks for its rows when it is back, and does not send it again.', btn('Ask now'), 'w')], ['Back again', bar('<b>7 rows, billed 1.2 GiB.</b> It had gone on while you were offline.', btn('Hide', { c: 'bare' }))]]))),
  group('Rows that are already paid for', 188,
    T('BQ-7', 'The rows are no longer there', mid('BigQuery no longer has this result', 'It keeps one for about a day. Run again reads 1.2 GiB.', btn('Run again', { c: 'main', k: '⌘↩' }))),
    T('BQ-7', 'Tandem closed before it was sent', mid('It did not reach BigQuery', 'Nothing was charged.', btn('Run', { c: 'main', k: '⌘↩' }))),
    T('BQ-7', 'Quitting, said once', ask('One query goes on in BigQuery', '', '<p>“double clicks” is paid for either way. Its rows can be loaded after the next start, for about a day.</p>', btn('Quit', { c: 'main big focus', k: '↩' }) + btn('Stay in Tandem', { c: 'big', k: 'Esc' })))),
  rail('The tree', 'At its real width. Counts, size and columns come when a table is unfolded, each with one free request.', 322,
    S('BQ-2', 'Daily tables are one row', [srcRow, ds, ['d2', 'right', 'table', 'carts', 0, ''], ['d2', 'down', 'table', 'events_', 0, '1,097 days'], hint('1 January 2024 to 1 January 2027, newest first'), day('20270101'), day('20261231'), day('20261230'), `<li class="d4"><span style="width:14px;flex:none"></span><span class="cut"><u>Show 100 more</u></span><span class="end">of 1,097</span></li>`, ['d2', 'right', 'table', 'orders_mirror', 0, ''], ['d2', 'right', 'table', 'sessions_', 0, '1,097 days']]),
    S('BQ-2', 'A table with nested columns', [srcRow, ds, ['d2', 'down', 'table', 'orders_mirror', 0, '8.4M'], hint('12 GiB. Needs a filter on created_at'), bcol('order_id', 'cluster 1, INT64'), bcol('created_at', 'partition, TIMESTAMP'), bcol('items', 'ARRAY', 'down'), nest('sku', 'STRING'), nest('quantity', 'INT64'), bcol('customer', 'STRUCT', 'right'), bcol('total_vnd', 'NUMERIC')]),
    S('BQ-2', 'Views and tables outside', [srcRow, ['d1', 'down', 'schema', 'billing_export', 0, '4'], ['d2', 'right', 'table', 'invoices', 0, ''], ['d2', 'right', 'table', 'rates', 0, 'external'], ['d2', 'right', 'view', 'costs_by_day', 0, 'view'], ['d2', 'right', 'view', 'costs_by_team', 0, 'materialized'], ['d1', 'down', 'schema', 'raw_import', 0, '50,000+'], hint('The first 50,000 tables. Write the name of another one in a statement.').replace('62px', '44px')]),
    S('BQ-2, BQ-10', 'A dataset without permission', [srcRow, ['d1', 'right', 'schema', 'billing_export', 0, ''], `<li class="d1 dim on">${ic('right')}${ic('schema')}<span class="cut">marketing</span><span class="end">no access</span></li>`, ['d1', 'right', 'schema', 'web_events', 0, '']], `<div class="t-foot"><b>marketing cannot be read</b><p>linh@example.com has no role there. Ask for roles/bigquery.dataViewer on this dataset.</p>${btn('Copy role name')}</div>`)),
  group('Previews and values', 200,
    T('BQ-3', 'A view has no stored rows', `<div class="res" style="border-top:0">${res('Preview', '', ['Preview'])}${mid('press_pay_daily is a view, so there is nothing to preview', 'Its rows exist only when it runs. That reads 86 GiB.', btn('Run…', { c: 'main', k: '⌘↩' }))}</div>`),
    T('BQ-3', 'Several days', `<div class="res" style="border-top:0">${res('Preview', '', ['Preview'])}${previewBox('Preview of the newest day, events_20270101, free.', `<div class="scroll">${grid(preCols.slice(1, 4), preRows.slice(0, 4).map(r => r.slice(1, 4))).replaceAll(/<t[hd] class="i">[^<]*<\/t[hd]>/g, '')}</div>`)}</div>`),
    // Only if a newer bq writes its log differently, which is where Tandem reads the values from. See BQ-8 and knowledge/facts/bigquery.md, section 4.
    T('BQ-8', 'bq has changed: to the second', `<div class="res d-rel" style="border-top:0">${grid([['event_at', 'TIMESTAMP, to the second'], evCols[1]], evRows.slice(1, 5).map(r => [r[0].replace(/\.\d+/, ''), r[1]]))}<div class="t-tip" style="left:24px;top:40px">BigQuery’s own program cuts off fractions of a second.\nWrite STRING(event_at) in the query to see them.</div></div>`),
    T('BQ-8', 'bq has changed: one of two fields is lost', `<div class="res" style="border-top:0">${grid(valCols, [[{ html: lost }, { html: none }, '12345678901234567890.123456789', ''], [{ html: esc('{"z": 1, "a": 2}') }, { html: esc('["vip"]') }, '0.1', null]])}<p class="bq-under mid"><b>1 of 2 fields is missing:</b> two fields are called id, and BigQuery’s answer holds only one. Give them two names in the query.</p></div>`, 'w2')),
  group('The source', 184,
    T('BQ-1', 'Queries work, the list does not', `<div class="l-in">${checks([['bad', '<b>The datasets cannot be listed.</b> linh@example.com needs roles/bigquery.metadataViewer in shop-events-prod.'], ['ok', '<b>linh@example.com may run queries</b>, paid by shop-events-prod.']])}<p class="mid">You can save it. Write the names of the tables yourself, the tree stays empty.</p>${acts(btn('Save source', { c: 'main' }), btn('Test again, free'))}</div>`),
    T('BQ-1', 'The list works, queries do not', `<div class="l-in">${checks([['ok', '<b>14 datasets</b> can be listed in shop-events-prod.'], ['bad', '<b>linh@example.com may not run queries</b> paid by shop-events-prod. Ask for roles/bigquery.jobUser, or let another project pay.']])}<p class="mid">You can save it, look at tables and preview their rows.</p>${acts(btn('Save source', { c: 'main' }), btn('Test again, free'))}</div>`),
    T('BQ-5', 'No limit at all', `<ul class="d-set" style="border:0;border-radius:0">${limit('Ask above', 'A run that reads more asks first.', f2('0', 'GiB', 'Ask above', 'd-wrong focus'))}</ul><p class="d-msg" role="alert" style="padding:0 12px"><b>It has to be more than 0.</b>With 0, BigQuery would get no limit at all.</p>`),
    T('GCP-2, BQ-1', 'Among the databases of a project', `<ul class="gc-list"><li class="gc-kind"><b>BigQuery</b><span class="dim">14 datasets</span></li><li class="gc-row"><span>${tick(1)}</span><span class="cut">shop-events-prod <span class="dim gc-more">becomes one source</span></span><span></span><span class="dim">No password</span><span class="r"><button class="btn">${env('production', 'prod')}${ic('down')}</button><span class="dim cut">“prod” in the project</span></span><div class="gc-sub"><span class="mid">shop-events-prod pays. Runs above 20 GiB ask first, above 1 TiB they are refused. Both can be changed afterwards.</span></div></li></ul>`, 'w2')),
  group('Agents', 336, T('BQ-11', 'The mode stays Off', `<div class="d-rel" style="flex:1"><ul class="tree" style="padding-top:8px;width:256px">${li(['', 'right', 'db', 'shop-events', 1], 'shop-events')}</ul>${modeMenu}</div>`)),
  group('When BigQuery says no', 160,
    no('bq is missing', 'bq is missing beside gcloud', 'It comes with the Google Cloud SDK as a part of its own. Add it in your terminal, then try again.', 'gcloud components install bq', btn('Copy command', { c: 'main' }) + btn('Try again')),
    no('Login expired', 'Google Cloud login has expired', 'Run this in your terminal, then try again.', 'gcloud auth login linh@example.com', btn('Copy command', { c: 'main' }) + btn('Try again')),
    no('May not run queries', 'linh@example.com may not run queries in shop-events-prod', 'This project pays. Ask for roles/bigquery.jobUser there.', 'Access Denied: Project shop-events-prod: User does not have bigquery.jobs.create permission', btn('Copy role name') + btn('Try again')),
    no('May not read the table', 'linh@example.com may not read marketing.campaigns', 'The data is in shop-marketing, another project than the one that pays. Ask for roles/bigquery.dataViewer there.', 'Access Denied: Table shop-marketing:marketing.campaigns', btn('Copy role name') + btn('Go to the error')),
    no('Table not found', 'There is no table events_20270102 in web_events', 'The newest day is 1 January 2027.', 'Not found: Table shop-events-prod:web_events.events_20270102', btn('Go to the error')),
    no('Filter missing', 'orders_mirror needs a filter on created_at', 'Its owner demands one, so that nobody reads all of it by mistake. Nothing was charged.', 'Cannot query over table without a filter over column(s) created_at', btn('Go to the statement')),
    no('Data in two regions', 'These tables are in two regions', 'web_events is in asia-southeast1, billing_export in the US. BigQuery cannot read both in one statement.', 'Not found: Dataset was not found in location asia-southeast1', btn('Go to the error')),
    no('Daily quota used up', 'shop-events-prod has used up its quota for today', 'Somebody who manages the project has set how much it may read in a day. It starts again at midnight, Pacific time.', 'Quota exceeded: QueryUsagePerDay', btn('Try again')),
    no('Too many at once', 'Too many queries run in shop-events-prod', 'The limit holds for everybody who uses the project. Nothing was charged.', 'Exceeded rate limits: too many concurrent queries', btn('Run again', { k: '⌘↩' }))),
);

export const screens = [bq, formScreen, states];
