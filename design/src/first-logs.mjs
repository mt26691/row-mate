// Google Cloud logs as they are built now: form, tab, range, zone and every state. No histogram, following, export, pivot or agent; those are in logs.mjs.
// Exports screens in the shape screens.mjs uses.
import { esc, ic, env, btn, off, sep, editor, grid, bar, rtabs, tools as sqlTools, stat, zone, zoneMenu, requests } from './lib.mjs';
import { modes, mid, sevName, field } from './screens.mjs';
import { ed, t1, strip, prog, k, seg, st, side, head, li, grp, small, win, pane, sheet, acts, caret } from './data.mjs';
import { plist, field as find, pathRows, cmd, code } from './cloud.mjs';
import { filter, inner, field2, str, logRow, entriesBar, pop, popLi, smallTools, timeBtn, fitGroup, fitTile as t } from './logs.mjs';

/* ---- pieces ---- */
const mono = s => `<span class="mono">${s}</span>`, sevBtn = open => `<button class="btn" aria-haspopup="menu" aria-expanded="${!!open}">Severity ${ic('down')}</button>`;
const RANGE = '10:00 to 10:13, UTC+7', HOUR = 'Last 1 hour, UTC+7', gcloud = 'gcloud 594.0.0 from /opt/homebrew/bin', P = 'jsonPayload.';
const run = btn('Run', { c: 'main', k: '⌘↩' }), older = btn('Load older'), cancel = btn('Cancel', { k: '⌘.' }), again = btn('Run again');
// The same order as above every other tab: the source, what belongs to the text, then Run and Cancel, which never move.
const tools = ({ range = RANGE, busy, own } = {}) => `<div class="tools l-tools"><button class="btn">${ic('logs')}checkout-logs ${env('production')}${env('production', 'prod')}${ic('down')}</button>${timeBtn(own ? 'Range set in filter' : range, own)}${sevBtn()}${sep}${(busy ? off : String)(run)}${(busy ? String : off)(btn('Cancel', { c: 'bare', k: '⌘.' }))}</div>`;
const left = (n = 31, z) => requests(n, undefined, z), status = (...a) => stat('Google Cloud logs in checkout-prod', ...a) + left();
const back = '<b>1,000 entries</b>, loaded back to <b>10:04:31</b>', some = '<b>400 entries so far</b>, back to <b>10:08:12</b>', asked = '10:00:00 to 10:13:00, UTC+7';
const partly = entriesBar(back, `Asked for ${asked}`, older), allOf = entriesBar('<b>1,412 entries</b>, all loaded', asked);

/* ---- the list ---- */
// Columns that the human adds stand between service and message. cols: [name, width, path, the mouse is on it]. o.c has the values of a row.
const isNum = c => /id$|ms$|attempt/.test(c), w = cols => cols.length ? ` style="--cols:${cols.map(c => `${c[1]}px`).join(' ')}"` : '';
const lhead = (cols = []) => `<div class="l-head log l-cols"${w(cols)}><span></span><span>Time</span><span title="Severity">Sev</span><span>Service</span>${cols.map(([n, , path, over]) => `<span class="r l-col ${isNum(n) ? 'num' : ''} ${over ? 'over' : ''}"><span class="cut" title="${path}">${n}</span><button class="btn bare" title="Hide this column" aria-label="Hide the column ${path}">${ic('close')}</button></span>`).join('')}<span>Message</span></div>`;
const lrow = (cols = []) => r => { const [at, s, sv, m, o = {}] = r; return o.day ? `<div class="log fl-daybar" role="separator"><b>${o.day}</b></div>` : o.raw ? logRow('plain')(r)
  : `<div class="log l-cols ${o.open || o.on ? 'open' : ''}"${w(cols)}>${ic(o.open ? 'down' : 'right')}<span class="dim">${at}</span><span class="sv ${s}">${sevName[s]}</span><span class="mid cut">${sv}</span>${cols.map(([n, , path]) => `<span class="cut ${isNum(n) ? 'num' : ''}">${o.c?.[n] ?? `<span class="dim" title="This entry has no ${path}">–</span>`}</span>`).join('')}<span class="cut">${m.html || esc(m)}</span></div>${o.open || ''}`; };
const day = d => ['', '', '', '', { day: `${d}, UTC+7` }], NEWYEAR = 'Friday, 1 January 2027', EVE = 'Thursday, 31 December 2026';
const entries = (rows, cols = []) => `<div class="logs l-list">${lhead(cols)}${[day(NEWYEAR), ...rows].map(lrow(cols)).join('')}</div>`;

const num = v => `<span class="n">${v}</span>`;
// What one can do with the whole entry stands above its fields, what one can do with a field beside it.
const entryActs = (no = '', keys = 1) => `<div class="l-eacts">${(no ? off : String)(btn('Open around this time'))}${btn('Copy as JSON', { k: keys ? '⌘C' : '' })}${no ? `<span class="dim">${no}</span>` : ''}</div>`;
const detail = ({ shown } = {}) => `<div class="json l-entry">${entryActs('', 0)}${field2('insertId', str('1k9x2c4f8a1b7'), { pad: 0 })}<div>${ic('down')}<span class="dim">jsonPayload</span></div>${field2('attempt', num(3))}${field2('message', str('capture failed: lock timeout on payments'))}${field2('order_id', num(8841), { on: 1, acts: btn(shown ? 'Hide column' : 'Show as column') + btn('Copy', { k: '⌘C' }) })}${field2('payment_id', num(9127))}${field2('waited_ms', num(2000))}
  <div>${ic('right')}<span class="dim">labels { 2 fields }</span></div>${field2('logName', str('projects/checkout-prod/logs/run.googleapis.com%2Fstderr'), { pad: 0 })}<div>${ic('right')}<span class="dim">resource { type: ${str('cloud_run_revision')}, labels }</span></div>${field2('severity', str('ERROR'), { pad: 0 })}${field2('timestamp', str('2027-01-01T03:12:07.412339Z'), { pad: 0 })}${field2('trace', str('projects/checkout-prod/traces/4bf92f3577b34da6'), { pad: 0 })}</div>`;
// [time, severity, service, message, order_id, waited_ms, attempt]
const api = 'checkout-api', worker = 'payment-worker', FAIL = 'capture failed: lock timeout on payments';
const world = [
  ['10:12:33.902', 'I', api, 'POST /orders/8843/capture', 8843], ['10:12:31.447', 'I', api, 'GET /orders/8843', 8843], ['10:12:28.050', 'I', api, 'order 8838 marked paid', 8838], ['10:12:12.604', 'I', api, 'POST /orders/8838/capture', 8838],
  ['10:12:10.031', 'I', api, 'order 8841 marked paid', 8841], ['10:12:09.958', 'W', api, 'duplicate capture accepted for order 8841', 8841], ['10:12:09.411', 'I', worker, 'retry 3 scheduled by sweeper', 8841, null, 3],
  ['10:12:07.412', 'E', api, FAIL, 8841, 2000, 3], ['10:12:07.120', 'I', worker, 'retry 2 started', 8841, null, 2], ['10:12:06.870', 'E', api, FAIL, 8836, 2000, 2], ['10:12:06.302', 'W', worker, 'slow statement, 2,004 ms', null, 2004],
  ['10:12:05.977', 'E', api, FAIL, 8838, 2000, 1], ['10:12:04.118', 'E', api, FAIL, 8841, 2000, 1], ['10:12:03.640', 'I', api, 'POST /orders/8841/capture', 8841], ['10:12:02.215', 'I', api, 'GET /orders/8841', 8841],
  ['10:12:01.008', 'W', worker, 'queue depth 412'], ['10:12:00.551', 'I', api, 'POST /orders/8838/capture', 8838], ['10:11:59.902', 'I', api, 'POST /orders/8836/capture', 8836], ['10:11:57.204', 'I', api, 'POST /orders, created 8841', 8841], ['10:11:49.338', 'I', api, 'GET /orders/8836', 8836], ['10:11:42.590', 'I', api, 'POST /orders, created 8838', 8838],
  ['10:11:40.117', 'I', worker, 'sweeper released 0 orders'], ['10:11:38.904', 'I', api, 'order 8829 marked paid', 8829], ['10:11:37.260', 'I', api, 'POST /orders/8829/capture', 8829], ['10:11:35.018', 'I', api, 'GET /orders/8829', 8829], ['10:11:31.772', 'W', worker, 'queue depth 96'],
];
const list = (o = {}) => world.map(([at, s, sv, m, order_id, waited_ms, attempt]) => [at, s, sv, m, { c: { order_id, waited_ms, attempt, payment_id: attempt && { 8841: 9127, 8838: 9122, 8836: 9119 }[order_id], location: 'asia-southeast1' }, ...(at === '10:12:07.412' ? o : {}) }]);
const ORDER = ['order_id', 80, `${P}order_id`], five = [ORDER, ['payment_id', 84, `${P}payment_id`], ['waited_ms', 84, `${P}waited_ms`], ['attempt', 64, `${P}attempt`], ['location', 112, 'resource.labels.location']];

/* ---- the tab ---- */
const lines = ['-- Vì sao khách của đơn 8841 bị trừ tiền hai lần?', 'resource.type="cloud_run_revision"', 'resource.labels.service_name=("checkout-api" OR "payment-worker")‸'];
const tree = [grp('prod', 3, { open: 1 }), ['', '', 'logs', 'checkout-logs', 1], ['', 'right', 'db', 'prod-primary', 1], ['', 'right', 'db', 'prod-replica', 1], grp('test', 2, { open: 1 }), ['', 'right', 'db', 'checkout_dev', 0], ['', 'right', 'db', 'staging-primary', 0]];
const before = [grp('prod', 2, { open: 1 }), ...tree.slice(2)], ran = [['double charge 8841', '11:04'], ['attempts for 8841', '10:32'], ['orders by status', '10:31'], ['refunds today', '09:58']];
const sideL = (on = 'checkout-logs') => side(on, tree, ran);
const logTab = (name = 'double charge 8841') => t1(name, { on: 1, icon: 'logs' });
const body = ({ tool, above = partly, cols, rows = list({ open: detail() }), over = '', text = lines, tabs = strip(logTab(), t1('attempts for 8841'), t1('orders by status')) } = {}) => pane(tabs, `${tools(tool)}${filter(...text)}${above}${entries(rows, cols)}${over}`);

// The range: a list back from now, or two times in the zone of the app. Each says which day it means.
const preset = ['Last 15 minutes', 'Last 1 hour', 'Last 6 hours', 'Last 24 hours', 'Last 7 days'];
const end = (id, label, v, means = '', wrong = '') => `<div class="rowf d-top"><label for="${id}">${label}</label><span><input id="${id}" class="field mono ${wrong ? 'd-wrong' : ''}" ${wrong ? 'aria-invalid="true"' : ''} value="${v}" placeholder="10:00 or 2027-01-01 10:00" style="width:100%">${wrong ? `<span class="d-msg"><b>${wrong}</b></span>` : means ? `<span class="d-msg">${means}</span>` : ''}</span></div>`;
const ranges = ({ on = -1, from = ['10:00', `${NEWYEAR}, 10:00`], to = ['10:13', `${NEWYEAR}, 10:13`], no, style = 'left:12px;top:34px' } = {}) => `<div class="pop l-pop l-time" role="dialog" aria-label="Range" style="${style}"><ul role="listbox" aria-label="Back from now">${preset.map((x, i) => `<li role="option" aria-selected="${i === on}" class="${i === on ? 'on' : ''}"><span class="l-tick">${i === on ? ic('ok') : ''}</span>${x}</li>`).join('')}</ul>
  <div class="l-range">${end('fl-f', 'From', ...from)}${end('fl-t', 'To', ...to)}<div class="r">${(no ? off : String)(btn('Use this range', { c: 'main' }))}<span class="dim sm">Times are in UTC+7</span></div></div></div>`;
const zones = ({ on = 1, unknown, style = 'right:8px;bottom:28px' } = {}) => `<div class="pop l-zones" role="menu" aria-label="Times in" style="${style}"><ul><li class="d-head">All times in Tandem</li>${['UTC', `This computer’s zone${unknown ? '' : ', UTC+7'}`].map((x, i) => `<li role="menuitemradio" aria-checked="${i === on}"${i && unknown ? ' aria-disabled="true"' : ''} class="${i === on ? 'on' : i && unknown ? 'd-no' : ''}"><span class="l-tick">${i === on ? ic('ok') : ''}</span>${x}</li>`).join('')}</ul><div class="d-foot l-wraps">${unknown ? 'This computer does not say which zone it is in, so times stay in UTC.' : 'What you copy stays as the server sent it.'}</div></div>`;
// A tab without text: examples, because nobody knows the names of the fields by heart.
const examples = `<div class="mid-c"><strong>Nothing has run here yet</strong><p>Run reads the newest 1,000 entries of the last hour. Or start from an example. It is written into the filter and does not run.</p><ul class="fl-ex" role="listbox" aria-label="Examples">${[['"timeout"', 'A word, anywhere in an entry'], ['severity>=ERROR', 'Errors and worse'], ['resource.labels.service_name="checkout-api"', 'One service of Cloud Run'], ['resource.labels.container_name="checkout-api"', 'One container of Kubernetes']].map(([a, b]) => `<li role="option"><span class="mono cut">${esc(a)}</span><span class="mid">${b}</span></li>`).join('')}</ul></div>`;
const fresh = (x = '') => `${editor([['‸', { in: 1 }]], { hl: () => `${caret}<span class="dim" style="margin-left:3px">Without a filter, everything is read</span>` })}<div class="l-line"></div>${x}`;

// Logs beside SQL: two halves, as in `logs`, the picture that is the goal.
const payCols = [['id', 'int8', { num: 1 }], ['status', 'payment_status'], ['provider_ref', 'text'], ['amount_vnd', 'numeric', { num: 1 }], ['captured_at', 'timestamptz']];
const pays = [['9127', 'captured', 'cap_3QkV8841b', '99000', '2027-01-01 10:12:07+07'], ['9128', 'captured', 'cap_3QkV8841c', '99000', '2027-01-01 10:12:09+07']];
const logHalf = body({ tabs: strip(logTab(), t1('attempts for 8841')) }).replace('class="pane"', 'class="pane" style="flex:1.12"');
const sqlHalf = pane(strip(t1('payments of 8841', { on: 1 }), t1('orders by status')), `${sqlTools()}${ed(['SELECT id, status, provider_ref, amount_vnd, captured_at', 'FROM payments', 'WHERE order_id = 8841', 'ORDER BY captured_at;'])}<div class="res">${rtabs('Results')}<div class="scroll">${grid(payCols, pays)}</div></div>`).replace('class="pane"', 'class="pane back"');
const loaded = status('1,000 entries', '2.3 s'), beside = { side: '', main: logHalf + sqlHalf, status: loaded };

const logs = { id: 'first-logs', name: 'Logs', states: {
  'Entries': win({ side: sideL(), main: body(), status: loaded }),
  'Beside SQL': win(beside),
  'A field as a column': win({ side: sideL(), status: status('1,412 entries, all loaded', '1.9 s'), main: body({ cols: [[...ORDER, 1]], rows: list({ open: detail({ shown: 1 }) }), above: allOf }) }),
  'A new tab': win({ side: sideL(), status: status('Nothing has run here'), main: pane(strip(t1('New tab', { on: 1, icon: 'logs' }), t1('attempts for 8841'), t1('orders by status')), `${tools({ range: HOUR })}${fresh(examples)}`) }),
  'Choosing a range': win({ side: sideL(), main: body({ rows: list(), over: ranges({ style: 'left:262px;top:66px' }) }), status: loaded }),
  'Zone of all times': win({ side: sideL(), main: body({ rows: list() }), status: stat('Google Cloud logs in checkout-prod', '1,000 entries', '2.3 s') + left(31, zoneMenu('UTC+7', 1)) }) + zones(),
  'Five columns at 1240': small(1240, 680, '1240 × 680, the smallest window, with five columns of your own. The message keeps 180 px. With less, the list scrolls sideways.', { side: sideL(), main: body({ cols: five, rows: list() }), status: loaded }),
  'Beside SQL at 1240': small(1240, 680, '1240 × 680. The split has hidden the sidebar, and the keys in the toolbars went first.', beside),
} };

/* ---- the form ---- */
const checks = rows => `<ul class="checks">${rows.map(([i, x]) => `<li><span class="${i === 'bad' ? 'bad' : ''}">${ic(i)}</span><span>${x}</span></li>`).join('')}</ul>`;
const places = `<table class="l-places"><tbody>${pathRows.map(([a, b], i) => `<tr><td class="${i > 1 ? 'mono' : ''}">${a}</td><td class="dim">${b}</td></tr>`).join('')}</tbody></table>`;
const noGcloud = '<div class="note e"><b>gcloud not found</b><span>Tandem reads logs through the Google Cloud CLI. Choose the file, or install it and look again.</span></div>';
// "From Google Cloud…" finds databases, so it stands beside PostgreSQL only.
const kinds = on => `<div class="r"><h2 class="grow">New source</h2>${on === 'PostgreSQL' ? btn('From Google Cloud…') : ''}</div><div class="rowf"><span>Kind</span><span>${seg(on, 'PostgreSQL', 'Google Cloud logs')}</span></div>`;
const logProj = [['checkout-prod', 'Checkout production', 'used 3 days ago'], ['checkout-staging', 'Checkout staging', '']];
const part = ([a, b, c], v = '', wrong = '') => `<div class="rowf ${wrong ? 'd-top' : ''}"><label for="${c}">${a}</label><span><input id="${c}" class="field mono ${wrong ? 'd-wrong' : ''}" ${wrong ? 'aria-invalid="true"' : ''} style="width:100%" value="${v}" placeholder="for example ${b}">${wrong ? `<span class="d-msg"><b>${wrong}</b></span>` : ''}</span></div>`;
const LOC = ['Location', 'asia-southeast1', 'fl-lo'], BUCKET = ['Bucket', 'central-prod', 'fl-b'], VIEW = ['View', '_AllLogs', 'fl-v'];
const fine = checks([['ok', '<b>linh@example.com may read logs in checkout-prod.</b> The newest entry is from 11:02:40 today, UTC+7. Reading it took 1.4 s.']]);
const mode = ([name, what], on, no) => `<li role="radio" aria-checked="${!!on}"${no ? ' aria-disabled="true"' : ''} class="${on ? 'on' : no ? 'off' : ''}"><span class="radio"></span><b>${name}</b><span class="mid">${what}</span></li>`, WHY = 'Tandem cannot yet tell what to mask in logs.';
const agentsNow = `<h2>What agents can do here</h2><ul class="modes">${mode(['Off', 'They do not know this source'], 1)}${mode(['Draft', 'Not here yet'], 0, 1)}</ul><p class="mid">${WHY}</p>`;
// Later, if the user decides so after L2.
const agentsLater = `<h2>What agents can do here</h2><ul class="modes">${mode(modes[0], 1)}${mode(['Draft', 'Writes filters in tabs. You press Run.'])}${mode(['Read', 'Also runs filters on its own'])}</ul><p class="mid">Logs cannot be changed, so there is no write mode.</p>
  <div><h2 style="margin-bottom:6px">Masked for agents</h2><p class="mid">Email addresses, tokens, API keys and card numbers are masked anywhere in a log entry. These fields are masked by name as well. You always see full values.</p><ul class="checks mono" style="margin-top:8px">${['jsonPayload.email', 'jsonPayload.phone', 'httpRequest.remoteIp'].map(c => `<li><span>${ic('ok')}</span>${c}</li>`).join('')}</ul></div>`;
const about = later => `<div><h2 style="margin-bottom:6px">Requests to Google</h2><p class="mid">Google allows 60 reads a minute for a project, shared by everybody who uses it. Tandem stops at 40${later ? ', and agents at 20 of them' : ''}. The status bar says how many are left.</p></div>
  <div><h2 style="margin-bottom:6px">gcloud</h2><div class="r"><span class="mono cut">/opt/homebrew/bin/gcloud</span>${btn('Choose file…')}</div><p class="mid" style="margin-top:6px">Found through the PATH of your login shell. Tandem names account and project in every call, and changes nothing in gcloud’s own settings.</p></div>`;
const picking = `<div class="pop l-pop fl-pick" role="dialog" aria-label="Project"><div class="l-in"><span class="r">${find('checkout')}<span class="dim nowrap">2 of 412</span></span>${plist(logProj)}<p class="dim">A whole id works too, also if it is not in the list.</p></div></div>`;
const formTabs = strip(t1('orders by status'), t1('New source', { on: 1, icon: 'logs' }));
const form = ({ pick, agents = agentsNow, later } = {}) => { const not = pick ? off : String; return pane(formTabs, `<div class="form"><section>${kinds('Google Cloud logs')}
  <div class="rowf"><span>Account</span><span class="r"><button class="btn">linh@example.com ${ic('down')}</button><span class="dim cut">the active one of 2 that gcloud knows</span></span></div>
  <div class="rowf"><span>Project</span><span class="r l-anchor"><button class="btn" aria-haspopup="dialog" aria-expanded="${!!pick}">${pick ? 'Choose a project' : '<b>checkout-prod</b>'} ${ic('down')}</button>${pick ? picking : ''}</span></div>
  ${field('Label', pick ? '' : 'checkout-logs', 'fl-l', '')}
  <div class="rowf"><label for="fl-g">Group</label><span class="d-combo"><input id="fl-g" class="field" role="combobox" aria-expanded="false" value="${pick ? '' : 'prod'}" placeholder="No group">${ic('down')}</span></div>
  <div class="rowf d-top"><span>Environment</span><span>${seg(pick ? 'Development' : 'Production', 'Local', 'Development', 'Staging', 'Production')}${pick ? '' : '<span class="d-msg">Chosen because of “prod” in the project.</span>'}</span></div>
  <div class="l-sub"><h2>Only if logs are collected in a central bucket</h2><p class="mid">Fill in all three, or none. Empty reads the logs of the project itself.</p></div>${[LOC, BUCKET, VIEW].map(x => part(x)).join('')}
  <div class="r" style="margin-top:4px">${not(btn('Save source', { c: 'main big' }))}${not(btn('Read one entry', { c: 'big' }))}</div>${pick ? '' : fine}</section><section>${agents}${about(later)}</section></div>`, { prod: !pick }); };
const missing = pane(formTabs, `<div class="form"><section>${kinds('Google Cloud logs')}${noGcloud}${places}<div class="r">${btn('Choose file…', { c: 'main big' })}${btn('Look for it again', { c: 'big' })}</div>
  <p class="mid">Accounts and projects come from gcloud. The rest of the form follows as soon as it is found.</p></section><section>${agentsNow}</section></div>`, { prod: 0 });
const formWin = (main, ...a) => win({ side: side('', before, ran.slice(1)), main, status: st('Not saved yet', ...a) });
const source = { id: 'first-logs-source', name: 'Logs source', states: {
  'Tested': formWin(form(), gcloud), 'Choosing the project': formWin(form({ pick: 1 }), gcloud), 'gcloud not found': formWin(missing, 'gcloud not found') } };
const laterSource = { id: 'log-source', name: 'Logs source, with agents', states: { 'Agents can be let in': formWin(form({ agents: agentsLater, later: 1 }), gcloud) } };

/* ---- everything a log tab can say ---- */
const CR = 'resource.type="cloud_run_revision"', topTools = (range = HOUR, own, sev) => smallTools(timeBtn(own ? 'Range set in filter' : range, own), sevBtn(sev), run);
const short = (rows, c = '') => `<div class="logs l-short fl-short ${c}">${rows.map(lrow()).join('')}</div>`, few = (a = 5, b = 9) => short(list().slice(a, b)), foot = x => `<div class="bar l-two"><span class="grow mid">${x}</span></div>`;
const strips = (...rows) => `<div class="d-strips">${rows.map(([a, b]) => `<div><p>${a}</p>${b}</div>`).join('')}</div>`, statBar = (...a) => `<footer class="status">${a.join('')}</footer>`;
const say = (id, name, title, text, b) => t(id, name, mid(title, text, b), 'l-wide');
const sevMenu = pop([popLi('<span class="l-tick"></span>Any severity', 'takes the line out'), ...[['Info', 'INFO'], ['Warning', 'WARNING'], ['Error', 'ERROR'], ['Critical', 'CRITICAL']].map(([a, b]) => popLi(`<span class="l-tick">${b === 'ERROR' ? ic('ok') : ''}</span>${a} and above`, mono(`severity&gt;=${b}`), b === 'ERROR' ? 'on' : ''))], 'top:34px;left:40px;width:326px');
const srcMenu = `<div class="pop f-menu" role="menu" style="left:30px;top:84px"><ul><li role="menuitem">New tab here<span class="end">${k('⌘T')}</span></li><li class="d-rule"></li><li class="d-head">What agents can do here</li>${[['Off', 'They do not know this source', 1], ['Draft', 'Not here yet', 0]].map(([a, b, on]) => `<li class="f-mode ${on ? '' : 'd-no'}" role="menuitemradio" aria-checked="${!!on}"${on ? '' : ' aria-disabled="true"'}><span class="${on ? 'on' : ''} r"><span class="radio"></span></span><b>${a}</b><span class="mid">${b}</span></li>`).join('')}</ul><div class="d-foot">${WHY}</div><ul><li role="menuitem">Edit…</li><li role="menuitem">Copy…</li><li role="menuitem">Group…<span class="end">${k('⌘G')}</span></li><li class="d-rule"></li><li role="menuitem">Remove…<span class="end">${k('⌫')}</span></li></ul></div>`;
const stack = ['Error: lock timeout on payments', '    at capture (worker.js:88)', '    at retry (queue.js:41)'], ws = s => `<span class="ws">${s}</span>`;
const sevWords = [['DEF', 'Default'], ['DBG', 'Debug'], ['INF', 'Info'], ['NTC', 'Notice'], ['WRN', 'Warning', 'W'], ['ERR', 'Error', 'E'], ['CRT', 'Critical', 'E'], ['ALR', 'Alert', 'E'], ['EMG', 'Emergency', 'E']];

const states = sheet('first-logs-states', 'Logs, one by one', 'Logs, one by one', 'What a log tab and its source can say today: the range and the filter, every moment of a run, every refusal, and entries that are not like the others. Words and keys are in DESIGN.md under Google Cloud logs.',
  fitGroup('The range and the filter', [
    t('LOG-3', 'At 03:05, somebody types 23:50', topTools() + ranges({ on: 1, from: ['23:50', `${EVE}, 23:50`], to: ['00:20', `${NEWYEAR}, 00:20`] }), 'l-h350'),
    t('LOG-3', 'The end is before the start', topTools() + ranges({ from: ['11:00', `${NEWYEAR}, 11:00`], to: ['10:13', '', 'This is before the start'], no: 1 }), 'l-h350'),
    t('LOG-2', 'Severity menu', topTools(RANGE, 0, 1) + `<div class="l-push">${filter(CR, 'severity>=ERROR')}</div>${sevMenu}${foot(`Writes ${mono('severity&gt;=ERROR')} into the filter and runs nothing. ⌘Z takes it back.`)}`, 'l-h250'),
    t('LOG-3', 'The filter sets the range itself', topTools('', 1) + filter(CR, 'timestamp>="2027-01-01T03:10:00Z"', 'timestamp<"2027-01-01T03:15:00Z"') + inner(`<p>Your filter sets ${mono('timestamp')}, so the range above is off. It comes back when you take that out.</p>`)),
    t('LOG-3', 'What a typed time can mean', strips(
      ['Pasted, with a zone of its own', inner(end('fl-1', 'From', '2027-01-01T03:12:07Z', `${NEWYEAR}, 10:12:07`))],
      ['Not a time', inner(end('fl-2', 'From', 'this morning', '', 'This is not a time. Write 10:00 or 2027-01-01 10:00.'))],
      ['Where the clock changes, at UTC+1', inner(end('fl-3', 'From', '2027-03-28 02:30', '', 'The clock went from 02:00 to 03:00 that night, so there was no 02:30.'))])),
    t('LOG-2', 'A bracket or quote is never closed', filter(CR, 'severity>=ERROR ⟪(⟫textPayload:"504" OR "timeout"') + bar('<b>The bracket in line 2 is never closed.</b> Nothing was sent to Google.', btn('Go to it', { k: 'F2' }), 'e') + entriesBar(`From the run at 11:02: ${back}`) + few(5, 7)),
    t('LOG-2', 'Longer than Google takes', filter(CR, 'jsonPayload.order_id=(8841 OR 8838 OR 8836 OR 8829 OR 8843 OR 8812 OR …') + bar('<b>This filter is too long.</b> It has 21,300 characters. Google takes 20,000, with the range. Nothing was sent.', '', 'e') + entriesBar(`From the run at 11:02: ${back}`) + few(5, 7)),
    t('LOG-2', 'Google refuses the filter', filter(CR, 'severity>=ERROR ⟪ANDD⟫ textPayload:"504"') + `${bar(`<b>Google refused the filter in line 2.</b><span>${mono('syntax error at line 3, column 17, token ‘ANDD’')}</span><span>Google counts one line more, because Tandem puts the range around your filter.</span>`, btn('Go to the error', { k: 'F2' }), 'e')}${entriesBar(`From the run at 11:02: ${back}`)}${few(5, 7)}`),
  ]),
  fitGroup('While it runs', [
    t('LOG-2, LOG-5', 'From Run to the entries', strips(
      ['Before the first entry', `${prog}${bar('Running for 2 s. gcloud takes a moment to start.')}`],
      ['They arrive, newest first', `${prog}${entriesBar(some)}`],
      ['1,000 are there', entriesBar(back, '', older)],
      ['After “Load older”', `${prog}${entriesBar(`${back}. Looking further back`)}`])),
    t('LOG-5, LOG-3', 'The bar when nothing runs', strips(
      ['There is no more', entriesBar('<b>1,412 entries</b>, all loaded')],
      ['Range or filter changed, and not run yet', entriesBar(`From before your change: ${back}`)],
      ['Cancelled', entriesBar('<b>Cancelled after 12 s.</b> 400 entries, back to <b>10:08:12</b>', '', again)])),
    t('LOG-5', 'Older entries failed', bar('<b>Older entries could not be loaded.</b> Google could not be reached. What is here stays.', again, 'e') + entriesBar(back) + few(5, 10)),
    t('LOG-10', 'Nothing for 60 s', `${prog}${bar('<b>Google has sent nothing for 60 s.</b> A rare match in a long range can take minutes.', cancel)}${mid('No entry yet', 'The search goes on, and you can work in other tabs.')}`),
    t('LOG-10', 'Nothing for 60 s, with entries there', `${prog}${bar('<b>Google has sent nothing for 60 s.</b> A rare match in a long range can take minutes.', cancel)}${entriesBar(some)}${few(5, 9)}`),
    say('LOG-10', 'Nothing for 10 minutes', 'No answer for 10 minutes', `Nobody knows whether there is more. Choose a shorter range, or add a condition on ${mono('resource.type')}, which Google finds faster.`, btn('Choose a shorter range', { c: 'main' }) + again),
    t('LOG-10', 'Nothing for 10 minutes, with entries there', bar(`<b>No answer for 10 minutes.</b><span>Nobody knows whether there is more. Choose a shorter range, or add a condition on ${mono('resource.type')}, which Google finds faster.</span>`, again, 'w') + entriesBar('<b>400 entries</b>, loaded back to <b>10:08:12</b>') + few(5, 9)),
  ]),
  fitGroup('Requests to Google', [
    t('LOG-9', 'No requests left', `${mid('Your run starts by itself in 23 s', 'Tandem has made its 40 requests of this minute to checkout-prod. You can go on working.', cancel)}${statBar(stat('Waits for a request'), left(0))}`),
    t('LOG-9', 'No requests left for older entries', entriesBar(`<b>More in 23 s.</b> ${back}`, '', cancel) + few(5, 10) + statBar(stat('Waits for a request'), left(0))),
    t('LOG-9', 'Google’s own limit is reached', bar('<b>Google takes no more requests for checkout-prod right now.</b> Its limit holds for everybody who uses the project. What is here stays. If you run again now, Tandem waits until the minute is over.', again, 'e') + entriesBar('<b>400 entries</b>, loaded back to <b>10:08:12</b>') + few(5, 8) + statBar(stat('400 entries'), left(0))),
  ]),
  fitGroup('Nothing found, or refused', [
    say('LOG-2, LOG-3', 'Nothing found', 'No entries in this range', 'Tandem asked for 10:04:12 to 11:04:12, UTC+7. Choose a longer range, or take a condition out of the filter.', btn('Choose a longer range', { c: 'main' })),
    say('LOG-2', 'Nothing found, with a severity', 'No entries in this range', 'Tandem asked for 10:04:12 to 11:04:12, UTC+7. Choose a longer range, or take a condition out of the filter. Entries without a severity are not among them.', btn('Choose a longer range', { c: 'main' })),
    say('LOG-2', 'Empty answer, but failed', 'gcloud failed', `It sent an empty list and then ended with code 1, so this does not mean that there are no entries.${code('503 The service is currently unavailable.')}`, again),
    say('LOG-10', 'Login expired', 'Google Cloud login has expired', `Run this in your terminal, then try again.${code('gcloud auth login linh@example.com')}`, cmd()),
    say('LOG-10', 'No permission', 'linh@example.com may not read logs in checkout-prod', `Ask for this role in the project:${code('roles/logging.viewer')}`, btn('Copy role name', { c: 'main' }) + btn('Try again')),
    say('LOG-10', 'Unknown project', 'Google does not know the project “checkout-prd”', 'It does not exist, or linh@example.com has no role in it. Google does not say which.', btn('Edit the source', { c: 'main' }) + btn('Try again')),
    say('LOG-10', 'API is off', 'The Logging API is off in checkout-staging', 'Tandem cannot read logs there, and does not switch it on. Someone who manages the project can. After that it takes a few minutes.', btn('Try again')),
    say('LOG-10', 'No network', 'Google could not be reached', 'Nothing was loaded. Check your connection, then try again.', btn('Try again', { c: 'main' })),
    t('LOG-10', 'gcloud not found', inner(noGcloud, places, acts(btn('Choose file…', { c: 'main' }), btn('Look for it again')))),
  ]),
  fitGroup('Entries', [
    t('LOG-5, LOG-3', 'The day changes', smallTools(timeBtn('31 Dec, 23:50 to 1 Jan, 00:20, UTC+7')) + short([day(NEWYEAR), ['00:00:02.118', 'I', '', 'sweeper released 0 orders'], ['00:00:00.907', 'W', '', 'queue depth 88'], day(EVE), ['23:59:58.340', 'I', '', 'POST /orders/8702/capture'], ['23:59:57.012', 'I', '', 'GET /orders/8702']])),
    t('LOG-5', 'Several lines of text', short([['10:12:04.120', 'E', '', { html: stack.map(x => esc(x.trim())).join(ws('↵')) }, { open: `<div class="json l-entry">${entryActs()}<div>${ic('down')}<span class="dim">textPayload:</span></div><pre class="fl-text on">${esc(stack.join('\n'))}</pre>${field2('severity', str('ERROR'), { pad: 0 })}</div>` }], ['10:12:03.991', 'I', '', { html: `${ws('U+001B')}[32mready${ws('U+001B')}[0m in 412 ms` }]])),
    t('LOG-5', 'Cannot be read, or has no message', short([['10:12:10.440', 'I', '', { html: '<span class="dim">capture_id</span> cap_3QkV8841c <span class="dim">http_status</span> 200' }], ['', '', '', '', { raw: '{"insertId":"1k9x2c4f8a1d2","jsonPayl' }], ...list().slice(7, 9)]) + foot('Without a message, the first fields stand there. → on the second line shows all of what came.')),
    t('LOG-5', 'Larger than 16 MiB', short(list().slice(5, 7)).replace(/<\/div>$/, `<div class="log l-plain l-raw">${ic('warn')}<span class="l-span cut"><b>One entry of 21 MiB was left out.</b> <span class="mid">Tandem reads up to 16 MiB.</span></span></div>${list().slice(7, 9).map(lrow()).join('')}</div>`)),
    t('LOG-5', 'No such field, null and empty text', `<div class="logs l-short fl-two">${lhead([['refund_id', 92, `${P}refund_id`, 1]])}${[['10:12:09.950', 'I', '', 'refund asked', { c: { refund_id: 5512 } }], ['10:12:07.412', 'E', '', FAIL, { c: { refund_id: '<span class="null">null</span>' } }], ['10:12:06.870', 'E', '', FAIL, { c: { refund_id: '<span class="empty">empty</span>' } }], ['10:12:01.008', 'W', '', 'queue depth 412', { c: {} }]].map(lrow([['refund_id', 92, `${P}refund_id`]])).join('')}</div>${foot('The dash means that the entry has no such field.')}`),
    t('LOG-5', 'Opened around an entry, in a new tab', `${strip(logTab('around 10:12:07'))}${smallTools(timeBtn('10:07:07 to 10:17:07, UTC+7'), run)}${filter(CR, 'severity>=ERROR‸')}<div class="l-line"></div>${mid('Nothing has run here yet', 'This is the filter of “capture errors”, 5 minutes before and after the entry. Take out the line that hides the cause, then run.')}`),
    t('LOG-5', 'Not around this time', short([['10:12:07.412', 'E', '', FAIL, { open: `<div class="json l-entry">${entryActs('Off, because your filter sets timestamp itself', 0)}${field2('insertId', str('1k9x2c4f8a1b7'), { pad: 0 })}<div>${ic('right')}<span class="dim">jsonPayload { 5 fields }</span></div></div>` }], ...list().slice(8, 10)])),
    t('LOG-2', 'The word for every severity', `<ul class="fl-sev">${sevWords.map(([a, b, c = 'I']) => `<li><span class="sv mono ${c}">${a}</span>${b}</li>`).join('')}</ul>${foot('Red from Error on, amber for Warning, grey for the rest.')}`),
  ]),
  fitGroup('The source, the zone and the status bar', [
    t('LOG-1', 'What a new source can be', strips(['PostgreSQL is chosen', inner(kinds('PostgreSQL'))], ['Google Cloud logs are chosen', inner(kinds('Google Cloud logs'))]) + foot('“From Google Cloud…” finds databases, so it stands beside PostgreSQL only.')),
    t('LOG-1', 'The first source of all', inner('<h2>Add a source to start</h2>', '<p class="mid">Found on this Mac. Nothing connects until you choose it.</p>', acts(btn('Enter PostgreSQL details'), btn('From Google Cloud…'), btn('Set up Google Cloud logs')))),
    t('LOG-1', 'What else the test can say', strips(
      ['Nothing was written lately', inner(checks([['ok', '<b>No entry in the last hour.</b> Is it the right project, or are its logs collected in another one?']]))],
      ['No answer', inner(checks([['bad', '<b>gcloud gave no answer for 60 s.</b> The source can be saved, and tested again later.']]))],
      ['Refused', inner(checks([['bad', '<b>linh@example.com may not read logs in checkout-prod.</b> Ask for the role roles/logging.viewer.']]), acts(btn('Copy role name')))])),
    t('LOG-1', 'A bucket without its location', `<div class="l-in">${[part(LOC, '', 'Fill in all three, or none'), part(BUCKET, 'central-prod'), part(VIEW, '_AllLogs')].join('')}</div>`),
    t('LOG-1, AGT-4', 'Menu of a source of logs', `<aside class="side l-sidebox">${head('Sources')}<ul class="tree">${tree.map(r => typeof r === 'string' ? r : li(r, 'checkout-logs')).join('')}</ul>${srcMenu}</aside>`, 'l-h420'),
    t('APP-4', 'The computer does not say its zone', `<div class="l-push"></div>${zones({ on: 0, unknown: 1, style: 'right:8px;bottom:30px' })}${statBar(stat('Connected', 'PostgreSQL 16.4'), `<span class="grow"></span>${zoneMenu('UTC', 1)}`)}`),
  ]));

export const screens = [logs, source, states, laterSource];
