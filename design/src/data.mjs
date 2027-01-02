// Sources, schema, editor, tabs, running, results, library, settings. Export screens in the shape screens.mjs uses: { id, name, sheet?, states: { name: html } }.
// Phase 1 has one person and no agent, so nothing here carries a who mark, an agent mode, a chart or a log budget.
import { esc, ic, env, btn, off, moreBtn, sideTools, close, tick, bar, safe, veil, sql, editor, val, grid, source, tools, paramRow, rowTools, rtabs, tab, tabs, sidebar, shell, stat, zone, budget } from './lib.mjs';
import { orders, orderCols, ordersSql, attempts, attemptCols, facts, field, modes, palette, startBody, emptySide, mini, mid, tile, vnd } from './screens.mjs';

/* ---- pieces ---- */
const ed = (ls, o = {}) => editor(ls.map(l => typeof l === 'string' ? [l, { in: 1 }] : [l[0], { ...l[1], by: 0 }]), o);
// What a tab says while you are in another one. The mark takes the place of its icon, the word stays while there is room.
const MARK = { run: ['<i class="t-ring"></i>', 'running'], done: ['<i class="t-dot"></i>', 'done'], fail: [`<span class="bad r">${ic('bad')}</span>`, 'failed'], mute: [`<span class="warn r">${ic('warn')}</span>`, 'no answer'] };
// from: its source, for a name that is there twice. x: the mouse is on it. narrow: no room for the word. rename: the field in its place.
const t1 = (name, { on, badge = '', bad, icon = 'table', mark, from = '', x, narrow, rename } = {}) => { const [m, word] = MARK[mark] ?? [icon ? ic(icon) : '', badge]; return `<div class="tab ${on ? 'on' : ''} ${x ? 't-over' : ''} ${from ? 't-twin' : ''}">${m}${rename ?? `<span class="cut">${name}</span>`}${from ? `<span class="t-from cut">${from}</span>` : ''}${word && !narrow ? `<span class="badge mine ${bad || mark === 'fail' ? 'e' : ''}">${word}</span>` : ''}${x ? `<span class="t-x">${close('Close, ⌘W')}</span>` : ''}</div>`; };
const strip = (...t) => `<div class="tabs">${t.join('')}<div class="tab" title="New tab ⌘T">${ic('plus')}</div></div>`;
const low = (text, acts = '') => `<div class="bar"><span class="grow">${text}</span>${acts}</div>`;
const prog = '<div class="prog"></div>';
const caret = '<span class="caret h"></span>';
const menu = (items, style, { foot = '' } = {}) => `<div class="pop" role="menu" style="${style}"><ul>${items.map(i => i === '-' ? '<li class="d-rule"></li>' : typeof i === 'string' ? `<li class="d-head">${i}</li>` : `<li role="menuitem" class="${i[2] ?? ''}">${i[0]}${i[1] ? `<span class="end">${i[1]}</span>` : ''}</li>`).join('')}</ul>${foot ? `<div class="d-foot">${foot}</div>` : ''}</div>`;
const k = s => `<kbd>${s}</kbd>`;
const seg = (on, ...names) => `<span class="seg">${names.map(n => `<span class="${n === on ? 'on' : ''}">${n}</span>`).join('')}</span>`;
const sw = (on, label) => `<span class="toggle ${on ? 'on' : ''}" role="switch" aria-checked="${!!on}" aria-label="${label}"><i></i></span>`;
// A question. No default button: Enter never does the dangerous thing, and the focus starts on the safe one.
const ask = (title, e, body, acts) => `<div class="card d-card" role="dialog" aria-label="${title}"><header><h3 class="grow">${title}</h3>${e ? env(e) : ''}</header><div class="in">${body}</div><footer>${acts}</footer></div>`;
const st = (...a) => stat(...a) + zone;
const fail = (code, msg, more = '') => `<div class="d-err"><div class="note e"><b>${code}</b><span>${msg}</span></div>${more}</div>`;

const tree = [
  ['', 'down', 'db', 'prod-replica', 1], ['d1', 'down', 'schema', 'public', 0, '41'],
  ['d2', 'right', 'table', 'customers', 0, '1.2M'], ['d2', 'right', 'table', 'orders', 0, '8.4M'],
  ['d2', 'down', 'table', 'payments', 0, '8.6M'], ['d3', '', '', 'id', 0, 'int8'], ['d3', '', '', 'order_id', 0, 'int8 → orders'],
  ['d3', '', '', 'status', 0, 'payment_status'], ['d3', '', '', 'provider_ref', 0, 'text'],
  ['d2', 'right', 'table', 'payment_attempts', 0, '11.3M'], ['d2', 'right', 'table', 'refunds', 0, '212k'], ['d1', 'right', 'schema', 'billing', 0, '12'],
  ['', 'right', 'db', 'prod-primary', 1], ['', 'right', 'db', 'staging-primary', 0], ['', 'right', 'db', 'checkout_dev', 0],
];
const li = ([d, ch, i, n, prod, end = ''], on, c = '') => `<li class="${d} ${n === on ? 'on' : ''} ${c}${!d && i === 'key' ? ' t-key' : ''}">${ch ? ic(ch) : i || d === 'd4' ? '<span style="width:14px;flex:none"></span>' : ''}${i ? ic(i) : ''}<span class="cut ${d === 'd3' && !i ? 'mono sm' : ''}">${n}</span>${prod ? '<span class="env production" title="Production">PROD</span>' : ''}${end ? `<span class="end ${d === 'd3' && !i ? 't-soft' : ''}">${end}</span>` : ''}</li>`;
// A group of sources. Its sources are not indented: the line above it and the bold name say where it begins, the next one where it ends.
const grp = (name, n, { open, c = '', label } = {}) => `<li class="t-grp ${c}">${ic(open ? 'down' : 'right')}${label ?? `<b class="cut">${name}</b>`}${n === '' ? '' : `<span class="end">${n}</span>`}</li>`;
const head = (t, b = '', s = '') => `<div class="sec"${s ? ` style="${s}"` : ''}>${t} ${b}</div>`;
const add = sideTools;
const side = (on = 'orders', rows = tree, hist = [['attempts for 8841', '10:32'], ['orders by status', '10:31'], ['refunds today', '09:58'], ['failed captures', '09:41']]) => `<aside class="side">${head('Sources', add)}
  <ul class="tree">${rows.map(r => typeof r === 'string' ? r : li(r, on)).join('')}</ul>${head('History', btn('All', { c: 'bare', k: '⌘E' }), 'margin-top:4px')}<ul class="tree">${hist.map(([n, t]) => `<li>${ic('clock')}<span class="cut">${n}</span><span class="end">${t}</span></li>`).join('')}</ul>
  ${head('Saved', '', 'margin-top:4px')}<ul class="tree"><li>${ic('right')}${ic('schema')}<span class="cut">Starter queries</span><span class="end">6</span></li>${['Stuck captures', 'Đối soát hoàn tiền', 'Slow statements'].map(n => `<li>${ic('save')}<span class="cut">${n}</span></li>`).join('')}</ul></aside>`;
// On the primary and on staging the tree shows that source opened instead of the replica.
const closed = [['', 'right', 'db', 'prod-replica', 1]], rest = tree.slice(1, 4).concat([['d2', 'right', 'table', 'payments', 0, '8.6M']], tree.slice(9, 12));
const treeOn = name => [...closed, ['', name === 'prod-primary' ? 'down' : 'right', 'db', 'prod-primary', 1], ...(name === 'prod-primary' ? rest : []), ['', name === 'staging-primary' ? 'down' : 'right', 'db', 'staging-primary', 0], ...(name === 'staging-primary' ? rest : []), tree.at(-1)];

// Every kind of row that the sidebar has after S2.
const every = () => `<aside class="side">${head('Sources', add)}<ul class="tree">${[['', 'right', 'db', 'checkout_dev', 0], grp('prod', 3, { open: 1 }), ['', 'down', 'db', 'prod-replica', 1], ['d1', 'down', 'schema', 'public', 0, '41'],
  ['d2', 'right', 'table', 'customers', 0, '1.2M'], ['d2', 'down', 'table', 'orders', 0, '8.4M'], ['d3', '', '', 'id', 0, 'int8, key'], ['d3', '', '', 'created_at', 0, 'timestamptz, key'], ['d3', 'down', 'table', 'Partitions', 0, '24'],
  ['d4', '', '', 'orders_2026_01', 0, '388k'], ['d4', '', '', 'orders_2026_02', 0, '351k'], ['d4', '', '', 'orders_2026_03', 0, '402k'], ['d3', 'right', 'hash', 'Keys and indexes', 0, '5'],
  ['d2', 'right', 'table', 'payment_audit_2019', 0, '33M'], ['d2', 'right', 'table', 'payment_audit_2020', 0, '38M'], ['d2', 'right', 'view', 'Views', 0, '3'], ['d2', 'right', 'fn', 'Functions', 0, '12'], ['d2', 'right', 'type', 'Types', 0, '4'],
  ['d2', 'right', 'box', 'From pg_trgm', 0, '31'], ['d2', 'right', 'box', 'From postgis', 0, '782'], ['d1', 'right', 'schema', 'billing', 0, '12'],
  ['d1', 'right', 'schema', '<span class="mid">System schemas</span>', 0, ''], ['', 'right', 'key', 'prod-primary', 1], ['', 'right', 'db', 'billing-replica', 1], grp('test', 2)].map(r => typeof r === 'string' ? r : li(r, 'orders_2026_02')).join('')}</ul></aside>`;
const small = (w, h, title, o) => `<div class="t-stage"><p class="mid">${title}</p><div class="t-win" style="width:${w}px;height:${h}px">${win(o)}</div></div>`;
const win = ({ side: s = side(), over = '', ...o }) => shell({ solo: 1, side: s, cover: over, ...o });
const resBar = (on, right, n = '') => rtabs(on, right, ['Results', 'Plan', `Raw${n}`]);
const param = (name, v, type, { c = '', isNull, msg = '', w = 210 } = {}) => `<div class="params" ${msg ? 'style="align-items:flex-start"' : ''}><span class="mono" ${msg ? 'style="line-height:24px"' : ''}>:${name}</span><span><span class="r">${isNull ? `<span class="field mono" style="width:${w}px">${val(null)}</span>` : `<input aria-label="${name}" class="field mono ${c}" value="${esc(v)}" style="width:${w}px"${c.includes('wrong') ? ' aria-invalid="true"' : ''}>`}<span class="dim">${type}</span>${btn(isNull ? 'Type a value' : 'Use NULL', { c: 'bare' })}</span>${msg}</span></div>`;
const pane = (tabs, body, { prod = 1, over = '' } = {}) => `<section class="pane">${tabs}<div class="work ${prod ? 'production' : 'other'}">${body}</div>${over}</section>`;
const human = (cols => cols.map(([n, t, o = {}]) => [n, t, { ...o, masked: 0 }]))(orderCols);

/* ---- a password Tandem does not have: asked for when the source is used ---- */
const pwRow = (wrong, msg = '') => `<div class="rowf ${msg ? 'd-top' : ''}"><label for="d-pw${wrong ? 2 : ''}">Password</label><span><input id="d-pw${wrong ? 2 : ''}" type="password" class="field focus ${wrong ? 'd-wrong' : ''}" ${wrong ? 'aria-invalid="true"' : ''} value="${wrong ? 'xxxxxxxx' : ''}">${msg}</span></div>`;
const keep = on => `<div class="rowf"><span>Keep it</span><span>${seg(on, 'In the keychain', 'Until you quit')}</span></div>`;
const askPw = ({ why = 'PostgreSQL asks for the password of <b>linh_rw</b>. Tandem has none.', go = 'Connect and run', on = 'In the keychain', wrong, msg, more = '' } = {}) =>
  ask('Password for prod-primary', 'production', `<p>${why}</p>${more}${pwRow(wrong, msg)}${keep(on)}`, `${btn(go, { c: 'main big', k: '↩' })}${btn('Do not connect', { c: 'big', k: 'Esc' })}`);

/* ---- the window ---- */
const oSql = ordersSql.map(([t, o]) => [t, { ...o, by: 0 }]);
const four = [3, 4, 5, 6], fourSum = four.reduce((s, y) => s + +orders[y][5], 0);
const ordersTab = o => strip(t1('orders by status', { on: 1, ...o }), t1('attempts for 8841'), t1('refunds today'));
const readyPane = (barText = rowTools, more = '', o = {}) => pane(ordersTab(), `${tools(o)}${ed(oSql)}
  ${paramRow('d-since', 'since', '2027-01-01 10:00:00+07', 'timestamptz')}
  <div class="res">${resBar('Results', barText)}${more}<div class="scroll">${grid(human, orders, { cell: (y, c) => c === 5 && four.includes(y) ? `sel ${y === 3 ? 'a1' : ''}` : '' })}</div></div>`);
const ready = (lag = 'Replica, 4 s behind') => st('Connected', 'PostgreSQL 16.4', lag, '34 rows, all loaded', '184 ms', `Selected 4: sum <b>${vnd(fourSum)}</b>, average <b>${vnd(fourSum / 4)}</b>`);

const late = pane(strip(t1('orders by status'), t1('refunds for 8841', { on: 1 }), t1('attempts for 8841')), `${tools()}${ed([
  ['-- Đã hoàn tiền cho khoản thu trùng của đơn 8841 chưa?', {}], 'SELECT r.id, r.payment_id, r.amount_vnd, r.created_at', 'FROM refunds r', 'JOIN payments p ON p.id = r.payment_id', 'WHERE p.order_id = :order_id;‸'])}
  ${param('order_id', '8841', 'int8')}<div class="res">${resBar('Results', rowTools)}${bar('<b>prod-replica is 94 s behind.</b><span>Rows written since 10:49:12 may be missing here.</span>', btn('Run again'), 'w')}${mid('No rows match', 'The statement ran in 12 ms and returned 0 rows. Run it again when the replica has caught up, or ask prod-primary.', btn('Run on prod-primary'))}</div>`);

const json = `{
  "id": <span class="n">12345678901234567890</span>,
  "object": <span class="s">"capture"</span>,
  "status": <span class="s">"succeeded"</span>,
  "amount": <span class="n">99000</span>,
  "currency": <span class="s">"vnd"</span>,
  "captured_at": <span class="s">"2027-01-01T03:12:09.948Z"</span>,
  "idempotency_key": <span class="k">null</span>,
  "metadata": {
    "order_id": <span class="s">"8841"</span>,
    "attempt": <span class="n">3</span>,
    "scheduled_by": <span class="s">"sweeper"</span>
  },
  "fee": <span class="n">0.10</span>
}`;
const respCols = [...attemptCols.slice(0, 6), ['response', 'jsonb']];
const resp = attempts.map((r, i) => [...r.slice(0, 6), ['{"error": "lock_timeout", "waited_ms": 2000}', '{"id": 12345678901234567889, "object": "capture", "status": "succeeded"}', '{"id": 12345678901234567890, "object": "capture", "status": "succeeded"}'][i]]);
const viewHead = on => `<header>${seg(on, 'Value', 'Row')}<span class="grow"></span>${btn('Copy', { c: 'bare', k: '⌘C' })}${close('Close the viewer')}</header>`;
const viewer = `<aside class="d-view" aria-label="Value">${viewHead('Value')}<div class="d-sub"><b>response</b><span class="dim grow">jsonb, row 3</span><span class="dim">264 bytes</span></div><pre>${json}</pre></aside>`;
const attSql = [['-- Vì sao đơn 8841 bị trừ tiền hai lần?', {}], 'SELECT pa.id, pa.payment_id, pa.attempt_no, pa.status,', '       pa.provider_ref, pa.created_at, pa.response', 'FROM payment_attempts pa', 'JOIN payments p ON p.id = pa.payment_id', 'WHERE p.order_id = :order_id‸', 'ORDER BY pa.created_at;'];
const valuePane = pane(strip(t1('orders by status'), t1('attempts for 8841', { on: 1 }), t1('refunds today')), `${tools()}${ed(attSql)}${param('order_id', '8841', 'int8')}
  <div class="res">${resBar('Results', `${btn('Filter', { c: 'bare' })}${btn('Columns', { c: 'bare' })}${btn('Export', { c: 'bare' })}`)}<div class="d-split"><div class="scroll">${grid(respCols, resp, { cell: (y, c) => y === 2 && c === 6 ? 'sel a1' : '' })}</div>${viewer}</div></div>`);

const stuck = ['UPDATE orders', "SET status = 'payment_failed', updated_at = now()", "WHERE status = 'capturing'", "  AND created_at < now() - interval '10 minutes';"];
const before = [['release stuck orders', '10:43'], ['attempts for 8841', '10:32'], ['orders by status', '10:31'], ['refunds today', '09:58']];
const crashed = pane(strip(t1('orders by status'), t1('release stuck orders', { on: 1, badge: 'lost', icon: 'table' }), t1('attempts for 8841')), `${tools({ name: 'prod-primary' })}${ed([...stuck.slice(0, 3), stuck[3] + '‸'])}
  <div class="res">${resBar('Results', '')}${mid('This run was lost when Tandem closed', 'Its transaction was still open, so PostgreSQL rolled it back. No row was changed. Nothing runs again by itself.', btn('Open the run in History'))}</div>`);

const startPane = `<section class="pane">${strip(t1('Start', { on: 1, icon: '' }))}<div class="start" style="padding-top:40px"><div class="card d-card" style="max-width:none;box-shadow:none"><header><h3 class="grow">Your sources, tabs and history could not be read</h3></header><div class="in"><p>The file that holds them is damaged. Tandem set it aside and started with an empty one. Your databases are not affected.</p>
    ${facts([['Kept at', '<span class="mono">~/Library/Application Support/Tandem/damaged-2027-01-01-1053.db</span>'], ['Last written', '10:44 today'], ['To go on', 'Add your sources again below, with their passwords']])}</div><footer>${btn('Show the file in Finder', { c: 'big' })}${btn('Copy its path', { c: 'big' })}</footer></div>
    ${startBody()}</div></section>`;

// Quitting while the disk does not have all of the text. "Try saving again" is blue because it is the one that loses nothing.
const notOnDisk = (title, why, { tried, button = 'Try saving again' } = {}) => ask(title, '', `<p>${why} If you quit now, what you typed there last is lost.</p><p class="mid">As soon as everything is saved, Tandem quits by itself.</p>`,
  btn(button, { c: `main big ${tried ? 'focus' : ''}` }) + btn('Quit without saving', { c: 'big' }) + (tried ? btn('Stay in Tandem', { c: 'big', k: 'Esc' }) : safe('Stay in Tandem')));
// Closing or quitting while the form of a source is not saved. Not blue, because it throws away what was typed.
const notSaved = (title, text, act = 'Close') => ask(title, '', `<p>${text}</p>`, btn(`${act} without saving`, { c: 'big' }) + safe('Keep editing'));
const unsaved = (name = 'orders by status') => bar('<b>Tabs and history are not being saved.</b><span>The disk is full. You can go on working. What you type now is lost when Tandem closes.</span>', btn('Try saving again') + btn(`Save “${name}” as a file`), 'w');
const solo = { id: 'solo', name: 'Phase 1 window', states: {
  'Ready': win({ main: readyPane(), status: ready() }),
  'Search': win({ main: readyPane(), status: ready(), over: '' }) + palette('re', [
    ['Tables', [['table', '<b>re</b>funds', 'prod-replica, public', 'Open rows'], ['table', '<b>re</b>funds', 'prod-primary, public']]],
    ['Tabs', [['table', '<b>re</b>funds today', 'prod-replica']]],
    ['Saved', [['save', 'Đối soát hoàn tiền', '<b>re</b>ads refunds']]],
    ['Commands', [['', '<b>Re</b>open the last closed tab', '', k('⌘⇧T')], ['', '<b>Re</b>name this tab'], ['', '<b>Re</b>ad the schema again']]],
  ]),
  'Replica behind': win({ side: side('refunds'), main: late, status: st('Connected', 'PostgreSQL 16.4', '<span class="warn">Replica, 94 s behind</span>', '0 rows', '12 ms') }),
  'Value viewer': win({ side: side('payment_attempts'), main: valuePane, status: st('Connected', 'PostgreSQL 16.4', 'Replica, 2 s behind', '3 rows, all loaded', '212 ms', 'Selected 1') }),
  'After a crash': win({ side: side('prod-primary', treeOn(''), before), top: bar('<b>Tandem closed unexpectedly at 10:44.</b><span>All text and values are back. 2 runs were lost.</span>', btn('Show the lost runs') + close('Hide this message')), main: crashed, status: st('Not connected', 'prod-primary connects when you run something') }),
  'Sources in groups': win({ side: side('orders', [['', 'right', 'db', 'checkout_dev', 0], ['', 'right', 'db', 'reports_local', 0], grp('prod', 3, { open: 1 }), ...tree.slice(0, 12), ['', 'right', 'db', 'prod-primary', 1], ['', 'right', 'db', 'billing-replica', 1], grp('test', 2)]), main: readyPane(), status: ready() }),
  'Every kind of row': small(1240, 680, '1240 × 680, the smallest window, with the sidebar at its usual 256 px.', { side: every(), main: readyPane(), status: ready() }),
  'Every kind of row, 200 px': small(1240, 680, 'The same with the sidebar at 200 px, as narrow as it gets.', { side: every().replace('class="side"', 'class="side" style="width:200px"'), main: readyPane(), status: ready() }),
  'Password needed': win({ side: side('prod-primary', treeOn('')), main: pane(strip(t1('orders by status'), t1('check order 8841', { on: 1 }), t1('attempts for 8841')), `${tools({ name: 'prod-primary' })}${ed([['-- Đơn 8841 trên máy chính, không phải bản sao', {}], 'SELECT id, status, total_vnd, updated_at', 'FROM orders', 'WHERE id = 8841;‸'])}<div class="res">${prog}</div>`, { over: veil(askPw()) }), status: st('Not connected', 'Waiting for the password') }),
  'Not being saved': win({ top: unsaved(),  main: readyPane(), status: ready() }),
  'Quitting, text not on the disk': win({ top: unsaved(), main: readyPane(), status: ready(), over: veil(notOnDisk('“orders by status” is not saved', 'The disk is full.'), 'win') }),
  'Damaged file': win({ side: emptySide, main: startPane, status: st('No source connected') }),
} };

/* ---- source form: one form in every phase. From Phase 2 it also says what agents can do here, from Phase 3 it offers Google Cloud logs. ---- */
const picks = [['replica-1.db.example.com / checkout', '~/.pgpass'], ['replica-2.db.example.com / billing', '~/.pgpass'], ['service “staging”', '~/.pg_service.conf']];
const found = `<div class="pop d-found" role="menu"><ul>${picks.map(([n, d], i) => `<li class="${i === 1 ? 'on' : ''}" role="menuitem">${ic('db')}<span>${n}</span><span class="end">${d}</span></li>`).join('')}</ul><div class="d-foot">Fills the form. Passwords in <span class="mono">~/.pgpass</span> stay there.</div></div>`;
const yours = `<section><h2>How you work on this source</h2><ul class="d-set">
    <li><b>Your changes</b><p>On production a change waits until you press Commit.</p><button class="btn">Manual commit ${ic('down')}</button></li>
    <li><b>Read-only for me</b><p>Refuses every write before it is sent.</p>${sw(1, 'Read-only for me')}</li>
    <li><b>Behind a transaction pooler</b><p>For PgBouncer in transaction mode. <span class="mono">SET</span> and temporary tables do not last there.</p>${sw(0, 'Behind a transaction pooler')}</li>
    <li><b>Time limit for a run</b><p>Empty means no limit.</p><input class="field mono" aria-label="Time limit in seconds" placeholder="seconds" style="width:96px"></li>
    <li><b>Sessions at most</b><p>One for each tab that runs something, and one for the schema.</p><input class="field mono num" aria-label="Sessions at most" value="10" style="width:96px"></li></ul>`;
const theirs = `<h2 style="margin-top:6px">What agents can do here</h2><ul class="modes">${modes.map(([n, d], i) => `<li class="${i === 2 ? 'on' : i === 3 ? 'off' : ''}"><span class="radio"></span><b>${n}</b><span class="${i === 3 ? '' : 'mid'}">${i === 3 ? 'Locked on production. Unlock it once the source is saved.' : d}</span></li>`).join('')}</ul>
  <ul class="d-set"><li><b>No role of their own yet</b><p>Agents would read as <span class="mono">linh_ro</span>. Only the privileges of an own role are a real barrier.</p>${btn('Create an agent role')}</li>
    <li><b>3 columns are masked for agents</b><p><span class="mono">customers.email</span>, <span class="mono">customers.phone</span> and <span class="mono">api_clients.secret_hash</span>, by name. You see them.</p>${btn('See masking rules')}</li>
    <li><b>Agents see only what I send them</b><p>Hides your tabs and results of this source until you press Send to agent.</p>${sw(0, 'Agents see only what I send them')}</li></ul>`;
// The password of a source that exists. Its value is never in the field, so the words say that there is one, and nothing shows how long it is.
const STORED = { ph: 'Stored. Type to replace it', note: 'Kept in the keychain', forget: 1 };
const HELD = { ph: 'Type to replace it', note: 'Until you quit', forget: 1 };
// What does not fit beside the field goes below it, whole.
const pwField = ({ ph = '~/.pgpass is used if empty', note = '', msg = '', c = '', forget } = {}) => `<div class="rowf d-top"><span>Password</span><span><span class="r" style="flex-wrap:wrap"><input aria-label="Password" type="password" class="field ${c}" style="flex:1 1 176px" ${c.includes('wrong') ? 'aria-invalid="true"' : ''} placeholder="${ph}">${note ? `<span class="dim nowrap" style="flex:none">${note}</span>` : ''}${forget ? btn('Forget the password') : ''}</span>${msg}</span></div>`;
// Host, port or role is another one now: the stored password does not go there.
const WAS = 'linh_ro on <span class="nowrap">replica-2.db.example.com:5432</span>';
const notHere = (why = 'Tandem does not send it to another server.') => `<span class="d-msg q" role="status"><b>The stored password was for ${WAS}.</b> ${why} Saving forgets it.</span>`;
const inSidebar = name => `<p class="d-msg q" role="status" style="margin:0"><b>${name} is in the sidebar.</b> Nothing connects until you use it.</p>`;
const tlsMeans = 'Nobody can read along, and no other server can pose as this one.';
const form = ({ added, name = 'New source', hostName = 'replica-2.db.example.com', pwRow = '', same, pw = '', tests, save = 'Save source', test = 'Test connection', pwNote = 'Goes to the keychain', wrong, over, pick = '', agents, bar: row = strip(t1('orders by status'), t1(name, { on: 1, icon: 'db' })) }) => pane(row, `<div class="form"><section>${agents ? `<h2>New source</h2><div class="rowf"><span>Kind</span><span>${seg('PostgreSQL', 'PostgreSQL', 'Google Cloud logs')}</span></div>` : '<h2>PostgreSQL connection</h2>'}
  <div class="rowf"><label for="d-url">Paste a URL</label><span class="r d-rel"><input id="d-url" class="field mono" placeholder="postgres://user@host:5432/database"><button class="btn" aria-expanded="${!!pick}">Found on this Mac ${ic('down')}</button>${pick}</span></div>${field('Label', 'billing-replica', 'd-l', '')}
  <div class="rowf"><label for="d-grp">Group</label><span class="d-combo"><input id="d-grp" class="field" role="combobox" aria-expanded="false" placeholder="None">${ic('down')}</span></div>
  <div class="rowf"><span>Environment</span><span>${seg('Production', 'Local', 'Development', 'Staging', 'Production')}</span></div>
  <div class="rowf"><span>Host and port</span><span class="r"><input aria-label="Host" class="field mono" value="${hostName}"><input aria-label="Port" class="field mono" value="5432" style="width:72px;flex:none"></span></div>
  ${field('Database', 'billing', 'd-d')}<label class="rowf" for="d-sch"><span>Schema</span><input id="d-sch" class="field mono" placeholder="search_path of the role"></label>${field('Your role', 'linh_ro', 'd-u')}
  ${pwRow || `<div class="rowf ${pw ? 'd-top' : ''}"><span>Password</span><span><span class="r"><input aria-label="Password" type="password" class="field ${wrong ? 'd-wrong focus' : ''}" ${wrong ? 'aria-invalid="true"' : ''} value="xxxxxxxxxxxx"><span class="dim nowrap" style="flex:none">${pwNote}</span></span>${pw}</span></div>`}
  <div class="rowf d-top"><span>TLS</span><span><button class="btn">Verify certificate and host ${ic('down')}</button><span class="d-msg">${tlsMeans}</span></span></div>
  <div class="r" style="margin-top:4px;flex-wrap:wrap">${(same || added ? off : String)(btn(save, { c: 'main big' }))}${btn(test, { c: 'big' })}${added ? btn('Open a tab', { c: 'big' }) : ''}${btn(same || added ? 'Close' : 'Close without saving', { c: 'big' })}</div>
  ${same ? '<p class="mid">Nothing is changed yet.</p>' : tests?.length === 0 ? '' : tests ? `<ul class="checks">${tests.map(([i, t]) => `<li><span class="${i === 'x' ? 'bad' : i === 'warn' ? 'warn' : ''}">${ic(i)}</span><span>${t}</span></li>`).join('')}</ul>` : '<p class="mid">You can save without testing. Nothing connects until you use the source.</p>'}${added ? inSidebar(name) : ''}</section>${yours}${agents ? theirs : ''}</section></div>`, { over });
const passed = [['ok', 'Connected in 42 ms. PostgreSQL 16.4, TLS 1.3, certificate verified.'], ['ok', 'This is a replica, 1 s behind its primary.'], ['ok', 'Your role <span class="mono">linh_ro</span> can read 18 tables and write to none.']];
const withBilling = side('billing-replica', [...tree, ['', 'right', 'db', 'billing-replica', 1]]);
const sourceForm = { id: 'source-form', name: 'Source form', states: {
  'Tested': win({ side: side(''), status: st('Not saved yet'), main: form({ tests: passed }) }),
  'Found on this Mac': win({ side: side(''), status: st('Not saved yet'), main: form({ pick: found }) }),
  'Test failed': win({ side: side(''), status: st('Not saved yet'), main: form({ wrong: 1, test: 'Test again', pw: '<span class="d-msg" role="alert"><b>PostgreSQL refused this password for linh_ro.</b>Type it again, or check the role above. The server does not say which of the two is wrong.</span><span class="mono dim sm" style="display:block;margin-top:6px">28P01: password authentication failed for user "linh_ro"</span>', tests: [['x', 'The test failed. You can save the source anyway.']] }) }),
  'Just added': win({ side: withBilling, status: st('Saved'), main: form({ added: 1, name: 'billing-replica', save: 'Save changes', pwRow: pwField(STORED), tests: passed }) }),
  'Keychain refused': win({ side: withBilling, status: st('Saved'), main: form({ added: 1, name: 'billing-replica', save: 'Save changes', tests: [], pwRow: pwField({ ...HELD, msg: `<span class="d-msg w" role="alert"><b>macOS did not let Tandem use the keychain.</b>The source is saved without its password. Tandem keeps it until you quit. After that it asks when you use the source.</span><span class="r" style="margin-top:8px">${btn('Store in the keychain again')}</span>` }) }) }),
  'Changing a source': win({ side: withBilling, status: st('Nothing is changed yet'), main: form({ name: 'billing-replica', save: 'Save changes', same: 1, pwRow: pwField(STORED) }) }),
  'Changed to another host': win({ side: withBilling, status: st('Not saved yet'), main: form({ name: 'billing-replica', save: 'Save changes', hostName: 'replica-3.db.example.com', pwRow: pwField({ msg: notHere() }) }) }),
  'Closing, not saved': win({ side: side(''), status: st('Not saved yet'), main: form({ tests: passed, over: veil(notSaved('Close “New source”?', 'This source is not saved. What you typed is lost, and ⌘⇧T does not bring it back.')) }) }),
  'Quitting, not saved': win({ side: side(''), status: st('Not saved yet'), main: form({ tests: passed }), over: veil(notSaved('“New source” is not saved', 'If you quit now, what you typed there is lost.', 'Quit'), 'win') }),
  'With agents and logs': shell({ follow: false, side: sidebar(''), status: stat('Not saved yet') + budget, main: form({ agents: 1, tests: passed, bar: tabs(tab('h', 'orders by status'), tab('h', 'New source', { on: 1, icon: 'db' })) }) }),
} };

/* ---- object details ---- */
const payColumns = [['id', 'int8', 'not null', 'generated always as identity', ''], ['order_id', 'int8', 'not null', '', 'Đơn hàng được thu tiền'], ['status', 'payment_status', 'not null', "'pending'", 'pending, capturing, captured, capture_failed, voided'], ['provider', 'text', 'not null', '', 'card_gateway or qr_gateway'], ['provider_ref', 'text', '', '', 'Mã giao dịch phía nhà cung cấp'], ['amount_vnd', 'numeric(14,0)', 'not null', '', ''], ['captured_at', 'timestamptz', '', '', 'Set by the worker after the provider answers'], ['last_error', 'text', '', '', ''], ['created_at', 'timestamptz', 'not null', 'now()', ''], ['updated_at', 'timestamptz', 'not null', 'now()', '']];
const list = (rows, i) => `<ul class="d-list">${rows.map(([a, b, c = '']) => `<li>${i ? ic(i) : ''}<span class="mono cut">${a}</span><span class="mid cut">${b}</span>${c ? `<span class="end">${c}</span>` : ''}</li>`).join('')}</ul>`;
const detHead = on => `<div class="tools">${source('prod-replica', 'production')}<span class="sep"></span>${btn('Open rows', { c: 'main' })}<span class="grow"></span><span class="dim">Read from the catalog at 10:05</span>${btn('Refresh')}</div>${rtabs(on, '', ['Details', 'Definition'])}`;
const def = ['-- Generated by Tandem. PostgreSQL does not keep the original text of a table.', 'CREATE TABLE public.payments (', '  id           int8 GENERATED ALWAYS AS IDENTITY,', '  order_id     int8 NOT NULL,', "  status       payment_status NOT NULL DEFAULT 'pending',", '  provider     text NOT NULL,', '  provider_ref text,', '  amount_vnd   numeric(14,0) NOT NULL,', '  captured_at  timestamptz,', '  last_error   text,', '  created_at   timestamptz NOT NULL DEFAULT now(),', '  updated_at   timestamptz NOT NULL DEFAULT now(),', '  CONSTRAINT payments_pkey PRIMARY KEY (id),', '  CONSTRAINT payments_provider_ref_key UNIQUE (provider, provider_ref),', '  CONSTRAINT payments_amount_check CHECK (amount_vnd > 0),', '  CONSTRAINT payments_order_id_fkey FOREIGN KEY (order_id) REFERENCES orders (id)', ');', '', 'CREATE INDEX payments_order_id_idx ON public.payments (order_id);', "CREATE INDEX payments_stuck_idx ON public.payments (created_at) WHERE status = 'capturing';", '', 'CREATE TRIGGER payments_touch BEFORE UPDATE ON public.payments', '  FOR EACH ROW EXECUTE FUNCTION touch_updated_at();', '', "COMMENT ON COLUMN public.payments.order_id IS 'Đơn hàng được thu tiền';"];
const detTabs = strip(t1('orders by status'), t1('attempts for 8841'), t1('payments', { on: 1, badge: 'details' }));
const detStatus = st('Connected', 'PostgreSQL 16.4', 'Replica, 4 s behind');
const objectDetails = { id: 'object', name: 'Object details', states: {
  'Details': win({ side: side('payments'), status: detStatus, main: pane(detTabs, `${detHead('Details')}<div class="d-doc"><div><div class="r" style="margin-bottom:6px">${ic('table')}<h2 style="margin:0">public.payments</h2></div><p class="mid" style="margin-bottom:8px">Một dòng cho mỗi lần thu tiền của một đơn hàng. Một đơn có thể có nhiều dòng.</p>
    <div class="d-big"><span class="mid">About <b>8.6M</b> rows</span><span class="mid"><b>2.1 GB</b> and <b>1.4 GB</b> of indexes</span><span class="mid">Owner <span class="mono">checkout_owner</span></span><span class="mid">Last analyzed 04:12 today</span></div></div>
    <div><h2>Columns</h2><div class="d-frame">${grid([['name', 'text'], ['type', 'text'], ['null', 'text'], ['default', 'text'], ['comment', 'text']], payColumns.map(r => r.map(v => v === '' ? { html: '<span></span>' } : v))).replace(/<small>text<\/small>/g, '').replaceAll('<th>', '<th style="height:28px">').replace('<th class="i">', '<th class="i" style="height:28px">')}</div></div>
    <div class="d-cols"><div><h2>Keys and indexes</h2>${list([['payments_pkey', 'primary key (id)', '184 MB'], ['payments_provider_ref_key', 'unique (provider, provider_ref)', '612 MB'], ['payments_order_id_idx', '(order_id)', '190 MB'], ['payments_stuck_idx', "(created_at) where status = 'capturing'", '48 kB']], 'key')}</div>
    <div><h2>Tables that refer to this one</h2>${list([['payment_attempts', 'payment_id', '11.3M'], ['refunds', 'payment_id', '212k']], 'table')}</div>
    <div><h2>Constraints</h2>${list([['payments_order_id_fkey', 'order_id → orders (id)'], ['payments_amount_check', 'amount_vnd > 0']])}</div>
    <div><h2>Triggers</h2>${list([['payments_touch', 'before update, touch_updated_at()']], 'fn')}</div></div></div>`) }),
  'Definition': win({ side: side('payments'), status: detStatus, main: pane(detTabs, `${detHead('Definition')}${bar('<span class="mid">Read-only. Partial indexes, checks and composite keys are included. Privileges are not.</span>', btn('Copy') + btn('Open as SQL in a new tab'))}<div class="scroll">${ed(def.map(l => [l, {}]))}</div>`) }),
} };

/* ---- your own transaction ---- */
const mine = ['-- Khách đã được hoàn tiền, chuyển các đơn kẹt sang payment_failed'];
const check = ['SELECT id, status, updated_at, created_at FROM orders', 'WHERE updated_at = now();  -- rows changed in this transaction'];
const txEd = (last, where = 'check') => ed([[mine[0], {}], ...stuck.map(l => [l, { in: where === 'upd' ? 1 : 0 }]), ['', {}], ...last.map((l, i) => [l, { in: where === 'check' ? 1 : 0, cur: i === last.length - 1 }])]);
const changed = [...orders.map(o => [o[0], o[1]]), ['8768', '2027-01-01 09:41:20+07'], ['8759', '2027-01-01 09:40:58+07'], ['8744', '2027-01-01 09:38:07+07']].map(([id, t]) => [id, 'payment_failed', '2027-01-01 10:46:22+07', t]);
const txCols = [['id', 'int8', { num: 1 }], ['status', 'order_status'], ['updated_at', 'timestamptz'], ['created_at', 'timestamptz']];
const txTabs = (badge = 'not committed', bad) => strip(t1('orders by status'), t1('release stuck orders', { on: 1, badge, bad }), t1('attempts for 8841'));
const end2 = btn('Commit 37 rows', { c: 'main', k: '⌃⌘K' }) + btn('Roll back', { k: '⌃⌘N' });
const txPane = (b, e, res, o = {}) => pane(txTabs(o.badge, o.bad), `${tools({ name: 'prod-primary', stuck: o.stuck })}${b}${e}<div class="res">${res}</div>`, { over: o.over });
const txRows = resBar('Results', rowTools) + `<div class="scroll">${grid(txCols, changed)}</div>`;
const txSide = side('orders', treeOn('prod-primary'), [['release stuck orders', '10:46'], ['attempts for 8841', '10:32'], ['orders by status', '10:31'], ['refunds today', '09:58']]);
const openBar = bar('<b>Transaction open for 2:10, 37 rows changed.</b><span class="mid">Only this tab sees the change until you commit.</span>', end2);
const txStatus = (...a) => st('Connected', 'PostgreSQL 16.4', ...a);
const wrongDelete = [['-- Xóa hai đơn thử nghiệm của QA', {}], ['DELETE FROM orders;‸', { in: 1, cur: 1 }], ['WHERE id IN (8790, 8787);', {}]];
const ownTx = { id: 'own-transaction', name: 'Your own transaction', states: {
  'Open': win({ side: txSide, status: txStatus('Transaction open', '37 rows, all loaded', '9 ms'), main: txPane(openBar, txEd([check[0], check[1] + '‸']), txRows) }),
  'Open for long': win({ side: txSide, status: txStatus('Transaction open', '37 rows, all loaded', '9 ms'), main: txPane(bar('<b>Transaction open for 5:12, 37 rows changed.</b><span>Until you end it, other sessions cannot change these 37 rows and wait if they try.</span>', end2, 'w'), txEd([check[0], check[1] + '‸']), txRows) }),
  'Aborted after an error': win({ side: txSide, status: txStatus('Transaction aborted', '4 ms'), main: txPane(bar('<b>An error ended this transaction.</b><span>PostgreSQL refuses every statement until you roll back. The 37 changed rows go back to what they were.</span>', btn('Roll back 37 rows', { c: 'main', k: '⌃⌘N' }), 'e'), txEd(['SELECT id, status, ⟪changed_at⟫ FROM orders', check[1]]), resBar('Results', '') + fail('42703', 'column "changed_at" does not exist', `<p>Hint from PostgreSQL: perhaps you meant to reference the column <span class="mono">orders.created_at</span>.</p><div class="r">${btn('Go to the error', { k: 'F2' })}</div>`), { stuck: 1, badge: 'aborted', bad: 1 }) }),
  'Dangerous statement': win({ side: txSide, status: txStatus('Nothing has run'), main: pane(strip(t1('orders by status'), t1('remove QA orders', { on: 1 }), t1('attempts for 8841')), `${tools({ name: 'prod-primary' })}${ed(wrongDelete)}<div class="res">${resBar('Results', '')}${mid('Run a statement to see rows here', 'Put the cursor in a statement. The bracket beside the line numbers shows what will run.')}</div>`, { over: veil(ask('Delete every row in orders?', 'production', `<div class="note"><b>No WHERE clause</b><span>The statement ends at the semicolon on line 2. Line 3 is not part of it.</span></div><pre>${sql('DELETE FROM orders;')}</pre>${facts([['Deletes', 'About <b>8.4M rows</b> in <span class="mono">public.orders</span>, estimated by the planner'], ['Source', 'prod-primary, as role <span class="mono">linh_rw</span>'], ['Afterwards', 'The transaction stays open until you commit or roll back']])}`, btn('Delete all 8.4M rows', { c: 'big' }) + safe('Do not run'))) }) }),
  'Quitting': win({ side: txSide, status: txStatus('Transaction open', '37 rows, all loaded', '9 ms'), main: txPane(openBar, txEd([check[0], check[1] + '‸']), txRows), over: veil(ask('One transaction is still open', '', `<p>Quitting ends it. Changes you have not committed are lost.</p><ul class="d-list">${[['release stuck orders', 'prod-primary', '37 rows, open for 2:10']].map(([a, b, c]) => `<li><b>${a}</b><span class="mid">${b}</span>${env('production')}<span class="end">${c}</span></li>`).join('')}</ul><p class="mid">To keep the change, go to the tab and commit it there.</p>`, `${btn('Go to the tab', { c: 'big' })}${btn('Roll back and quit', { c: 'big' })}<span class="grow"></span>${safe('Stay in Tandem')}`), 'win') }),
} };

/* ---- several statements ---- */
const ins = [['-- Dựng lại lỗi thu tiền hai lần trên staging', {}], ["INSERT INTO customers (id, full_name) VALUES (990001, 'Khách thử nghiệm');", {}], ["INSERT INTO orders (id, customer_id, status, total_vnd) VALUES (998841, 990001, 'capturing', 99000);", {}], ["INSERT INTO payments (order_id, status, provider, ⟪amount⟫) VALUES (998841, 'capturing', 'card_gateway', 99000);‸", { in: 1, cur: 1 }], ["INSERT INTO payment_attempts (payment_id, attempt_no, status) VALUES (999127, 1, 'timed_out');", {}], ["INSERT INTO payment_attempts (payment_id, attempt_no, status) VALUES (999127, 2, 'captured');", {}]];
const series = (rows, on) => `<ul class="d-series" aria-label="Results of this run">${rows.map(([t, s, time = '', c = ''], i) => `<li class="${i === on ? 'on' : ''}"><span class="dim">${i + 1}</span><span class="mono cut ${c === 'no' ? 'dim' : ''}">${t}</span><span class="sub ${c === 'e' ? 'bad' : ''}">${s}</span><span class="dim">${time}</span></li>`).join('')}</ul>`;
const names5 = ['INSERT INTO customers', 'INSERT INTO orders', 'INSERT INTO payments', 'INSERT INTO payment_attempts', 'INSERT INTO payment_attempts'];
const insErr = next => fail('42703', 'column "amount" of relation "payments" does not exist', `<p>${next}</p><div class="r">${btn('Go to the error', { c: 'main', k: 'F2' })}</div>`);
const allTabs = (n, o) => strip(t1('orders by status'), t1(n, { on: 1, ...o }), t1('attempts for 8841'));
const q3 = [['-- Mọi thứ về đơn 8841', {}], ['SELECT id, status, total_vnd, created_at FROM orders WHERE id = :order_id;', {}], ['SELECT id, status, provider_ref, amount_vnd, captured_at FROM payments WHERE order_id = :order_id;‸', { in: 1, cur: 1 }], ['SELECT * FROM payment_attempts WHERE payment_id IN (SELECT id FROM payments WHERE order_id = :order_id);', {}]];
const pays = [['9127', 'captured', 'cap_3QkV8841b', '99000', '2027-01-01 10:12:07+07'], ['9128', 'captured', 'cap_3QkV8841c', '99000', '2027-01-01 10:12:09+07']];
const payCols = [['id', 'int8', { num: 1, fk: 0 }], ['status', 'payment_status'], ['provider_ref', 'text'], ['amount_vnd', 'numeric', { num: 1 }], ['captured_at', 'timestamptz']];
const stagSide = side('staging-primary', treeOn('staging-primary'));
const runAll = { id: 'run-all', name: 'Several statements', states: {
  'Three results': win({ side: side('payments'), status: st('Connected', 'PostgreSQL 16.4', 'Replica, 4 s behind', '3 of 3 statements', '2 rows, all loaded', '31 ms'), main: pane(allTabs('order 8841'), `${tools()}${ed(q3)}${param('order_id', '8841', 'int8')}<div class="res">${resBar('Results', rowTools)}<div class="d-split">${series([['SELECT … FROM orders', '1 row', '11 ms'], ['SELECT … FROM payments', '2 rows', '8 ms'], ['SELECT … FROM payment_attempts', '3 rows', '12 ms']], 1)}<div class="scroll">${grid(payCols, pays)}</div></div></div>`) }),
  'One failed': win({ side: stagSide, status: st('Connected', 'PostgreSQL 16.4', '2 of 5 statements', '24 ms'), main: pane(allTabs('double capture on staging'), `${tools({ name: 'staging-primary', e: 'staging', commit: 'Automatic' })}${ed(ins)}<div class="res">${resBar('Results', '')}${bar('<b>Statement 3 of 5 failed.</b><span>1 and 2 are committed. 4 and 5 did not run.</span>', '', 'e')}<div class="d-split">${series([[names5[0], '1 row, committed', '9 ms'], [names5[1], '1 row, committed', '7 ms'], [names5[2], 'Failed, 42703', '8 ms', 'e'], [names5[3], 'Did not run', '', 'no'], [names5[4], 'Did not run', '', 'no']], 2)}<div class="d-main">${insErr('Correct it, then select statements 3 to 5 and run them. Running all five again would insert 1 and 2 twice.')}</div></div></div>`, { prod: 0 }) }),
  'One failed, manual commit': win({ side: stagSide, status: st('Connected', 'PostgreSQL 16.4', 'Transaction aborted', '2 of 5 statements', '24 ms'), main: pane(allTabs('double capture on staging', { badge: 'aborted', bad: 1 }), `${tools({ name: 'staging-primary', e: 'staging', stuck: 1 })}${bar('<b>Statement 3 of 5 failed.</b><span>1 and 2 are not committed. 4 and 5 did not run. PostgreSQL refuses everything until you roll back.</span>', btn('Roll back 2 rows', { c: 'main', k: '⌃⌘N' }), 'e')}${ed(ins)}<div class="res">${resBar('Results', '')}<div class="d-split">${series([[names5[0], '1 row, not committed', '9 ms'], [names5[1], '1 row, not committed', '7 ms'], [names5[2], 'Failed, 42703', '8 ms', 'e'], [names5[3], 'Did not run', '', 'no'], [names5[4], 'Did not run', '', 'no']], 2)}<div class="d-main">${insErr('Roll back, correct it, then run all five again.')}</div></div></div>`, { prod: 0 }) }),
} };

/* ---- export ---- */
const known = new Map(orders.map(o => [+o[0], o])), ids = Array.from({ length: 36 }, (_, i) => 8871 - i), money = [189000, 540000, 1275000, 320000, 86000, 2490000];
const secs = t => +t.slice(11, 13) * 3600 + +t.slice(14, 16) * 60 + +t.slice(17, 19), two = n => String(n).padStart(2, '0');
const allOrders = ids.map((id, i) => {
  const o = known.get(id), cust = String(4410 - (id * 37) % 900);
  if (o) return [String(id), o[1], o[2], cust, o[5], o[6]];
  const keys = [...known.keys()], lo = keys.find(n => n < id), hi = keys.findLast(n => n > id);
  const a = secs(known.get(lo)[1]), t = Math.round(a + (secs(known.get(hi)[1]) - a) * (id - lo) / (hi - lo));
  return [String(id), `2027-01-01 ${two(Math.floor(t / 3600))}:${two(Math.floor(t / 60) % 60)}:${two(t % 60)}+07`, ['paid', 'paid', 'refunded', 'paid', 'payment_failed'][i % 5], cust, String(money[i % 6]), i % 3 ? 'card_gateway' : 'qr_gateway'];
});
const allCols = [['id', 'int8', { num: 1 }], ['created_at', 'timestamptz'], ['status', 'order_status'], ['customer_id', 'int8', { num: 1, fk: 1 }], ['total_vnd', 'numeric', { num: 1 }], ['provider', 'text']];
const partly = rowTools.replace('<span class="dim">Filter and sort apply to loaded rows</span>', `<span class="dim">Filter and sort apply to loaded rows</span><span class="r" style="margin:0 6px 0 14px">500 rows, more available ${btn('Load more')}</span>`);
const expPane = (strip2 = '', over = '') => pane(strip(t1('orders', { on: 1 }), t1('orders by status'), t1('attempts for 8841')), `${tools()}${ed(['SELECT * FROM public.orders;‸'])}<div class="res">${resBar('Results', partly)}${strip2}<div class="scroll">${grid(allCols, allOrders)}</div></div>`, { over });
const radio = (rows, on) => `<ul class="modes">${rows.map(([n, d], i) => `<li class="${i === on ? 'on' : ''}"><span class="radio"></span><b>${n}</b><span class="mid">${d}</span></li>`).join('')}</ul>`;
const expStatus = (...a) => st('Connected', 'PostgreSQL 16.4', 'Replica, 4 s behind', '500 rows, more available', '96 ms', ...a);
const exportView = { id: 'export', name: 'Export', states: {
  'Choose': win({ status: expStatus(), main: expPane('', veil(ask('Export orders', '', `${radio([['Selection', 'Nothing is selected'], ['500 loaded rows', 'As sorted and filtered here, without hidden columns'], ['All rows', 'Runs the query again, without the row limit, straight to the file']], 2).replace('<li class="">', '<li class="off">')}
    <div class="rowf"><span>Format</span><span>${seg('CSV', 'CSV', 'JSON', 'Markdown')}</span></div>
    <div class="rowf"><span>For Excel</span><span class="r">${sw(1, 'For Excel')}<span class="mid">Without this, Excel garbles Vietnamese letters</span></span></div>
    <div class="rowf"><span>File</span><span class="r"><input class="field mono" aria-label="File name" value="orders-2027-01-01.csv">${btn('Downloads', { i: 'schema' })}</span></div>
    <p class="mid">UTF-8. NULL is written as nothing, empty text as <span class="mono">""</span>.</p>`, btn('Run again and export all rows', { c: 'main big' }) + btn('Do not export', { c: 'big', k: 'Esc' })))) }),
  'Writing': win({ status: expStatus('Exporting 412,000 rows so far'), main: expPane(prog + bar('<b>Exporting all rows, 412,000 so far.</b><span class="mid">61 MB. The file appears in Downloads when it is complete.</span>', btn('Cancel the export'))) }),
  'Failed': win({ status: expStatus(), main: expPane(bar('<b>The export stopped because the disk is full.</b><span>1,830,000 rows had been written. The unfinished file was removed.</span>', btn('Choose another folder') + btn('Export again') + close('Hide this message'), 'e')) }),
} };

/* ---- history ---- */
const hist = [
  ['day', 'Today'],
  ['10:47', "UPDATE orders SET status = 'payment_failed', updated_at = now() WHERE …", 'prod-primary', '96 ms', '37', 'outcome unknown', 'w'],
  ['10:44', 'SELECT * FROM public.orders', 'prod-replica', '96 ms', '500', 'more available'],
  ['10:41', "UPDATE orders SET status = 'payment_failed' WHERE status = 'capturing' …", 'staging-primary', '88 ms', '37', 'committed'],
  ['10:39', "DELETE FROM refunds WHERE note = 'QA'", 'staging-primary', '12 ms', '4', 'rolled back'],
  ['10:36', 'SELECT o.id, o.total FROM orders o', 'prod-replica', '6 ms', '', 'failed, 42703', 'e'],
  ['10:32', '-- Vì sao đơn 8841 bị trừ tiền hai lần?', 'prod-replica', '212 ms', '3', ''],
  ['10:31', '-- Đơn hàng kẹt ở "capturing", kèm lỗi thanh toán gần nhất', 'prod-replica', '184 ms', '34', ''],
  ['10:08', 'SELECT count(*) FROM payment_attempts', 'prod-replica', '8.2 s', '', 'cancelled'],
  ['09:58', '-- Đối soát hoàn tiền trong ngày', 'prod-replica', '341 ms', '18', ''],
  ['09:12', 'ALTER ROLE reporting PASSWORD [secret]', 'staging-primary', '5 ms', '', 'committed'],
  ['day', 'Yesterday'],
  ['18:20', 'SELECT pid, state, query FROM pg_stat_activity', 'prod-primary', '14 ms', '61', ''],
  ['17:55', '-- Đối soát hoàn tiền trong ngày', 'prod-replica', '388 ms', '22', ''],
  ['17:31', 'CREATE INDEX CONCURRENTLY idx_orders_status_created ON orders …', 'staging-primary', '41 s', '', 'done, no rollback'],
  ['16:02', 'SELECT * FROM payouts LIMIT 100', 'prod-replica', '3 ms', '', 'failed, 42501', 'e'],
  ['15:40', 'SELECT * FROM public.customers', 'prod-replica', '71 ms', '500', 'lost, app closed', 'w'],
];
const hit = s => s.replace(/(Đối soát)/g, '<mark>$1</mark>');
const histTable = (rows, on, f = String) => `<div class="scroll"><table class="d-table"><colgroup><col style="width:54px"><col><col style="width:114px"><col style="width:74px"><col style="width:66px"><col style="width:132px"></colgroup><thead><tr><th>Time</th><th>Statement</th><th>Source</th><th class="num">Duration</th><th class="num">Rows</th><th>Outcome</th></tr></thead><tbody>${rows.map((r, i) => r[0] === 'day' ? `<tr class="day"><td colspan="6">${r[1]}</td></tr>` : `<tr class="${i === on ? 'on' : ''}"><td class="dim">${r[0]}</td><td class="mono">${f(r[1].startsWith('--') ? `<span class="c">${r[1]}</span>` : sql(r[1]))}</td><td class="mid">${r[2]}</td><td class="num">${r[3]}</td><td class="num">${r[4]}</td><td class="${r[6] === 'e' ? 'bad' : r[6] === 'w' ? 'warn' : 'mid'}">${r[5]}</td></tr>`).join('')}</tbody></table></div>`;
const histTools = (q, outcome = 'Any outcome', n = '') => `<div class="d-tools"><span class="field d-search grow">${ic('search')}${q}</span><button class="btn">Any source ${ic('down')}</button><button class="btn">${outcome} ${ic('down')}</button><button class="btn">${ic('clock')}Any day ${ic('down')}</button><span class="sep"></span><button class="btn">Delete ${ic('down')}</button></div>${n}`;
const histPane = body => `<section class="pane">${strip(t1('release stuck orders'), t1('orders by status'), t1('History', { on: 1, icon: 'clock' }))}<div class="work">${body}</div></section>`;
const hits = [hist[0], hist[9], hist[11], hist[13], ['day', '30 December'], ['17:48', '-- Đối soát hoàn tiền trong ngày', 'prod-replica', '402 ms', '9', ''], ['17:02', '-- Đối soát hoàn tiền trong ngày', 'staging-primary', '55 ms', '2', '']];
const aside = (title, when, text, rows, acts) => `<aside class="d-aside"><div><b>${title}</b><p class="mid">${when}</p></div><pre class="codeb">${text}</pre>${facts(rows)}<div class="r" style="flex-wrap:wrap">${acts}</div></aside>`;
const unknownRun = aside('Outcome unknown', '10:47:31, prod-primary', sql(stuck.join('\n')), [['Rows', '37 may or may not have changed'], ['Ended by', 'Connection lost while committing'], ['Role', '<span class="mono">linh_rw</span>'], ['Ran for', '96 ms']], btn('Open a SELECT for the 37 rows', { c: 'main' }) + btn('Open in a new tab'));
const reconRun = aside('18 rows', '09:58:04, prod-replica', `${hit(sql('-- Đối soát hoàn tiền trong ngày'))}\n${sql("SELECT r.id, r.amount_vnd, p.provider\nFROM refunds r\nJOIN payments p ON p.id = r.payment_id\nWHERE r.created_at >= :from_day;")}`, [['Values', '<span class="mono">:from_day = 2027-01-01</span>'], ['Role', '<span class="mono">linh_ro</span>'], ['Ran for', '341 ms'], ['Rows', 'Not kept in history. Run again to see them.']], btn('Open in a new tab', { c: 'main' }) + btn('Save as a query'));
const noHist = side('', tree, [['release stuck orders', '10:47'], ['orders', '10:44'], ['release stuck orders', '10:41'], ['delete QA refunds', '10:39']]);
const history = { id: 'history', name: 'History', states: {
  'All runs': win({ side: noHist, status: st('2,318 entries', 'Kept for 90 days, on this Mac only'), main: histPane(`${histTools('Search statements. Accents are optional')}<div class="d-split"><div class="d-main">${histTable(hist, 1)}</div>${unknownRun}</div>`) }),
  'Search': win({ side: noHist, status: st('4 of 2,318 entries', '12 ms'), main: histPane(`${histTools(`<b>doi soat${caret}</b><span class="grow"></span>${close('Clear the search')}`)}<div class="d-split"><div class="d-main">${histTable(hits, 1, hit)}</div>${reconRun}</div>`) }),
  'Delete': win({ side: noHist, status: st('2,318 entries', 'Kept for 90 days, on this Mac only'), main: histPane(`${histTools('Search statements. Accents are optional')}<div class="d-split"><div class="d-main">${histTable(hist, 1)}</div>${unknownRun}</div>${menu([['Delete this entry', k('⌫')], ['Delete all of today', '10 entries'], ['Delete all history…', '2,318 entries']], 'right:12px;top:82px;width:276px', { foot: 'Only the list on this Mac. What ran in the database stays done.' })}`) }),
} };

/* ---- settings ---- */
const navs = ['General', 'Results and files', 'Shortcuts', 'Diagnostics'];
const setPane = (on, body, c = '') => `<section class="pane">${strip(t1('orders by status'), t1('attempts for 8841'), t1('Settings', { on: 1, icon: '' }))}<div class="work"><div class="d-split"><ul class="d-nav" aria-label="Settings">${navs.map(n => `<li class="${n === on ? 'on' : ''}">${n}</li>`).join('')}</ul><div class="d-page ${c}">${body}</div></div></div></section>`;
const set = rows => `<ul class="d-set">${rows.map(([n, d, ctl]) => `<li><b>${n}</b><p>${d}</p>${ctl}</li>`).join('')}</ul>`;
const num = (v, l, w = 96) => `<input class="field mono num" aria-label="${l}" value="${v}" style="width:${w}px">`;
const keys = [
  ['Everywhere'], ['Search tables, tabs and commands', '⌘K', '⌘⇧A'], ['Search without commands', '⌘P', '⌘P'], ['History', '⌘E', '⌘E'], ['Settings', '⌘,', '⌘,'],
  ['In a tab'], ['New tab', '⌘T', '⌘T'], ['Reopen the last closed tab', '⌘⇧T', '⌘⇧T'], ['List all tabs', '⌘3', '⌘3'], ['Rename the tab', '⇧F6', '⇧F6'], ['Run the bracketed statement', '⌘↩', '⌘↩'], ['Run all statements', '⌘⇧↩', '⌘⇧↩'], ['Cancel the run', '⌘.', '⌘F2'], ['Explain', '⌘⇧E', '⌘⇧E'], ['Object details', '⌘B', '⌘B'], ['Replace', '⌥⌘F', '⌘R'],
  ['Never differ between keymaps, so that habit cannot commit'], ['Commit', '⌃⌘K', '⌃⌘K'], ['Roll back', '⌃⌘N', '⌃⌘N'],
  ['In results'], ['Look at the value', 'Space', 'Space'], ['Look at the row', '⇧Space', '⇧Space'], ['Copy as…', '⌘⇧C', '⌘⇧C'], ['Export', '⌘⇧S', '⌘⇧S'],
];
const shortcuts = `<div><h2>Shortcuts</h2><p class="mid" style="margin-top:4px">Both keymaps are fixed. Every command is also in the search box, by the name shown here.</p></div><div class="r">${seg('Tandem', 'Tandem', 'DataGrip-compatible')}<span class="field d-search grow">${ic('search')}Find a command, or press its keys</span></div>
  <div class="d-frame"><table class="d-table"><colgroup><col><col style="width:170px"><col style="width:190px"></colgroup><thead><tr><th>Command</th><th>Tandem</th><th>DataGrip-compatible</th></tr></thead><tbody>${keys.map(r => r.length === 1 ? `<tr class="day"><td colspan="3">${r[0]}</td></tr>` : `<tr><td>${r[0]}</td><td>${k(r[1])}</td><td>${r[1] === r[2] ? `<kbd class="dim">${r[2]}</kbd>` : k(r[2])}</td></tr>`).join('')}</tbody></table></div>`;
const diag = `Tandem 0.1.0 (build 214), macOS 26.2, Apple silicon
Settings: theme system, density regular, keymap Tandem, rows at a time 500,
          memory 512 MB, time zone local (UTC+7)
Sources:  4 PostgreSQL (16.4, 16.4, 16.4, 17.2), 1 read-only for me
Sessions: 3 open, limit 10
Storage:  tabs 12, history 2,318, file 18 MB, last save ok

Last errors
  01-01 10:47  commit_unknown  connection closed during commit
  01-01 10:36  42703           undefined_column
  12-31 16:02  42501           insufficient_privilege

Timings, last 24 h (median / slowest)
  key to paint      4 ms / 11 ms
  first rows       38 ms / 1,204 ms
  history search   16 ms / 72 ms`;
const sets = `<div><h2>General</h2><p class="mid" style="margin-top:4px">Changes apply at once.</p></div>${set([
  ['Theme', 'Follows macOS unless you choose one.', seg('System', 'System', 'Light', 'Dark')],
  ['Density', 'Height of a row: 24, 28 or 32 px.', seg('Regular', 'Compact', 'Regular', 'Roomy')],
  ['Font size', 'Editor and results.', `<button class="btn">12.5 px ${ic('down')}</button>`],
  ['Times', 'For <span class="mono">timestamptz</span> values, history and every other time in the app. The <span class="mono">TimeZone</span> of your sessions stays as it is.', seg('This computer, UTC+7', 'UTC', 'This computer, UTC+7')],
])}<div><h2 style="margin-bottom:8px">Preview</h2><div class="d-frame">${ed(["SELECT id, full_name, created_at, last_error FROM stuck_orders;"])}<div style="border-top:1px solid var(--line-strong)">${grid([['id', 'int8', { num: 1 }], ['full_name', 'text'], ['created_at', 'timestamptz'], ['last_error', 'text']], [orders[10], orders[11], orders[13]].map(r => [r[0], r[3], r[1], r[7]]))}</div></div></div>`;
const running = `<h2>Results and history</h2>${set([
  ['Rows at a time', 'A run stops here, and Load more brings as many again. A tab can have its own number, up to 1,000,000.', num('500', 'Rows at a time')],
  ['Memory for results', 'The result you looked at longest ago goes first. Pinned results stay.', `<span class="r" style="grid-column:2;grid-row:1/3">${num('512', 'Memory for results in MB')}<span class="dim">MB</span></span>`],
  ['Keep history for', 'Every run with its text, never its rows.', `<span class="r" style="grid-column:2;grid-row:1/3">${num('90', 'Days of history')}<span class="dim">days</span></span>`]])}
  <h2>Files</h2>${set([['Tabs and history', '<span class="mono">~/Library/Application Support/Tandem</span>', btn('Show in Finder')], ['Password file', '<span class="mono">~/.pgpass</span>, 2 entries', btn('Choose another file')], ['Service file', '<span class="mono">~/.pg_service.conf</span>, 1 entry', btn('Choose another file')]])}`;
const settings = { id: 'settings', name: 'Settings', states: {
  'General': win({ side: side(''), main: setPane('General', sets), status: st('Settings are saved') }),
  'Results and files': win({ side: side(''), main: setPane('Results and files', running), status: st('Settings are saved') }),
  'Shortcuts': win({ side: side(''), main: setPane('Shortcuts', shortcuts, 'wide'), status: st('Settings are saved') }),
  'Diagnostics': win({ side: side(''), main: setPane('Diagnostics', `<div><h2>Diagnostics</h2><p class="mid" style="margin-top:4px">For a bug report. This is exactly what gets copied. It contains no statement, no value, no host and no user name, and Tandem never sends it anywhere.</p></div><pre class="codeb">${esc(diag)}</pre><div class="r">${btn('Copy diagnostics', { c: 'main big' })}</div>`), status: st('Settings are saved') }),
} };

/* ---- state sheets ---- */
const T = (id, name, body, c = '') => tile(name, body, id, c);
const group = (title, h, ...t) => `<div><h2>${title}</h2><div class="tiles d-tiles" style="--h:${h}px">${t.join('')}</div></div>`;
const sheet = (id, name, title, sub, ...g) => ({ id, name, sheet: 1, states: { Default: `<div><h1>${title}</h1><p class="mid">${sub}</p></div>${g.join('')}` } });
const acts = (...b) => `<div class="r" style="flex-wrap:wrap">${b.join('')}</div>`;
const err = (code, msg, plain, ...b) => fail(code, msg, `<p>${plain}</p>${b.length ? acts(...b) : ''}`);
const withPop = (h, list, left = -20, w = 290) => h.replace('class="ed"', 'class="ed" style="overflow:visible;z-index:3"').replace(caret, `<span class="caret h"><div class="pop" style="left:${left}px;top:calc(100% + 3px);width:${w}px">${list}</div></span>`);
const opts = (rows, foot = '') => `<ul>${rows.map(([a, b, on]) => `<li class="${on ? 'on' : ''}"><span class="mono">${a}</span><span class="end">${b}</span></li>`).join('')}</ul>${foot ? `<div class="d-foot">${foot}</div>` : ''}`;
const miniTree = (rows, on, extra = '') => `<div class="d-side">${extra}<ul class="tree">${rows.map(r => li(r, on, r[6] || '')).join('')}</ul></div>`;
const filterBox = t => `<div style="padding:2px 12px 6px"><span class="field d-search">${ic('search')}<b>${t}${caret}</b><span class="grow"></span>${close('Clear the filter')}</span></div>`;

/* sources and schema */
const fr = (label, v, what, todo, extra = '') => `<div class="rowf d-top"><span>${label}</span><span>${v}<span class="d-msg" role="alert"><b>${what}</b>${todo}</span>${extra}</span></div>`;
const inp = (v, l, c = '') => `<input class="field mono ${c}" aria-label="${l}" ${c.includes('wrong') ? 'aria-invalid="true"' : ''} value="${v}">`;
const host = (h, p, bad) => `<span class="r">${inp(h, 'Host', bad === 'h' ? 'd-wrong' : '')}<input class="field mono ${bad === 'p' ? 'd-wrong' : ''}" aria-label="Port" value="${p}" style="width:60px;flex:none"></span>`;
// What the server itself said, in its own words.
const itsWords = t => `<span class="mono dim sm" style="display:block;margin-top:6px">${t}</span>`;
const fm = h => `<div class="d-form">${h}</div>`;
const plainRow = (l, h) => `<div class="rowf"><span>${l}</span><span>${h}</span></div>`;
const tlsBtn = (bad = '') => `<button class="btn ${bad}" ${bad ? 'style="border-color:var(--error)"' : ''}>Verify certificate and host ${ic('down')}</button>`;
// The field for a group, and the names that exist. Typing one that does not exist makes it.
const combo = (v, focus) => `<span class="d-combo"><input class="field ${focus ? 'focus' : ''}" aria-label="Group" role="combobox" aria-expanded="${!!focus}" placeholder="None" value="${v}">${ic('down')}</span>`;
const groupList = (typed, on, style, was = '') => `<div class="pop" role="listbox" style="${style}"><ul>${(typed ? [[`New group “${typed}”`, '']] : [['No group', ''], ['prod', '3 sources'], ['test', '2 sources']]).map(([n, c], i) => `<li role="option" class="${i === on ? 'on' : ''}"><span class="t-n" style="width:14px">${n === was ? ic('ok') : typed ? ic('plus') : ''}</span><span class="cut">${n}</span>${c ? `<span class="end">${c}</span>` : ''}</li>`).join('')}</ul></div>`;
// Every place that lists sources has them in the same order: those without a group, then the groups by name.
const grouped = [['checkout_dev', 'local'], ['reports_local', 'local'], 'prod', ['prod-replica', 'production'], ['prod-primary', 'production'], ['billing-replica', 'production'], 'test', ['staging-primary', 'staging'], ['refund-rehearsal', 'production']];
const srcMenu = (rows, on, style) => `<div class="pop" role="menu" style="${style}"><ul>${rows.map(r => typeof r === 'string' ? `<li class="d-head t-ghead" role="presentation"><b>${r}</b></li>` : `<li role="menuitemradio" class="${r[0] === on ? 'on' : ''}"><span class="t-n" style="width:14px">${r[0] === 'prod-replica' ? ic('ok') : ''}</span>${ic('db')}<span class="cut">${r[0]}</span><span class="end">${env(r[1])}</span></li>`).join('')}</ul><div class="d-foot">Runs nothing. The rows of prod-replica go.</div></div>`;
const srcSheet = sheet('source-states', 'Sources', 'Sources', 'Each tile is the real component at its real size. Ids are those in FEATURES.md.',
  group('When a test fails, the message sits at the field that caused it', 214,
    T('SRC-1', 'Unknown host', fm(fr('Host and port', host('replca-2.db.example.com', '5432', 'h'), 'No server has this name.', 'Check the spelling. If it is known only inside your network, connect to the VPN first.') + plainRow('Database', inp('billing', 'Database')))),
    T('SRC-1', 'Closed port', fm(fr('Host and port', host('replica-2.db.example.com', '5433', 'p'), 'The server refused the connection on port 5433.', 'The host is right. Check the port, PostgreSQL usually listens on 5432.') + plainRow('Database', inp('billing', 'Database')))),
    T('SRC-1', 'Untrusted certificate', fm(plainRow('Host and port', host('replica-2.db.example.com', '5432')) + fr('TLS', tlsBtn('d-wrong'), 'This Mac does not trust the server’s certificate.', 'It was issued by “Database Internal CA”. Choose the certificate file of that authority. Your password was not sent.', `<span class="r" style="margin-top:8px">${btn('Choose the certificate file')}</span>`))),
    T('SRC-1', 'Unknown database', fm(plainRow('Host and port', host('replica-2.db.example.com', '5432')) + fr('Database', inp('biling', 'Database', 'd-wrong'), 'There is no database “biling” on this server.', 'Check the spelling. Upper and lower case count.', itsWords('3D000: database "biling" does not exist')))),
    T('SRC-1', 'No free slot', fm(fr('Host and port', host('replica-2.db.example.com', '5432', 'h'), 'The server has no free connection.', 'Host and port are right. Test again in a moment, or close connections you no longer need.', itsWords('53300: sorry, too many clients already')))),
    T('SRC-1', 'Saved with fields missing', fm(fr('Label', inp('', 'Label', 'd-wrong focus'), 'Give it a label.', 'The sidebar and the tabs call the source by it.') + fr('Environment', seg('', 'Local', 'Development', 'Staging', 'Production').replace('class="seg', 'class="d-wrong seg'), 'Choose what this source is.', 'Production carries a colour and the word everywhere.'))),
    T('SRC-1', 'URL pasted with a password', fm(plainRow('Paste a URL', `<span class="field mono"><span class="cut">postgres://linh_ro:••••@replica-2.db.example.com…</span></span>`) + `<div class="rowf d-top"><span></span><span class="d-msg q" style="margin:0"><b>The form below is filled.</b> The password goes to the keychain when you save, and is not kept in the URL.</span></div>` + plainRow('Host and port', host('replica-2.db.example.com', '5432'))))),
  group('Changing and removing a source', 306,
    T('SRC-2', 'Menu of a source', miniTree([['', 'right', 'db', 'prod-replica', 1], ['', 'right', 'db', 'prod-primary', 1], ['', 'down', 'db', 'staging-primary', 0], ['d1', 'right', 'schema', 'public', 0, '41']], 'staging-primary') + menu([['New tab here', k('⌘T')], ['Read the schema again', '12 min ago'], '-', ['Edit…'], ['Copy…'], ['Group…', k('⌘G')], [`${tick(0)}Read-only for me`], ['Close 2 idle sessions'], '-', ['Remove…', k('⌫')]], 'left:108px;top:72px;width:256px')),
    T('SRC-2', 'Question before removing', ask('Remove staging-primary?', 'staging', `<div class="note"><b>Open transaction</b><span>“release stuck orders” changed 37 rows that are not committed. They are rolled back.</span></div>${facts([['2 open tabs', 'Keep their text and ask for another source'], ['3 saved queries', 'Stay, and ask when you open them'], ['Its password', 'Is deleted from the keychain']])}`, btn('Roll back and remove', { c: 'big' }) + safe('Keep the source'))),
    T('SRC-2', 'Tab whose source is gone', `<div class="tools"><button class="btn focus">${ic('db')}Choose a source ${ic('down')}</button><span class="sep"></span>${off(btn('Run', { c: 'main', k: '⌘↩' }))}</div>${ed(["SELECT * FROM feature_flags", "WHERE name LIKE 'capture%';"])}<div class="res">${mid('Source removed. Choose another.', 'The text is unchanged. Nothing runs until you choose.')}</div>`),
    T('SRC-2', 'Removing, nothing is open there', ask('Remove staging-primary?', 'staging', `${facts([['2 open tabs', 'Keep their text and ask for another source'], ['1 running statement', '“feature flags” is cancelled'], ['Its password', 'Is deleted from the keychain']])}`, btn('Remove the source', { c: 'big' }) + safe('Keep the source'))),
    T('SRC-2', 'Removing, while the keychain is asked', miniTree([['', 'right', 'db', 'prod-replica', 1], ['', 'right', 'db', 'prod-primary', 1], ['', 'right', 'db', 'staging-primary', 0, 'removing'], ['', 'right', 'db', 'checkout_dev', 0]], 'staging-primary').replace(`${ic('right')}${ic('db')}<span class="cut ">staging-primary`, `${ic('right')}<i class="t-ring"></i><span class="cut ">staging-primary`) + '<div class="d-foot2">macOS may ask you now whether Tandem may use its password. Nothing runs on this source meanwhile. The rest of Tandem goes on.</div>'),
    T('SRC-2', 'The keychain keeps the password', ask('staging-primary was not removed', 'staging', `<div class="note"><b>Keychain refused</b><span>macOS did not let Tandem delete the password. Nothing was removed, and the source works as before.</span></div>${facts([['If you still remove it', 'The password of linh_rw stays in the keychain'], ['Delete it by hand', 'In Keychain Access, entry “Tandem”'], ['Its account', `<span class="mono">3f…c9/source_7</span>`]])}`, btn('Try again', { c: 'big' }) + btn('Remove all but the password', { c: 'big' }) + safe('Keep it'))),
    T('SRC-2', 'The keychain cannot be looked into', ask('checkout_dev was not removed', 'local', `<div class="note"><b>Keychain refused</b><span>macOS did not let Tandem look whether it still has a password of this source. Tandem knows of none. Nothing was removed, and the source works as before.</span></div>`, btn('Try again', { c: 'big' }) + btn('Remove the source', { c: 'big' }) + safe('Keep it'))),
    T('SRC-2', 'The disk is full', ask('staging-primary was not removed', 'staging', `<div class="note"><b>Not saved</b><span>The disk is full. The source is still there, but its password is deleted already. Tandem asks for it when it needs it.</span></div>`, btn('Try again', { c: 'big' }) + safe('Keep it'))),
    T('SRC-2', 'Removed, its password stayed', `${bar(`<b>staging-primary is removed.</b><span>Its password is still in the keychain. Delete it in Keychain Access: entry “Tandem”, account <span class="mono">3f…c9/source_7</span>.</span>`, btn('Copy the account') + close('Hide this message'))}<div class="tools"><button class="btn">${ic('db')}Choose a source ${ic('down')}</button><span class="sep"></span>${off(btn('Run', { c: 'main', k: '⌘↩' }))}</div>${ed(["SELECT * FROM feature_flags", "WHERE name LIKE 'capture%';"])}<div class="res">${mid('Source removed. Choose another.', 'The text is unchanged. Nothing runs until you choose.')}</div>`),
    T('SRC-2', 'Changed while tabs are connected', `${bar('<b>Saved.</b><span>2 tabs still have a connection from before. Their next run opens a new one by itself.</span>', btn('Close both connections') + close('Hide this message'))}${fm(plainRow('Label', inp('staging-primary', 'Label')) + plainRow('Host and port', host('staging-2.db.example.com', '5432')) + plainRow('Database', inp('checkout', 'Database')) + plainRow('Your role', inp('linh_rw', 'Your role')))}`),
    T('SRC-2', 'A copy', fm(plainRow('Label', inp('staging-primary copy', 'Label', 'focus')) + plainRow('Host and port', host('staging-1.db.example.com', '5432')) + plainRow('Database', inp('checkout', 'Database')) + plainRow('Your role', inp('linh_rw', 'Your role')) + `<div class="rowf d-top"><span>Password</span><span><input class="field mono" aria-label="Password" placeholder="~/.pgpass is used if empty"><span class="d-msg">A copy starts without a password, so that none goes to another server by mistake.</span></span></div>` + `<div class="r">${btn('Save source', { c: 'main big' })}${btn('Test connection', { c: 'big' })}</div>`))),
  group('The stored password, while a source is changed', 336,
    ...[
      ['Nothing is changed', {}, pwField(STORED), 0, '<p class="mid">Nothing is changed yet.</p>'],
      ['Held only until you quit', {}, pwField(HELD), 0, '<p class="mid">Nothing is changed yet.</p>'],
      ['Forget the password, pressed', {}, pwField({ msg: `<span class="d-msg q" role="status"><b>Saving forgets the stored password.</b> Then Tandem looks in ~/.pgpass, and asks when you use the source.</span><span class="r" style="margin-top:8px">${btn('Keep the password')}</span>` })],
      ['Another host or port', { h: 'replica-3.db.example.com' }, pwField({ msg: notHere() })],
      ['Another role', { role: 'linh_rw' }, pwField({ msg: notHere('Tandem does not send it for another role.') })],
      ['Tested without typing one', { h: 'replica-3.db.example.com' }, pwField({ c: 'd-wrong focus', msg: `<span class="d-msg" role="alert"><b>PostgreSQL did not let linh_ro in.</b>Type the password for this server. The stored one was not sent: it was for ${WAS}.</span>` }), 'Test again',
        `<ul class="checks"><li><span class="bad">${ic('x')}</span><span>Login refused. You can save the source anyway, then Tandem asks when you use it.</span></li></ul>`],
      ['Saved without typing one', { h: 'replica-3.db.example.com', top: bar('<b>Saved.</b><span>Tandem has no password for billing-replica now. It asks when you use the source.</span>', close('Hide this message')) }, pwField()],
      ['Saved, but not on the disk', { role: 'linh_rw' }, pwField(STORED), 0, '<p class="d-msg w" role="alert" style="margin:0"><b>The source could not be written to the disk.</b>It works like this until you quit. Check that the disk has room, then save again.</p>'],
      ['Saved, its old password stayed', { h: 'replica-3.db.example.com', top: bar('<b>Saved.</b><span>The old password is still in the keychain. Tandem does not use it. Delete it in Keychain Access: entry “Tandem”, account <span class="mono nowrap">3f…c9/source_6</span>.</span>', btn('Copy the account') + close('Hide this message')) }, pwField()],
    ].map(([name, { h = 'replica-2.db.example.com', role = 'linh_ro', top = '' }, pw, test, foot = '']) => T('SRC-2', name, top + fm(plainRow('Host and port', host(h, '5432')) + plainRow('Your role', inp(role, 'Your role')) + pw
      + `<div class="r">${(foot.includes('Nothing') || top ? off : String)(btn('Save changes', { c: 'main big' }))}${btn(test || 'Test connection', { c: 'big' })}</div>${foot}`)))),
  group('Closing or quitting while a form is not saved', 168,
    T('SRC-2', 'Closing, changes to a source', notSaved('Close “billing-replica”?', 'Your changes are not saved and are lost. The source stays as it was.')),
    T('SRC-2', 'Quitting, changes to a source', notSaved('Your changes to “billing-replica” are not saved', 'If you quit now, they are lost. The source stays as it was.', 'Quit')),
    T('SRC-2', 'Quitting, several forms', notSaved('2 forms are not saved', 'If you quit now, what you typed in “New source” and “billing-replica” is lost.', 'Quit'))),
  group('Sources in groups with names you choose', 350,
    T('SRC-8', 'Choosing a group in the form', fm(plainRow('Label', inp('refund-rehearsal', 'Label')) + `<div class="rowf"><span>Group</span><span class="d-rel">${combo('', 1)}${groupList('', 2, 'left:0;right:0;top:30px')}</span></div>`)),
    T('SRC-8', 'Typing a new name', fm(plainRow('Label', inp('refund-rehearsal', 'Label')) + `<div class="rowf"><span>Group</span><span class="d-rel">${combo('kho hàng', 1)}${groupList('kho hàng', 0, 'left:0;right:0;top:30px')}</span></div>`) + '<div style="flex:1"></div><div class="d-foot2">The group is made when you save the source.</div>'),
    T('SRC-8', 'In the form, chosen', fm(plainRow('Label', inp('refund-rehearsal', 'Label')) + `<div class="rowf"><span>Group</span><span class="d-rel">${combo('test')}</span></div><div class="rowf"><span>Environment</span><span>${seg('Production', 'Local', 'Development', 'Staging', 'Production')}</span></div>`) + '<div style="flex:1"></div><div class="d-foot2">A group only sorts the list. The environment decides what Tandem asks before it runs.</div>'),
    T('SRC-8', 'The list of sources above a tab', `<div class="tools"><button class="btn focus" aria-expanded="true">${ic('db')}prod-replica ${env('production')} ${ic('down')}</button><span class="sep"></span>${btn('Run', { c: 'main', k: '⌘↩' })}</div>${ed(['SELECT status, count(*) FROM orders', 'GROUP BY status;'])}<div class="res"></div>${srcMenu(grouped, 'staging-primary', 'left:10px;top:33px;width:300px')}`)),
  group('A password Tandem does not have is asked for when the source is used', 300,
    T('SRC-2', 'Asked, when you press Run', askPw()),
    T('SRC-2', 'Asked, when you open its schema', askPw({ go: 'Connect and read the schema' })),
    T('SRC-2', 'Refused', askPw({ wrong: 1, msg: `<span class="d-msg" role="alert"><b>PostgreSQL refused this password for linh_rw.</b>Type it again. If the role is wrong, change it in the source settings.</span><span style="display:block;margin-top:6px">${btn('Open the source settings')}</span>` })),
    T('SRC-2', 'The keychain does not give it', askPw({ why: '<b>macOS did not let Tandem use the keychain,</b> where this password is. Type it here, or ask the keychain again.', on: 'Until you quit', more: `<div>${btn('Ask the keychain again')}</div>` })),
    T('SRC-2', 'Typed, but the keychain did not take it', `${bar('<b>Connected, but the password was not stored.</b><span>macOS did not let Tandem use the keychain. Tandem keeps it until you quit.</span>', btn('Store in the keychain again') + close('Hide this message'), 'w')}<div class="tools">${source('prod-primary', 'production')}${btn('Run', { c: 'main', k: '⌘↩' })}</div>${ed(['SELECT id, status FROM orders', 'WHERE id = 8841;'])}`),
    T('SRC-2', 'You did not connect', `<div class="tools">${source('prod-primary', 'production')}${btn('Run', { c: 'main', k: '⌘↩' })}</div>${ed(['SELECT id, status FROM orders', 'WHERE id = 8841;'])}<div class="res">${mid('Not connected', 'prod-primary needs a password. The statement was not sent.', btn('Enter the password'))}</div>`),
    T('SRC-2', 'A second tab needs the same password', `<div class="tools">${source('prod-primary', 'production')}${off(btn('Run', { c: 'main' }))}${btn('Cancel', { c: 'bare', k: '⌘.' })}</div>${ed(['SELECT count(*) FROM payments;'])}<div class="res">${prog}${mid('Waiting for the password of prod-primary', 'The question is in “check order 8841”. This runs as soon as you have answered it.', btn('Go to the question'))}</div>`)),
  group('Sources in your list that this version cannot use', 300,
    T('SRC-2', 'In the sidebar', miniTree([['', 'right', 'db', 'prod-replica', 1], ['', 'right', 'db', 'prod-primary', 1], ['', 'right', 'db', 'staging-primary', 0]], '').replace('</ul>', `<li class="on"><span style="width:14px;flex:none"></span><span class="warn r">${ic('warn')}</span><span class="cut">2 sources cannot be used</span></li></ul>`)),
    T('SRC-2', 'What one can do', ask('2 sources cannot be used', '', `<p>This version does not understand how they connect. Most likely a newer Tandem saved them. Nothing in them was changed, and they work again once you install the newest version.</p><ul class="d-list">${[['reports-archive', 'production'], ['loyalty-dev', 'development']].map(([n, e]) => `<li>${ic('db')}<b>${n}</b>${env(e)}<span class="end">${btn('Remove…')}</span></li>`).join('')}</ul>`, safe('Close'))),
    T('SRC-2', 'Removing one of them', ask('Remove reports-archive?', 'production', `<p>A newer Tandem will not have it any more either.</p>${facts([['1 open tab', 'Keeps its text and asks for another source'], ['Its password', 'Is deleted from the keychain']])}`, btn('Remove the source', { c: 'big' }) + safe('Keep the source'))),
    T('SRC-2', 'A tab on one of them', `<div class="tools"><button class="btn focus">${ic('db')}Choose a source ${ic('down')}</button><span class="sep"></span>${off(btn('Run', { c: 'main', k: '⌘↩' }))}</div>${ed(['SELECT * FROM monthly_totals;'])}<div class="res">${mid('This version cannot use reports-archive', 'The text is unchanged. Choose another source, or install the newest Tandem.')}</div>`)),
  group('Sessions, environments and replicas', 262,
    T('SRC-3', 'New session, settings lost', `${bar('<b>This is a new session.</b><span>The old one was lost while the Mac slept, and with it:</span>', close('Hide this message'), 'w')}<div class="d-txt" style="border-bottom:1px solid var(--line);flex:none">${sql("SET search_path = billing;\nCREATE TEMP TABLE stuck AS …")}</div><div class="d-err"><div class="note e"><b>42P01</b><span>relation "stuck" does not exist</span></div>${acts(btn('Put both statements in this tab'))}</div>`),
    T('SRC-3', 'Lost during a transaction', mid('Your transaction was lost with the connection', 'PostgreSQL rolled it back, so the 37 rows are as they were. The statement you just started was not sent.', btn('Connect again'))),
    T('SRC-3', 'Session limit reached', ask('10 of 10 sessions are in use', '', `<p>That is the limit for prod-replica, which you can change in its settings. Three are idle:</p><ul class="d-list">${[['refunds today', '8 min'], ['failed captures', '6 min'], ['customers', '4 min']].map(([a, b]) => `<li>${a}<span class="end">idle for ${b}</span></li>`).join('')}</ul>`, btn('Close 3 and run', { c: 'main big' }) + btn('Do not run', { c: 'big', k: 'Esc' }))),
    T('SRC-4', 'Write refused by “Read-only for me”', fail('Refused', 'prod-primary is read-only for you.', `<pre>${sql("UPDATE orders SET status = 'paid'\nWHERE id = 8841;")}</pre><p>Nothing was sent. You turned this on in the settings of the source, and you can turn it off there.</p>${acts(btn('Open the source settings'))}`)),
    T('SRC-4', 'Label chosen from the name', fm(plainRow('Label', inp('prod-billing', 'Label')) + `<div class="rowf d-top"><span>Environment</span><span>${seg('Production', 'Local', 'Development', 'Staging', 'Production')}<span class="d-msg q"><b>Production, because the label contains “prod”.</b> Changes wait for Commit, and its tabs carry the edge and the word. Choose another if this is wrong.</span></span></div>`)),
    T('SRC-5', 'Delay of a replica in the status bar', `<div class="d-strips">${[['Checked every 30 s while a tab is visible', 'Replica, 4 s behind'], ['Above 30 s, the results bar says it too', '<span class="warn">Replica, 94 s behind</span>'], ['Without the privilege to ask', 'Replica, delay unknown']].map(([a, b]) => `<div><p>${a}</p><div class="status"><span>Connected</span><span>PostgreSQL 16.4</span><span>${b}</span></div></div>`).join('')}</div>`)));

/* editor, library */
const findEd = (() => { let n = 0; return ed([["SELECT id, status FROM orders", { in: 1 }], ["WHERE status = 'capturing'", { in: 1 }], ["   OR previous_status = 'capturing'", { in: 1 }], ["ORDER BY status = 'capturing' DESC, id;", { in: 1 }]]).replace(/capturing/g, m => `<mark${++n === 2 ? ' class="now"' : ''}>${m}</mark>`); })();
const q2 = ['SELECT id, status, provider_ref', 'FROM payments', 'WHERE order_id = :order_id;‸'];
const savedRows = names => names.map(n => `<li>${ic('save')}<span class="cut">${n}</span></li>`).join('');
const edSheet = sheet('editor-states', 'Editor, library', 'Editor and library', 'Completion, values and errors stay beside the text they are about.',
  group('Editor', 258,
    T('EDIT-1', 'Find and replace', `<div class="strip"><span class="field" style="width:300px"><span class="mono">capturing${caret}</span><span class="grow"></span><span class="dim">2 of 3</span></span>${btn(ic('up'), { c: 'bare icon' })}${btn(ic('down'), { c: 'bare icon' })}${btn('Match case', { c: 'bare' })}${btn('Regular expression', { c: 'bare' })}<span class="grow"></span>${close('Close, Esc')}</div><div class="strip"><span class="field mono" style="width:300px">payment_failed</span>${btn('Replace this one')}${btn('Replace all 3')}</div>${findEd}${low('<span class="mid">Only in this tab. Replacing all is one undo step.</span>')}`, 'w2'),
    T('EDIT-2', 'Completion while the schema loads', withPop(ed(['SELECT id, failed_at', 'f‸']), opts([['FROM', 'keyword', 1], ['FULL JOIN', 'keyword'], ['FETCH FIRST', 'keyword'], ['failed_at', 'word in this tab']], 'Reading the schema. Tables and columns come next.'), -8, 300)),
    T('EDIT-2', 'Join condition from a foreign key', withPop(ed(['SELECT o.id, p.status FROM orders o', 'JOIN payments p ON ‸']), opts([['p.order_id = o.id', 'foreign key', 1], ['p.', 'payments'], ['o.', 'orders']]), -150, 300)),
    T('EDIT-4', 'Value missing', `${ed(q2)}${param('order_id', '', 'int8', { c: 'd-wrong focus', w: 150, msg: '<span class="d-msg" role="alert"><b>Enter a value, or use NULL.</b>Nothing was run.</span>' })}<div class="res">${mid('Run a statement to see rows here', '')}</div>`),
    T('EDIT-4', 'Wrong type', `${ed(["SELECT count(*) FROM orders", 'WHERE created_at >= :since;‸'])}${param('since', 'hôm nay', 'timestamptz', { c: 'd-wrong', w: 190, msg: '<span class="d-msg" role="alert"><b>“hôm nay” is not a timestamptz.</b>Write it like 2027-01-01 10:00:00+07. Nothing was run.</span>' })}<div class="res">${mid('Run a statement to see rows here', '')}</div>`),
    T('EDIT-4', 'NULL is not empty text', `${ed(['UPDATE refunds', 'SET reason = :reason, note = :note', 'WHERE id = 5113;‸'])}${param('reason', '', 'text', { isNull: 1, w: 150 })}<div class="params"><span class="mono">:note</span><span class="field mono focus" style="width:150px">${caret}<span class="grow"></span>${val('')}</span><span class="dim">text</span>${btn('Use NULL', { c: 'bare' })}</div><div class="res">${mid('Run a statement to see rows here', '')}</div>`),
    T('EDIT-4', 'The last values', `${ed(q2)}${param('order_id', '88', 'int8', { w: 150 })}<div class="res"></div><div class="pop" style="left:88px;top:110px;width:190px">${opts([['8841', '10:32', 1], ['8838', '10:14'], ['8836', '10:09']], 'Values used for :order_id')}</div>`),
    T('EDIT-1', 'Text that cannot be formatted', `${ed(['SELECT id, status', 'FROM payments', 'WHERE (⟪order_id = 8841 ORDER BY id;⟫'])}${low('<b>Not formatted.</b> Line 3 has a bracket that never closes. The text is as you left it.', btn('Go to line 3'))}`)),
  group('Errors with a common cause get one plain sentence first', 236,
    T('EDIT-5', 'Stopped by the replica', `<div class="d-err"><p style="color:var(--text)"><b>The replica had to apply a change from the primary and stopped your query.</b> Run it again. If it keeps happening, make the query shorter.</p><div class="note e"><b>40001</b><span>canceling statement due to conflict with recovery</span></div><p>User query might have needed to see row versions that must be removed.</p>${acts(btn('Run again', { c: 'main', k: '⌘↩' }))}</div>`),
    T('EDIT-5', 'Missing privilege', `<div class="d-err"><p style="color:var(--text)"><b>linh_ro may not read billing.payouts.</b> Ask its owner for SELECT, or choose a source with another role.</p><div class="note e"><b>42501</b><span>permission denied for table payouts</span></div><pre class="mono">${sql('SELECT * FROM ⟪payouts⟫ LIMIT 100;')}</pre>${acts(btn('Go to the error', { k: 'F2' }))}</div>`),
    T('EDIT-5', 'Time limit of the server', `<div class="d-err"><p style="color:var(--text)"><b>The server stops this role after 30 s.</b> Ask for fewer rows, or raise <span class="mono">statement_timeout</span> in this tab first.</p><div class="note e"><b>57014</b><span>canceling statement due to statement timeout</span></div><p>No rows had arrived.</p>${acts(btn('Run again', { c: 'main', k: '⌘↩' }), btn('Explain', { k: '⌘⇧E' }))}</div>`)),
  group('Library', 262,
    T('LIB-2', 'Saved query with unsaved changes', `${strip(t1('Stuck captures', { on: 1, badge: 'changed' }))}<div class="tools">${source('prod-replica', 'production')}${btn('Run', { c: 'main', k: '⌘↩' })}</div>${bar('<b class="d-k1">Not saved.</b>', btn('Save', { k: '⌘S' }) + btn('Save as new') + btn('Undo changes', { c: 'bare' }))}${ed(['SELECT id, created_at, last_error FROM payments', "WHERE status = 'capturing'", "  AND created_at > now() - interval '2 hours';‸"])}`),
    T('LIB-2', 'Its source is gone', `${strip(t1('Flags on staging', { on: 1 }))}<div class="tools"><button class="btn focus">${ic('db')}Choose a source ${ic('down')}</button><span class="sep"></span>${off(btn('Run', { c: 'main', k: '⌘↩' }))}</div>${ed(['SELECT name, enabled FROM feature_flags;'])}<div class="res">${mid('This query was saved for staging-old', 'That source was removed. Choose another one to run it, and save the query to remember your choice.')}</div>`),
    T('LIB-2', 'Renaming, deleting and undoing', `<div class="d-side">${head('Saved')}<ul class="tree"><li>${ic('right')}${ic('schema')}<span class="cut">Starter queries</span><span class="end">6</span></li>${savedRows(['Stuck captures'])}<li class="on">${ic('save')}<span class="cut">Đối soát hoàn tiền</span></li></ul></div>${menu([['Open', k('↩')], ['Rename'], ['Duplicate'], ['Delete', k('⌫')]], 'left:150px;top:96px;width:210px')}${low('<b>“Slow statements” deleted.</b>', btn('Undo', { k: '⌘Z' }))}`),
    T('LIB-3', 'Starter queries', `<div class="d-side">${head('Saved')}<ul class="tree"><li>${ic('down')}${ic('schema')}<span class="cut">Starter queries</span><span class="end">read only, edit a copy</span></li>${['Active sessions', 'Who blocks whom', 'Long transactions', 'Largest tables', 'Unused indexes', 'Slowest statements'].map((n, i) => `<li class="d1 ${i === 1 ? 'on' : ''}">${ic('save')}<span class="cut">${n}</span></li>`).join('')}${savedRows(['Stuck captures', 'Đối soát hoàn tiền'])}</ul></div>`),
    T('LIB-3', 'Who blocks whom', `${strip(t1('Who blocks whom', { on: 1 }))}<div class="tools">${source('prod-primary', 'production')}${btn('Run', { c: 'main', k: '⌘↩' })}<span class="grow"></span><span class="dim">A copy. The starter query stays as it is.</span></div>${ed([['-- Ai đang chờ ai?', {}], 'SELECT blocked.pid, blocked.application_name, …'])}<div class="res">${grid([['waiting', 'int4', { num: 1 }], ['application', 'text'], ['for', 'interval'], ['blocked_by', 'int4', { num: 1 }], ['blocker', 'text'], ['its_state', 'text'], ['waits_for', 'text']], [['48213', 'payment-worker', '00:00:02.1', '47102', 'Tandem', 'idle in transaction', 'transaction 812440'], ['48219', 'checkout-api', '00:00:01.7', '47102', 'Tandem', 'idle in transaction', 'transaction 812440']])}</div>`, 'w2'),
    T('LIB-3', 'Extension missing', mid('pg_stat_statements is not installed here', '“Slowest statements” reads from it. Ask an administrator of prod-replica to add it, or see what is running now.', btn('Open Active sessions'))),
    T('LIB-4', 'File refused, not UTF-8', ask('doi-soat-2019.sql was not opened', '', `<p>The file is not UTF-8. Byte <span class="mono">0xD2</span> in line 14 is the first that does not fit.</p><p class="mid">Save it as UTF-8 in the editor it came from, then open it again. The file was not changed.</p>`, btn('Choose another file', { c: 'big' }) + safe('Close'))),
    T('LIB-4', 'File refused, too large', ask('dump-staging.sql was not opened', '', `<p>It has 212,000 lines and 48 MB. A tab takes up to 50,000 lines or 5 MB.</p><p class="mid">Run a file of this size with psql:</p><pre class="codeb">psql -f dump-staging.sql</pre>`, btn('Copy the command', { c: 'big' }) + safe('Close')))));

/* runs */
// What is said about a result stands above its rows, as in the app.
const miniBar = (t, b = '', p = '') => `${p}${bar(t, b)}${mini}`;
const cte = "WITH late AS (UPDATE payments SET status = 'voided' RETURNING id)\nSELECT count(*) FROM late;";
const moreMenu = (typed = '', wrong = '') => `<div class="pop" role="menu" aria-label="Rows at a time, for this tab" style="right:10px;top:36px;width:252px"><ul>${['500', '1,000', '10,000', '100,000'].map((n, i) => `<li role="menuitemradio" class="${!typed && i === 2 ? 'on' : ''}"><span class="t-n" style="width:14px">${i ? '' : ic('ok')}</span>Load ${n} more</li>`).join('')}</ul><div style="padding:6px 10px 10px;border-top:1px solid var(--line)"><label class="r"><span>Load</span><input class="field mono num ${typed ? 'focus' : ''} ${wrong ? 'd-wrong' : ''}" ${wrong ? 'aria-invalid="true"' : ''} placeholder="20,000" value="${typed}" style="width:112px"><span>more</span>${wrong ? '' : `<kbd>↩</kbd>`}</label>${wrong ? `<span class="d-msg" role="alert">${wrong}</span>` : ''}</div><div class="d-foot" style="white-space:normal">Only for this tab. Its next runs also stop after as many rows.</div></div>`;
const runSheet = sheet('run-states', 'Runs and commits', 'Runs, commits and lost connections', 'What a person sees from pressing Run to knowing the outcome. Waiting, streaming, empty and failed are on the States sheet.',
  group('Starting and stopping', 246,
    T('RUN-1', 'Queued', `${prog}${mid('Waiting for a connection', 'prod-replica is opening a session for this tab.', btn('Cancel', { k: '⌘.' }))}`),
    T('RUN-1', 'Checking', `${prog}${mid('Checking what this statement does', 'It calls settle_order(), which Tandem has not seen before. Nothing has run yet.', btn('Cancel', { k: '⌘.' }))}`),
    T('RUN-1', 'Cancelling', `${prog}${mid('Cancelling…', 'prod-replica was asked to stop 1 s ago. After 5 s Tandem closes the connection.')}`),
    T('RUN-1', 'Cancel gets no answer, transaction open', ask('prod-primary does not react', 'production', `<p>Closing the connection stops the run. It also rolls back your open transaction with 37 changed rows.</p>`, btn('Close it and roll back', { c: 'big' }) + safe('Keep waiting'))),
    T('RUN-1', 'Cancelled', miniBar('<b>Cancelled after 4.2 s.</b> 320 rows had arrived.', btn('Run again'))),
    T('RUN-1', 'Cancel gets no answer', miniBar('<b>Cancel got no answer.</b> prod-replica did not react for 5 s, so Tandem closed the connection. The statement may still run there. 320 rows had arrived.', btn('Run again'))),
    T('RUN-1', 'Connection lost during a read', miniBar('<b>Connection lost after 320 rows.</b> More rows exist.', btn('Connect and run again', { c: 'main' }))),
    T('RUN-3', 'Statement 2 of 5 running', `${prog}<div class="d-split">${series([[names5[0], '1 row, committed', '9 ms'], [names5[1], 'Running', '1.2 s'], [names5[2], 'Waiting', '', 'no'], [names5[3], 'Waiting', '', 'no'], [names5[4], 'Waiting', '', 'no']], 1)}<div class="d-main">${mid('Running for 1.2 s', '1 is committed already.', btn('Cancel', { k: '⌘.' }))}</div></div>`, 'w2'),
    T('RUN-4', 'Commit mode of a tab', `<div class="tools">${source('staging-primary', 'staging')}<span class="grow"></span><button class="btn bare" aria-expanded="true">Automatic commit${ic('down')}</button></div>${menu([[`<span style="width:14px">${ic('ok')}</span>Automatic commit`, 'after each statement'], ['<span style="width:14px"></span>Manual commit', 'when you press Commit']], 'right:10px;top:38px;width:320px', { foot: 'For this tab. On production a tab starts with manual commit. A transaction begins with the first change, not with a read.' })}`)),
  group('The status bar says something at every moment', 322,
    T('RUN-1', 'Before, during and after a run', `<div class="d-strips t-status">${[
      ['No tab is open', 'No tab open'],
      ['The source was not used yet', 'Not connected', 'prod-replica connects when you run something'],
      ['Run is pressed', 'Connecting to prod-replica'],
      ['Tandem needs the password', 'Not connected', 'Waiting for the password'],
      ['The server works, no row yet', 'Connected', 'PostgreSQL 16.4', 'Running, no rows yet'],
      ['Rows arrive', 'Connected', 'PostgreSQL 16.4', '320 rows so far'],
      ['You pressed Cancel', 'Connected', 'PostgreSQL 16.4', 'Cancelling'],
      ['It is over', 'Connected', 'PostgreSQL 16.4', '34 rows, all loaded', '184 ms'],
      ['It failed', 'Connected', 'PostgreSQL 16.4', 'The run failed', '6 ms'],
      ['The connection is gone', 'Connection lost', 'Run connects again'],
    ].map(([a, ...b]) => `<div><p>${a}</p><div class="status">${stat(...b)}</div></div>`).join('')}</div>`, 'w2')),
  group('Statements Tandem asks about on production', 286,
    T('RUN-5', 'No WHERE, hidden in a CTE', ask('Update every row in payments?', 'production', `<div class="note"><b>No WHERE clause</b><span>In the part named “late”, line 1.</span></div><pre>${sql(cte)}</pre>${facts([['Updates', 'About <b>8.6M rows</b>, estimated by the planner'], ['Source', 'prod-primary, as role <span class="mono">linh_rw</span>']])}`, btn('Update all 8.6M rows', { c: 'big' }) + safe('Do not run')), 'w2'),
    T('RUN-5', 'Emptying a table', ask('Empty payment_attempts?', 'production', `<pre>${sql('TRUNCATE payment_attempts;')}</pre>${facts([['Removes', 'All rows, about <b>11.3M</b>'], ['Locks', 'Nobody can read or write the table until you commit'], ['Source', 'prod-primary, as role <span class="mono">linh_rw</span>']])}`, btn('Empty the table', { c: 'big' }) + safe('Do not run'))),
    T('RUN-5', 'Dropping a table', ask('Drop refunds_backup?', 'production', `<pre>${sql('DROP TABLE refunds_backup;')}</pre>${facts([['Removes', 'The table with about <b>212k rows</b> and its 2 indexes'], ['Used by', 'No view, function or foreign key in the schema'], ['Source', 'prod-primary, as role <span class="mono">linh_rw</span>']])}`, btn('Drop the table', { c: 'big' }) + safe('Do not run'))),
    T('RUN-5', 'Cannot be rolled back', ask('Create this index on production?', 'production', `<div class="note"><b>Cannot be rolled back</b><span>It takes effect as it runs. If it fails partway, you have to drop an invalid index.</span></div><pre>${sql('CREATE INDEX CONCURRENTLY idx_orders_status\n  ON orders (status, created_at);')}</pre>`, btn('Run without rollback', { c: 'big' }) + safe('Do not run')), 'w2')),
  group('Committing', 212,
    T('RUN-4', 'Committing', `${prog}${mid('Committing 37 rows', 'Waiting for prod-primary to confirm. This can no longer be stopped.')}`),
    T('RUN-4', 'Committed', mid('37 rows committed', 'prod-primary confirmed it at 10:48:04.')),
    T('RUN-4', 'Rolled back', mid('Rolled back', 'The 37 rows are as they were. Everyone can change them again.')),
    T('RUN-4', 'Commit refused', err('23503', 'insert or update on table "refunds" violates foreign key constraint "refunds_payment_id_fkey"', '<b>Nothing was committed.</b> PostgreSQL checks this constraint only at the end, and then undid the whole transaction. Correct the payment and run it again.'), 'w2'),
    T('RUN-4', 'A write with automatic commit', mid('1 row updated and committed', 'staging-primary confirmed it in 9 ms.'))),
  group('The connection drops during a commit, or Tandem does', 212,
    T('RUN-7', 'Outcome unknown, asking', `${prog}${mid('The connection was lost while committing', '37 rows may or may not have changed. Connecting again to ask prod-primary which it was.')}`),
    T('RUN-7', 'The server says committed', mid('It was committed', 'prod-primary confirmed it at 10:48:31. 37 rows changed.')),
    T('RUN-7', 'The server says rolled back', mid('It was not committed', 'prod-primary confirmed it at 10:48:31. No row changed, so you can run the statement again.')),
    T('RUN-7', 'The server cannot say', mid('It is not known whether this was committed', 'prod-primary has switched to another server since. 37 rows may or may not have changed. Look at them before you run anything again.', btn('Open a SELECT for the 37 rows', { c: 'main' }))),
    T('RUN-7', 'The server cannot say, keys not known', mid('It is not known whether this was committed', 'prod-primary has switched to another server since. 4,210 rows may or may not have changed. Look at the table before you run anything again.', btn('Open payments', { c: 'main' }))),
    T('RUN-6', 'Lost read', mid('This run was lost when Tandem closed', 'It was a read, so nothing changed.', btn('Run again', { k: '⌘↩' }))),
    T('RUN-6', 'Lost write with automatic commit', mid('Tandem closed before the answer came', 'This UPDATE commits by itself, so its rows may or may not have changed. Look at the table before you run it again.', btn('Open orders', { c: 'main' })))),
  // Built with S6. Until then there is "Load more" alone, so no screen of an earlier slice shows the arrow.
  group('How many rows at a time, for one tab. Built with S6, until then “Load more” stands alone', 296,
    T('RUN-2', 'Choosing a number', miniBar('500 rows, more available', moreBtn('Load more', 1)) + moreMenu()),
    T('RUN-2', 'Typing a number that is too large', miniBar('500 rows, more available', moreBtn('Load more', 1)) + moreMenu('5,000,000', '<b>At most 1,000,000 at a time.</b>For more, export all rows.')),
    T('RUN-2', 'After choosing 10,000', miniBar('10,500 rows, more available', moreBtn('Load 10,000 more')))),
  group('Row limit and memory', 212,
    T('RUN-2', 'More rows, still connected', miniBar('500 rows, more available', btn('Load more'))),
    T('RUN-2', 'After 60 seconds', miniBar('500 rows, more available. Rows may differ after a rerun.', btn('Rerun to load more'))),
    T('RUN-2', 'Stopped at the memory cap', miniBar('<b>Stopped at 512 MB,</b> 812,000 rows. More available.', btn('Export all rows'))),
    T('GRID-7', 'Pinned results fill the memory', mid('Stopped after 61,000 rows', 'Pinned results use 498 of 512 MB: <b>orders by status</b> 310 MB, <b>customers</b> 188 MB. Unpin one, then run again.', btn('Unpin orders by status') + btn('Unpin customers'))),
    T('GRID-7', 'Result no longer in memory', mid('No longer in memory. Run again to load.', 'It had 34 rows at 10:31. Newer results needed the space.', btn('Run again', { c: 'main', k: '⌘↩' }))),
    T('GRID-7', 'No longer in memory, and it was a write', mid('No longer in memory', 'This INSERT returned 2 rows at 10:41. Running it again would insert them a second time, so it is not offered here.', btn('Open the run in History')))));

/* grid, export, plan */
const few = (cell, n = 4, from = orders) => grid([['id', 'int8', { num: 1 }], ['status', 'order_status'], ['total_vnd', 'numeric', { num: 1 }], ['last_error', 'text']], from.slice(0, n).map(r => [r[0], r[2], r[5], r[7]]), { cell });
const colRow = (on, n, t, pin, foc) => [`${tick(on)}<span class="mono ${on ? '' : 'd-no'}">${n}</span><span class="dim">${t}</span>`, pin ? `<span class="r" style="gap:4px">${ic('pin')}pinned</span>` : '', foc ? 'on' : ''];
const rowOne = orders[10];
const planText = `Sort  (cost=1842.11..1842.19 rows=34 width=141)
  Sort Key: o.created_at DESC
  ->  Nested Loop Left Join  (cost=1.30..1841.24 rows=34 width=141)
        ->  Nested Loop  (cost=0.86..1706.52 rows=34 width=109)
              ->  Index Scan using orders_created_at_idx on orders o  (cost=0.43..1418.95 rows=34 width=49)
                    Index Cond: (created_at >= '2027-01-01 10:00:00+07'::timestamp with time zone)
                    Filter: (status = 'capturing'::order_status)
              ->  Index Scan using customers_pkey on customers c  (cost=0.43..8.45 rows=1 width=68)
                    Index Cond: (id = o.customer_id)
        ->  Index Scan using payments_order_id_idx on payments p  (cost=0.43..3.95 rows=1 width=40)
              Index Cond: (order_id = o.id)`;
const pinTab = (t, on) => `<span class="t ${on ? 'on' : ''}"><span class="r" style="gap:5px;display:inline-flex;vertical-align:top;height:31px">${ic('pin')}${t}</span></span>`;
const gridSheet = sheet('grid-tools', 'Grid, export, plan', 'Grid, export and plan', 'Everything here works on rows already loaded, and says so when more exist.',
  group('Filter and find', 268,
    T('GRID-2', 'Filter on a partial result', `${resBar('Results', btn('Filter', { c: 'bare' }))}${bar('<b>146 of 500 loaded rows.</b> More rows exist.', btn('Clear the filter'))}${few(() => '', 5, orders.filter(o => o[7]?.startsWith('lock')))}<div class="pop" style="right:10px;top:106px;width:292px;padding:10px;display:grid;gap:8px;overflow:visible"><div class="r"><b class="grow">last_error</b><button class="btn">contains ${ic('down')}</button></div><span class="field mono focus">lock timeout${caret}</span><div class="r">${btn('Is NULL', { c: 'bare' })}${btn('Only this value', { c: 'bare' })}</div><div class="r">${btn('Apply in the query')}</div></div>`),
    T('GRID-2', 'No loaded row matches', `${resBar('Results', `<span class="mid">id equals 2207</span>${btn('Filter', { c: 'bare' })}`)}${mid('No loaded row matches', '500 rows are loaded and more exist. Clear the filter or apply it in the query.', btn('Apply in the query', { c: 'main' }) + btn('Clear the filter'))}`),
    T('GRID-2', 'Applied in the query', `${ed(['SELECT * FROM public.orders', 'WHERE id = 2207;‸'])}<div class="res">${resBar('Results', '<span class="mid cut">The text has changed since this result</span>')}${few(() => '', 3)}${low('<b>Your filter is now line 2.</b> Nothing has run.', btn('Run', { c: 'main', k: '⌘↩' }))}</div>`),
    T('GRID-2', 'Find in the grid', `<div class="strip"><span class="field" style="width:168px"><span class="mono">timeout${caret}</span><span class="grow"></span><span class="dim">1 of 12</span></span>${btn(ic('up'), { c: 'bare icon' })}${btn(ic('down'), { c: 'bare icon' })}<span class="grow"></span><span class="dim" style="white-space:nowrap">in 34 loaded rows</span>${close('Close, Esc')}</div>${(() => { let n = 0; return few((y, c) => y === 2 && c === 3 ? 'sel a1' : '', 6).replace(/timeout/g, m => `<mark${++n === 1 ? ' class="now"' : ''}>${m}</mark>`); })()}`),
    T('GRID-3', 'Column list', `${resBar('Results', `<b>3 columns hidden</b>${btn('Columns', { c: 'bare', k: '⌘F12' })}`)}${few(() => '')}<div class="pop" style="right:10px;top:34px;width:300px"><div style="padding:8px 10px;border-bottom:1px solid var(--line)"><span class="field d-search">${ic('search')}<b>at${caret}</b></span></div>${menu([colRow(1, 'created_at', 'timestamptz', 1, 1), colRow(1, 'status', 'order_status'), colRow(0, 'updated_at', 'timestamptz'), colRow(0, 'cancelled_at', 'timestamptz'), colRow(0, 'capture_attempts', 'int4')], 'position:static;border:0;box-shadow:none;border-radius:0', { foot: '↩ goes to the column, Space shows or hides it' })}</div>`),
    T('GRID-3', 'Menu of a column', `${few((y, c) => c === 1 ? 'sel' : '', 7)}${menu([['Sort A to Z'], ['Sort Z to A'], ['Filter…'], '-', ['Keep in view on the left'], ['Hide'], ['Move left', k('⌥⌘←')], ['Move right', k('⌥⌘→')], ['Fit the width']], 'left:104px;top:34px;width:230px')}`)),
  group('Copy, look closer, follow', 300,
    T('GRID-4', 'Copy as', `${few((y, c) => c === 0 && y < 4 ? `sel ${y === 0 ? 'a1' : ''}` : '', 7)}${menu(['4 cells, without headers and hidden columns', ['Tab-separated', k('⌘C')], ['CSV'], ['JSON'], ['Markdown'], ['INSERT statements'], ['IN list', '<span class="mono">(8871, 8867, …)</span>', 'on']], 'left:92px;top:48px;width:272px', { foot: 'An IN list leaves out NULL and repeated values.' })}`),
    T('GRID-4', 'Copying many cells', `${prog}${few((y, c) => 'sel', 7)}${low('Copying 240,000 cells, 61,000 so far', btn('Cancel', { k: '⌘.' }))}`),
    T('GRID-5', 'Single row', `<aside class="d-view">${viewHead('Row').replace('<span class="grow"></span>', `<span class="grow"></span>${btn(ic('up'), { c: 'bare icon' })}<span class="dim">11 of 34</span>${btn(ic('down'), { c: 'bare icon' })}`)}<dl class="d-one">${human.map(([n, t], i) => `<div class="${i === 5 ? 'sel' : ''}"><dt>${n}<small>${t}</small></dt><dd class="mono cut">${val(rowOne[i])}</dd></div>`).join('')}</dl></aside>`),
    T('GRID-5', 'Binary or very long', `<aside class="d-view">${viewHead('Value')}<div class="d-sub"><b>receipt_pdf</b><span class="dim grow">bytea, row 2</span><span class="dim">2.4 MB</span></div><pre>00000000  25 50 44 46 2d 31 2e 37  |%PDF-1.7|
00000008  0a 25 e2 e3 cf d3 0a 31  |.%.....1|
00000010  20 30 20 6f 62 6a 0a 3c  | 0 obj.&lt;|
00000018  3c 2f 54 79 70 65 2f 43  |&lt;/Type/C|
00000020  61 74 61 6c 6f 67 2f 50  |atalog/P|
00000028  61 67 65 73 20 32 20 30  |ages 2 0|</pre>${low('First 1 MB of 2.4 MB', btn('Show all') + btn('Save as a file'))}</aside>`),
    T('GRID-6', 'Where a row leads', `${grid(allCols, allOrders.slice(28, 36), { first: 29, cell: (y, c) => y === 2 && c === 0 ? 'sel a1' : '' })}${menu([[`Open customer ${allOrders[30][3]}`, k('⌘B')], 'Rows that refer to order 8841', ['payments', 'order_id'], ['refunds', 'order_id'], ['order_lines', 'order_id'], '-', ['Look at the row', k('⇧Space')]], 'left:92px;top:104px;width:280px')}`, 'w2'),
    T('GRID-6', 'Opened from another row', `${strip(t1('orders'), t1('payments for 8841', { on: 1 }))}<div class="from"><span class="dim">Opened from</span><a href="#grid-tools">orders, row 31</a><span class="dim mono">id = 8841</span></div>${ed(['SELECT * FROM public.payments', 'WHERE order_id = :order_id;‸'])}${param('order_id', '8841', 'int8', { w: 110 })}<div class="res">${resBar('Results', '<span class="mid">2 rows, all loaded</span>')}${grid(payCols, pays)}</div>`, 'w2'),
    T('GRID-7', 'Pinned result beside a newer one', `<div class="rtabs"><span class="t">Results</span>${pinTab('10:31, 34 rows', 1)}<span class="t">Plan</span><span class="t">Raw</span><span class="grow"></span>${btn('Unpin', { c: 'bare' })}</div>${bar('<span class="mid">Result of revision 9 at 10:31. The text has changed since.</span>', btn('Show that text'))}${few(() => '', 6)}`)),
  group('Export, messages from the server, plans', 300,
    T('GRID-8', 'Done', `${bar('<b>8,412,077 rows exported.</b><span class="mid">1.2 GB</span>', btn('Show in Finder') + close('Hide this message'))}${few(() => '', 7)}`),
    T('GRID-8', 'Cancelled', `${bar('<b>Export cancelled.</b><span class="mid">The unfinished file was removed.</span>', btn('Export again') + close('Hide this message'))}${few(() => '', 7)}`),
    T('GRID-8', 'Connection lost', `${bar('<b>The export stopped, the connection was lost.</b><span>412,000 rows had arrived. The unfinished file was removed.</span>', btn('Export again') + close('Hide this message'), 'e')}${few(() => '', 6)}`),
    T('GRID-9', 'Raw, with messages from the server', `${resBar('Raw (2)', '', ' (2)')}<div class="d-err" style="overflow:hidden">${facts([['Messages', '<span class="mono"><b>NOTICE</b> 37 orders checked<br><b>WARNING</b> order 8841 has 2 captures</span>'], ['Sent', `<span class="mono" style="white-space:pre-wrap">${sql("CALL check_captures($1)")}</span>`], ['Values', '<span class="mono">$1 = 2027-01-01 10:00:00+07</span>'], ['Answer', '<span class="mono">CALL</span>'], ['Times', 'Sent 10:40:02.118, first answer after 61 ms, done after 88 ms'], ['Session', 'pid 47102, role linh_ro']])}</div>${low('', btn('Copy everything'))}`),
    T('PLAN-1', 'Plan as text', `${resBar('Plan', `<span class="dim" style="margin-right:8px">Estimated, nothing was run</span>${btn('Run with real times')}${btn('Copy', { c: 'bare' })}`)}<div class="d-txt" style="flex:1">${esc(planText)}</div>`, 'w2'),
    T('PLAN-1', 'Real times run the statement', ask('Run this UPDATE to measure it?', 'production', `<p>PostgreSQL can only measure a statement by carrying it out. About <b>37 rows</b> in orders change.</p><p class="mid">The transaction stays open. Roll back afterwards if you only wanted the times.</p>`, btn('Run and measure', { c: 'big' }) + safe('Keep the estimate'))),
    T('PLAN-1', 'Plan with real times', `${resBar('Plan', `<span class="dim" style="margin-right:8px">Ran the statement, 181 ms</span>${btn('Explain without running')}${btn('Copy', { c: 'bare' })}`)}<div class="d-txt" style="flex:1">${esc(`Sort  (cost=1842.11..1842.19 rows=34 width=141) (actual time=180.92..180.94 rows=34 loops=1)
  Sort Key: o.created_at DESC
  Sort Method: quicksort  Memory: 30kB
  Buffers: shared hit=2114 read=388
  ->  Nested Loop Left Join  (cost=1.30..1841.24 rows=34 width=141) (actual time=0.11..180.60 rows=34 loops=1)
        Buffers: shared hit=2111 read=388
        ->  Nested Loop  (cost=0.86..1706.52 rows=34 width=109) (actual time=0.08..96.31 rows=34 loops=1)
              ->  Index Scan using orders_created_at_idx on orders o  (actual time=0.05..94.20 rows=34 loops=1)
                    Rows Removed by Filter: 1206
Planning Time: 0.91 ms
Execution Time: 181.20 ms`)}</div>`, 'w2')));

// Used by tabs.mjs.
export { small, grp, groupList, askPw, unsaved, notOnDisk, ed, t1, strip, low, prog, caret, menu, k, seg, ask, st, fail, tree, li, side, treeOn, head, win, resBar, param, pane, human, oSql, attSql, four, T, group, sheet, acts, err, withPop, filterBox, plainRow };
export const screens = [solo, sourceForm, objectDetails, ownTx, runAll, exportView, history, settings, srcSheet, edSheet, runSheet, gridSheet];
