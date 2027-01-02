// Databases of a Google Cloud project become sources, and "Look again". Export screens in the shape screens.mjs uses.
// One tab that grows: account and project on top, the list, role and password at the bottom. A row keeps what went wrong with it.
import { ic, env, btn, off, tick, bar } from './lib.mjs';
import { mid } from './screens.mjs';
import { small, grp, strip, t1, menu, k, seg, st, tree, li, side, head, win, pane, T, group, sheet, acts } from './data.mjs';

/* ---- pieces ---- */
const ring = '<i class="t-ring"></i>', bad = `<span class="bad r">${ic('bad')}</span>`, warn = `<span class="warn r">${ic('warn')}</span>`;
const mono = s => `<span class="mono">${s}</span>`, caret = '<span class="caret h"></span>';
const inp = (label, v, { w = 150, type = 'text', c = '', hint = '' } = {}) => `<input aria-label="${label}" type="${type}" class="field ${type === 'password' ? '' : 'mono'} ${c}" value="${v}" placeholder="${hint}" style="width:${w}px;flex:none"${c.includes('wrong') ? ' aria-invalid="true"' : ''}>`;
const tk = on => on === 'mix' ? '<span class="tick on gc-mix" title="Some of it is ticked"></span>' : tick(on);

// What a ticked instance will be: its environment, and why Tandem thinks so.
const E = (why = '“prod” in shop-prod', e = 'production', open) => `<button class="btn" aria-expanded="${!!open}">${env(e, e === 'production' ? 'prod' : e)}${ic('down')}</button><span class="dim cut">${why}</span>`;
const way = (t, open) => `<button class="btn gc-way" aria-expanded="${!!open}"><span class="cut">${t}</span>${ic('down')}</button>`;
const at = t => `<span class="dim mono sm cut">${t}</span>`;
// One line of the list. t: its tick, missing for what cannot be ticked. sub: what stands below it.
const R = ({ t, name, more = '', kind = '', via = '', e = '', c = '', sub = '' }) => `<li class="gc-row ${c}">${t === undefined ? '<span></span>' : tk(t)}<span class="cut">${name}${more ? `<span class="dim gc-more">${more}</span>` : ''}</span><span class="mid cut">${kind}</span><span class="r">${via}</span><span class="r">${e}</span>${sub}</li>`;
const cluster = (name, more, t, o = {}) => R({ t, name: `<b>${name}</b>`, more, ...o });
const sub = (h, c = '') => `<div class="gc-sub ${c}">${h}</div>`;
const as = (role = 'linh_ro') => `<span class="grow"></span>${btn(`as ${role}`, { c: 'bare' })}`;
const dbs = (list, role) => sub(`<span class="dim">Databases</span>${list.map(([n, on, note]) => `<label class="gc-db">${note ? '' : tick(on)}<span class="${note ? 'dim' : ''}">${n}</span>${note ? `<span class="dim">${note}</span>` : ''}</label>`).join('')}${as(role)}`);
const before = (role = 'linh_ro') => sub(`<span class="dim">Databases appear here after signing in as ${role}</span><span class="grow"></span>${btn('Other role…', { c: 'bare' })}`);
const busy = t => sub(`${ring}<span class="mid">${t}</span>`);
const says = (mark, title, text, b = '') => sub(`${mark}<div class="gc-says"><p><b>${title}</b> ${text}</p>${b ? `<div class="r gc-acts">${b}</div>` : ''}</div>`, 'gc-tall');
const unseen = (v = '', c = '') => `<span class="gc-or">or add it without looking</span><span class="dim">Database</span>${inp('Database', v, { w: 130, c, hint: 'its name' })}`;
const kind = (name, n, right = '') => `<li class="gc-kind"><b>${name}</b><span class="dim">${n}</span><span class="grow"></span>${right}</li>`;
const list = rows => `<ul class="gc-list" role="tree" aria-label="Databases in shop-prod">${rows.join('')}</ul>`;
const closedKinds = `<li class="gc-row gc-fold">${ic('right')}<span class="mid">3 instances that Tandem cannot open: 2 MySQL, 1 SQL Server</span></li>`;
// gcloud drops Google's warning about a region of Cloud SQL, so this stands below every list of it and goes only with the list.
const quietRegion = 'Cloud SQL does not say when a region is silent. If an instance is missing here, read again.';
const unsaid = `<li class="gc-row gc-note gc-fold"><span style="width:14px;flex:none"></span><span class="dim">${quietRegion}</span></li>`;
const cannot = closedKinds + unsaid;

const top = ({ project = 'shop-prod', read = 'Read 20 s ago', again = 'Read again' } = {}) => `<div class="tools gc-top"><span class="dim">Account</span><button class="btn">linh@example.com ${ic('down')}</button><span class="dim">Project</span><button class="btn"><b>${project}</b> ${ic('down')}</button><span class="grow"></span><span class="dim">${read}</span>${again ? btn(again, { c: 'bare' }) : ''}</div>`;
// The bottom stays where it is while the list grows. There is one blue button, and Enter in a field presses it.
const foot = ({ text, role = 'linh_ro', pw = 'xxxxxxxxxxxx', wrong, focus, main, no, login = 1, more = '' }) => `<div class="gc-foot"><p>${text}</p>${more}<div class="r">${login ? `<label class="r"><span class="mid">Role</span>${inp('Role for all ticked', role, { w: 120, c: focus === 'role' ? 'focus' : '' })}</label><label class="r"><span class="mid">Password</span>${inp('Password for all ticked', pw, { w: 150, type: 'password', c: `${wrong ? 'd-wrong ' : ''}${focus === 'pw' ? 'focus' : ''}` })}</label>` : ''}
  <label class="r"><span class="mid">Group</span><span class="d-combo" style="width:136px">${inp('Group', 'shop-prod', { w: 136 }).replace(' mono', '')}${ic('down')}</span></label><span class="grow"></span>${(no ? off : String)(btn(main, { c: `main big ${focus === 'go' ? 'focus' : ''}`, k: no ? '' : '↩' }))}</div></div>`;
const tabName = 'From Google Cloud';
const page = (body, { name = tabName, status, sideRows, strip: s = '' } = {}) => win({ side: sideRows ?? side(''), status: st(...status), main: pane(strip(t1('orders by status'), t1(name, { on: 1, icon: 'db' })), s + body, { prod: 0 }) });
const gcloud = 'gcloud 594.0.0 from /opt/homebrew/bin';

/* ---- the project shop-prod ---- */
const read = o => R({ c: 'gc-in', name: 'checkout-read', kind: 'Read pool, 2 nodes', t: 0, via: at('10.20.0.6'), e: env('production', 'prod'), ...o });
const main = o => R({ c: 'gc-in', name: 'checkout-main', kind: 'Primary', t: 0, via: at('10.20.0.5'), e: env('production', 'prod'), ...o });
const catalog = o => R({ c: 'gc-in', name: 'catalog-main', kind: 'Primary', t: 0, via: at('10.24.0.9'), e: env('production', 'prod'), ...o });
const billing = o => R({ name: 'billing-db', more: 'PostgreSQL 16, asia-southeast1', kind: 'Primary', t: 0, via: at('10.30.0.3, 203.0.113.20'), e: env('production', 'prod'), ...o });
const reports = R({ name: 'reports-copy', more: 'PostgreSQL 15, asia-southeast1', kind: 'Replica of reports', t: 0, via: at('10.30.0.8'), e: env('production', 'prod') });
const loyalty = R({ c: 'gc-off', name: 'loyalty-old', more: 'PostgreSQL 13, asia-southeast1', kind: 'Stopped', via: at('10.30.0.12') });
const ckHead = t => cluster('checkout', 'AlloyDB 16, asia-southeast1', t), caHead = t => cluster('catalog', 'AlloyDB 15, asia-southeast2', t);
const alloy = kind('AlloyDB', '2 clusters, 3 instances'), sql = kind('Cloud SQL', '3 with PostgreSQL');

const silent = says(bad, '10.24.0.9 gave no answer in 3 s.', 'A private address answers only inside its network. Connect your VPN, or choose a proxy that runs on this machine.', `${btn('Try again')}${btn('Through a proxy…')}${unseen()}`);
const signedIn = [alloy, ckHead('mix'), read({ t: 1, via: way('Direct, private 10.20.0.6'), e: E(), sub: dbs([['orders', 1], ['payments', 1], ['audit', 0], ['postgres', 0]]) }), main(),
  caHead(1), catalog({ t: 1, via: way('No answer'), e: E(), sub: silent }),
  sql, billing({ t: 1, via: way('Direct, public 203.0.113.20'), e: E(), sub: dbs([['billing', 1], ['postgres', 0]]) }), reports, loyalty, cannot];
const ticked = [alloy, ckHead('mix'), read({ t: 1, via: way('Private, then public'), e: E(), sub: before() }), main(), caHead(1), catalog({ t: 1, via: way('Private, then public'), e: E(), sub: before() }),
  sql, billing({ t: 1, via: way('Private, then public'), e: E(), sub: before() }), reports, loyalty, cannot];

/* ---- 1. account and project ---- */
const proj = [['shop-prod', 'Shop production', 'used 3 days ago'], ['shop-staging', 'Shop staging', 'used in November'], ['shop-archive-7f3a', 'Shop archive 2019', ''], ['shop-events-prod', 'Shop events', ''], ['workshop-demo', 'Workshop demo', '']];
const plist = (rows, on = 0, h = '') => `<ul class="pick gc-pick" role="listbox" aria-label="Projects" style="${h}">${rows.map((r, i) => typeof r === 'string' ? r : `<li role="option" class="${i === on ? 'on' : ''}"><span class="cut">${r[0]}</span><span class="mid cut">${r[1]}</span><span class="dim sm">${r[2]}</span></li>`).join('')}</ul>`;
const field = (typed, hint = 'Name or id') => `<span class="field focus gc-find">${ic('search')}<span>${typed}${caret}</span>${typed ? '' : `<span class="dim">${hint}</span>`}</span>`;
const startAt = ({ typed = 'shop', count = '5 of 412', rows = plist(proj), account = 'linh@example.com', low = 'Found through the PATH of your login shell.' } = {}) => `<div class="start gc-start"><div><h1>From Google Cloud</h1><p class="mid" style="margin-top:4px">Choose a project. Tandem lists its AlloyDB and Cloud SQL databases and changes nothing there.</p></div>
  <div class="d-form" style="padding:0"><div class="rowf"><span>Account</span><span class="r"><button class="btn">${account} ${ic('down')}</button><span class="dim">the active one of 2 that gcloud knows</span></span></div>
  <div class="rowf d-top"><span>Project</span><span class="l-stack"><span class="r">${field(typed)}<span class="dim nowrap">${count}</span></span>${rows}</span></div>
  <div class="rowf"><span>gcloud</span><span class="r"><span class="mono cut">/opt/homebrew/bin/gcloud</span>${btn('Choose file…')}<span class="dim cut">${low}</span></span></div></div></div>`;

/* ---- 2. look again ---- */
const ch = (t, what, name, e, from, text, c = '') => `<li class="gc-row gc-ch ${c}">${tk(t)}<b>${what}</b><span class="r"><span class="cut">${name}</span>${e ? env(e, e === 'production' ? 'prod' : e) : ''}</span><span class="cut">${from}</span><span class="mid">${text}</span></li>`;
const move = (a, b) => `<span class="mono sm"><span class="dim">${a}</span> → ${b}</span>`;
const changes = [kind('Changed in your sources', '4'),
  ch(1, 'Now primary', 'reports-copy / reports', 'production', 'Was a replica', 'Its server takes writes now. Tandem stops calling it a replica.'),
  ch(1, 'New address', 'billing-db / billing', 'production', move('203.0.113.20', '203.0.113.41'), 'Google says it is the same instance, so the password stays.'),
  ch(0, 'New address', 'checkout / orders and 1 more', 'production', move('127.0.0.1:5433', '10.20.0.16'), 'You typed the old address yourself, so this is not ticked.'),
  ch(1, 'Gone', 'loyalty-old / points', 'production', 'No longer in Google’s list', 'It stays in your list with a mark until you remove it.'),
  kind('New in the project', '1 cluster'), cluster('warehouse', 'AlloyDB 17, asia-southeast1', 0), R({ c: 'gc-in', name: 'warehouse-main', kind: 'Primary', t: 0, via: at('10.20.0.31'), e: env('production', 'prod') }),
  `<li class="gc-row gc-fold gc-rest">${ic('right')}<span class="mid">1 of your sources is unchanged</span></li>`, `<li class="gc-row gc-fold">${ic('right')}<span class="mid">3 instances were there before and are not in your sources</span></li>`, closedKinds];
const applyFoot = (text, main, no) => `<div class="gc-foot"><div class="r"><p class="grow">${text}</p>${(no ? off : String)(btn(main, { c: 'main big' }))}</div></div>`;

const inGroup = (...s) => [['', 'right', 'db', 'prod-replica', 1], ['', 'right', 'db', 'prod-primary', 1], ['', 'right', 'db', 'staging-primary', 0], ['', 'right', 'db', 'checkout_dev', 0], grp('shop-prod', s.length, { open: 1 }), ...s];
const src = (n, icon = 'db') => ['', 'right', icon, n, 1];
const goneLi = n => `<li class="">${ic('right')}${warn}<span class="cut">${n}</span><span class="env production" title="Production">PROD</span></li>`;
const added = inGroup(src('billing-db / billing'), src('checkout / orders'), src('checkout / payments'));
const known = inGroup(src('billing-db / billing'), src('catalog / products'), src('checkout / orders'), src('checkout / payments'), src('loyalty-old / points'), src('reports-copy / reports'));

const google = { id: 'google-cloud', name: 'From Google Cloud', states: {
  'Databases to tick': page(`${top()}${list(signedIn)}${foot({ text: '3 sources: <b>checkout / orders</b>, <b>checkout / payments</b>, <b>billing-db / billing</b>. catalog-main stays here until it answers.', main: 'Add 3 sources', focus: 'go' })}`, { status: ['3 of 5 instances ticked', 'Signed in to 2', gcloud] }),
  'Choose a project': page(startAt(), { status: ['Nothing is read from a project yet', 'gcloud 594.0.0'] }),
  'Ticked, before signing in': page(`${top({ read: 'Read just now' })}${list(ticked)}${foot({ text: 'Tandem signs in to the 3 ticked instances to list their databases. No other instance is contacted.', pw: 'xxxxxxx', main: 'Sign in to 3 instances', focus: 'pw' })}`, { status: ['3 of 5 instances ticked', gcloud] }),
  'Some added, some not': page(`${top({ read: 'Read 2 min ago' })}${list([alloy, ckHead(0), read({ sub: sub(`<span class="dim">In your sources as</span><span>checkout / orders, checkout / payments</span>`) }), main(), caHead(1), catalog({ t: 1, via: way('No answer'), e: E(), sub: silent }),
    sql, billing({ via: at('203.0.113.20'), sub: sub('<span class="dim">In your sources as</span><span>billing-db / billing</span>') }), reports, loyalty, cannot])}${foot({ text: 'catalog-main is still ticked. Connect your VPN and try again, or close this tab.', main: 'Try catalog-main again' })}`,
    { sideRows: side('', added), strip: bar('<b>3 sources are in the group shop-prod now.</b> catalog-main gave no answer, so it was not added.', btn('Hide', { c: 'bare' })), status: ['1 of 5 instances ticked', gcloud] }),
} };

const again = { id: 'google-again', name: 'Look again', states: {
  'What has changed': page(`${top({ read: 'Last looked 3 days ago, now 5 s ago' })}${list(changes)}${applyFoot('Nothing in your sources changes before you apply it. Names, groups and environments stay as you chose them.', 'Apply 3 changes')}`, { name: 'Look again, shop-prod', sideRows: side('', known), status: ['6 sources from shop-prod', gcloud] }),
  'Could not be checked': page(`${top({ read: 'Last looked 3 days ago, now 5 s ago' })}${list([
    `<li class="gc-row gc-note">${sub(`${warn}<div class="gc-says"><p><b>asia-southeast2 did not answer.</b> 1 source could not be checked: catalog / products. Tandem does not know whether it is still there, so it stays as it is.</p><div class="r gc-acts">${btn('Read again')}</div></div>`, 'gc-tall')}</li>`,
    ...changes.slice(0, 3), ...changes.slice(5, 8), changes[8].replace('1 of your sources is', '3 of your sources are'), changes[9]]).replace('<span class="dim">4</span>', '<span class="dim">2</span>')}${applyFoot('Nothing in your sources changes before you apply it. Names, groups and environments stay as you chose them.', 'Apply 2 changes')}`, { name: 'Look again, shop-prod', sideRows: side('', known), status: ['6 sources from shop-prod', gcloud] }),
} };

/* ---- 3. everything else ---- */
const box = (rows, more = '') => `<div class="gc-box">${list(rows)}${more}</div>`, wide = (id, name, rows, more) => T(id, name, box(rows, more), 'w2');
const no = (id, name, title, text, b) => T(id, name, mid(title, text, b), '');
const cmd = (c, t = 'Try again') => btn('Copy command', { c: 'main' }) + btn(t);
const code = s => `<br><br><code>${s}</code>`;
const pop = (items, style, o) => menu(items, style, o);
const popIn = (rows, p, more = '') => `<div class="gc-box d-rel">${list(rows)}${p}${more}</div>`;
const wayLi = (on, name, end, no) => `<li role="menuitemradio" class="${on ? 'on' : ''} ${no ? 'd-no' : ''}">${on ? ic('ok') : no ? ic('close') : '<span style="width:14px;flex:none;margin-right:-4px"></span>'}${name}<span class="end r">${end}</span></li>`;
const wayPop = (name, rows, foot, style) => `<div class="pop" role="dialog" aria-label="How ${name} is reached" style="${style}"><ul>${rows.join('')}</ul><div class="d-foot">${foot}</div></div>`;
const port = (v, c = '') => `<span class="mono">127.0.0.1</span>${inp('Port of the proxy', v, { w: 58, c, hint: 'port' })}`;
const proxyPop = wayPop('catalog-main', [wayLi(0, 'Direct, private', '<span><span class="mono">10.24.0.9</span>, no answer</span>', 1), wayLi(0, 'Direct, public', 'has no public address', 1), wayLi(1, 'Through a proxy that I run', port('5434', 'focus'))], 'Start the proxy yourself, for this instance. It needs the same network as a private address.', 'left:404px;top:60px;width:392px');
const certPop = wayPop('billing-db', [wayLi(0, 'Direct, private', '<span><span class="mono">10.30.0.3</span>, no answer</span>', 1), wayLi(1, 'Direct, public', '<span class="mono">203.0.113.20</span>'), wayLi(0, 'Through a proxy that I run', port(''))], `<b>Certificate checked</b>, against the authority in Google’s list. The address is not part of this check.`, 'left:12px;right:12px;top:46px');
const envPop = `<div class="pop" role="menu" style="right:38px;top:54px;width:210px"><ul>${['local', 'development', 'staging', 'production'].map(e => `<li role="menuitemradio" class="${e === 'staging' ? 'on' : ''}">${e === 'production' ? ic('ok') : '<span style="width:14px;flex:none;margin-right:-4px"></span>'}${env(e)}</li>`).join('')}</ul></div>`;
const proxyOnly = R({ c: 'gc-in', name: 'ledger-main', kind: 'Primary', t: 1, via: way('Needs a proxy'), e: E(), sub: says(warn, 'Google lists no address for it.', 'It can only be reached through a proxy that you run on this machine.', `<span class="mid">Port of the proxy</span><span class="mono dim">127.0.0.1</span>${inp('Port of the proxy', '', { w: 64, hint: '5434' })}`) });
const rail = (title, sub, h, ...t) => `<div><h2 style="margin-bottom:2px">${title}</h2><p class="mid" style="margin-bottom:10px">${sub}</p><div class="t-rail" style="--h:${h}px">${t.join('')}</div></div>`;
const bare = (rows, extra = '') => `<aside class="side">${head('Sources')}<ul class="tree">${rows.map(r => typeof r === 'string' ? r : li(r, '')).join('')}</ul>${extra}</aside>`;
const pathRows = [['Settings', 'nothing chosen'], ['PATH of your login shell', 'not in 9 folders'], ['/opt/homebrew/bin', 'no gcloud'], ['/usr/local/bin', 'no gcloud'], ['~/google-cloud-sdk/bin', 'no such folder']];

const states = sheet('google-states', 'Google Cloud, one by one', 'Google Cloud, one by one', 'Where it starts, what can go wrong with a project, a row or a look, and what each refusal says. Everything here only reads. Words and keys are in DESIGN.md under From Google Cloud.',
  group('Where it starts', 128,
    T('GCP-1', 'In the form for a new source', `<div class="l-in"><div class="r"><h2 class="grow">PostgreSQL connection</h2>${btn('From Google Cloud…')}</div><div class="rowf"><label>Paste a URL</label><span class="r"><input class="field mono" aria-label="Paste a URL" placeholder="postgres://user@host:5432/database"><button class="btn">Found on this Mac ${ic('down')}</button></span></div><div class="rowf"><label>Label</label><input class="field" aria-label="Label" value=""></div></div>`),
    T('GCP-1', 'The first source of all', `<div class="l-in"><h2>Add a source to start</h2><p class="mid">Found on this Mac. Nothing connects until you choose it.</p>${acts(btn('Enter PostgreSQL details'), btn('From Google Cloud…'))}</div>`),
    T('GCP-1, GCP-5', 'In the palette', `<div class="pop pal" style="position:static;width:auto;max-width:none;transform:none;border:0;border-radius:0;box-shadow:none"><div class="q">google${caret}</div><div class="g">Actions</div><ul><li class="on">${ic('db')}<span class="cut">Add sources from Google Cloud…</span></li><li>${ic('db')}<span class="cut">Look again in shop-prod…</span><span class="end">3 days ago</span></li></ul></div>`)),
  group('Account and project', 168,
    T('GCP-1', 'While the list loads, an id works', `<div class="l-in">${field('shop-data-eu')}${plist([`<li class="on gc-use"><span class="cut">Use the id <b>shop-data-eu</b></span><span class="dim sm">↩</span></li>`, `<li class="gc-load">${ring}<span class="mid">Reading the projects of linh@example.com. With many of them this takes a moment.</span></li>`])}<p class="dim">The id alone is enough. The list only helps to find it.</p></div>`),
    T('GCP-1', 'The list is refused', `<div class="l-in">${field('', 'Id of the project')}<div class="note e"><b>Not allowed</b><span>linh@example.com may not list projects. Type the id, it works without the list.</span></div><p class="dim mono sm">403: The caller does not have permission</p></div>`),
    T('GCP-1', 'No project in the list', `<div class="l-in">${field('', 'Id of the project')}<div class="note g-quiet"><span><b class="gc-plain">No project for linh@example.com.</b> gcloud shows only projects where this account has a role. Type the id, or choose another account.</span></div></div>`),
    T('GCP-1', 'Another account', `<div class="l-in d-rel" style="flex:1"><button class="btn focus l-self" aria-expanded="true">linh@example.com ${ic('down')}</button>${pop([[`${ic('ok')}linh@example.com`, 'active in gcloud', 'on'], ['<span style="width:14px;flex:none;margin-right:-4px"></span>linh.work@example.net', '']], 'left:12px;top:42px;width:330px', { foot: 'Chosen only for Tandem. gcloud keeps its own active account.' })}</div>`),
    T('GCP-1', 'Nothing matches', `<div class="l-in">${field('shpo')}${plist([`<li class="gc-load">${ic('search')}<span class="mid">None of 412 projects has “shpo” in its name or id.</span></li>`], -1)}<p class="dim">A whole id of 6 letters or more can be used as it is, also if it is not in the list.</p></div>`)),
  group('What the project has', 276,
    wide('GCP-2, GCP-6', 'One kind refused, the other works', [kind('AlloyDB', 'not read'), `<li class="gc-row gc-note">${says(bad, 'linh@example.com may not see AlloyDB in shop-prod.', `Ask for the role ${mono('roles/alloydb.viewer')} in this project.`, btn('Copy role name') + btn('Try again'))}</li>`, sql, billing(), reports, loyalty, cannot]),
    T('GCP-2', 'Both are being read', box([kind('AlloyDB', 'asking all regions', ring), kind('Cloud SQL', '3 with PostgreSQL'), R({ name: 'billing-db', more: 'PostgreSQL 16', t: 0 }), R({ name: 'reports-copy', more: 'PostgreSQL 15', t: 0 }), R({ c: 'gc-off', name: 'loyalty-old', more: 'stopped' }), unsaid]), 'gc-slim'),
    wide('GCP-2', 'A region without an answer', [kind('AlloyDB', '1 cluster, 2 instances'), `<li class="gc-row gc-note">${says(warn, 'asia-southeast2 did not answer.', 'There may be more clusters than these.', btn('Read again'))}</li>`, ckHead(0), read(), main(), kind('Cloud SQL', 'none'), unsaid]),
    T('GCP-2', 'Nothing found', mid('No AlloyDB and no PostgreSQL in Cloud SQL in shop-prod', `3 instances that Tandem cannot open: 2 MySQL, 1 SQL Server.<br><br><span class="dim">${quietRegion.replace(' here', '')}</span>`, btn('Another project', { c: 'main' }) + btn('Read again'))),
    wide('GCP-6', 'AlloyDB is switched off', [kind('AlloyDB', 'switched off in shop-prod'), `<li class="gc-row gc-note">${sub('<span class="mid">So there is probably no cluster. Tandem does not switch it on.</span>')}</li>`, sql, billing(), reports, loyalty, cannot]),
    T('GCP-3', 'Already one of your sources', box([sql, R({ name: 'billing-db', more: 'PostgreSQL 16', t: 0, sub: sub('<span class="dim">In your sources as</span><span>billing-db / billing</span>') }), R({ name: 'reports-copy', more: 'PostgreSQL 15', t: 0 })]), 'gc-slim')),
  group('Reaching and signing in', 206,
    wide('GCP-4', 'Trying the addresses', [alloy, ckHead('mix'), read({ t: 1, via: way('Private, then public'), e: E(), sub: busy('Signing in to 10.20.0.6 as linh_ro') }), sql, billing({ t: 1, via: way('Private, then public'), e: E(), sub: busy('10.30.0.3 gave no answer in 3 s. Trying 203.0.113.20, its public address') })]),
    T('GCP-4', 'No address at all', box([kind('AlloyDB', '1 cluster'), proxyOnly.replace('gc-in', '')]), 'gc-slim'),
    T('GCP-4', 'How an instance is reached', popIn([caHead(1), catalog({ t: 1, via: way('Through a proxy, 5434', 1), e: E(), sub: silent })], proxyPop), 'w2'),
    T('GCP-4', 'Cloud SQL’s certificate', `<div class="l-in d-rel" style="flex:1"><button class="btn focus l-self" aria-expanded="true">Direct, public 203.0.113.20 ${ic('down')}</button>${certPop}</div>`),
    wide('GCP-4', 'AlloyDB’s certificate, asked once for all', [alloy, `<li class="gc-row gc-note">${says(warn, 'This Mac does not trust the certificates of checkout-read and catalog-main.', 'Google’s list of AlloyDB does not say who signs them. Nothing was sent to them, also no password.', btn('Choose the certificate file…') + btn('Encrypted only') + '<span class="dim">Encrypted only: Tandem cannot tell whether the right server answers.</span>')}</li>`, ckHead('mix'), read({ t: 1, via: way('Direct, private 10.20.0.6'), e: E(), sub: sub(`${warn}<span class="mid">Waits for the certificate</span>`) })]),
    T('GCP-3', 'Every row refuses the password', `<div class="gc-box gc-push">${foot({ text: `<span class="bad">PostgreSQL refused this password for linh_ro on all 3.</span> Tandem tried once on each, so no role gets locked. Type it again.`, wrong: 1, focus: 'pw', main: 'Sign in again' })}</div>`, 'gc-narrow'),
    wide('GCP-3', 'One row refuses it, and gets its own', [sql, billing({ t: 1, via: way('Direct, public 203.0.113.20'), e: E(), sub: says(bad, 'PostgreSQL refused this password for linh_ro.', 'Tandem tried once. Type the role and password for this instance alone.', `<span class="mid">Role</span>${inp('Role for billing-db', 'billing_ro', { w: 120 })}<span class="mid">Password</span>${inp('Password for billing-db', 'xxxxxxxx', { w: 140, type: 'password', c: 'focus' })}${btn('Sign in to billing-db', { k: '↩' })}`) }), reports]),
    T('GCP-3', 'Nothing to open', box([sql, R({ name: 'reports-copy', more: 'PostgreSQL 15', t: 1, sub: says(warn, 'linh_ro may open no database here.', 'Sign in with another role, or untick it.', btn('Other role…')) })]), 'gc-slim'),
    T('GCP-3', 'The environment, and why', popIn([sql, billing({ t: 1, via: way('Direct, public 203.0.113.20'), e: E('“prod” in shop-prod', 'production', 1), sub: dbs([['billing', 1], ['postgres', 0]]) }), R({ name: 'reports-copy', more: 'PostgreSQL 15, asia-southeast1', kind: 'Replica of reports', t: 1, via: way('Direct, private 10.30.0.8'), e: E('you chose it', 'staging'), sub: dbs([['reports', 1], ['postgres', 0]]) })], envPop), 'w2'),
    T('GCP-3', 'Added without looking', box([kind('AlloyDB', '1 cluster'), R({ name: 'catalog-main', kind: '', t: 1, sub: says(warn, '10.24.0.9 gave no answer in 3 s.', 'It is added as catalog / products. Tandem asks for the password when you use it.', `<span class="dim">Database</span>${inp('Database', 'products', { w: 130, c: 'focus' })}`) })]), 'gc-slim')),
  rail('In the sidebar', 'What was added stands in a group named after the project.', 262,
    T('GCP-3', 'Three sources added', bare([['', 'right', 'db', 'prod-replica', 1], ...added.slice(4)])),
    T('GCP-5', 'The menu of the group', bare([['', 'right', 'db', 'prod-replica', 1], ...added.slice(4)], menu([['Look again in shop-prod…'], '-', ['Rename', k('⇧F6')], ['Ungroup', 'keeps 3'], ['Fold all others']], 'left:30px;top:94px;width:214px')).replace('t-grp "', 't-grp on"')),
    T('GCP-5', 'Gone, after Apply', bare([...added.slice(4, 7), src('checkout / payments'), goneLi('loyalty-old / points')], `<div class="t-foot"><b>loyalty-old is gone</b><p>Google no longer lists it in shop-prod. The source stays until you remove it.</p>${btn('Remove…')}</div>`).replace('>3</span>', '>4</span>')),
    T('GCP-5', 'Gone, in a folded group', bare([['', 'right', 'db', 'prod-replica', 1], grp('shop-prod', `<span class="r t-needs">${warn}1 gone</span>`), grp('test', 2)]))),
  group('Look again', 188,
    T('GCP-5', 'A source cannot be reached', mid('Nothing answers at 203.0.113.20:5432', 'billing-db / billing comes from the Google Cloud project shop-prod. Its address may have changed.', btn('Look again in shop-prod', { c: 'main' }) + btn('Try again'))),
    T('GCP-5', 'Nothing has changed', mid('Nothing has changed in shop-prod', 'All 6 sources are as Google lists them. There is nothing new.', btn('Close', { c: 'main' }) + btn('Read again'))),
    T('GCP-5', 'The network goes away', mid('Google could not be reached', 'Nothing was compared, and your sources are as they were.', btn('Try again', { c: 'main' }) + btn('Close'))),
    wide('GCP-5', 'Changes, and a new cluster ticked', [kind('New in the project', '1 cluster'), cluster('warehouse', 'AlloyDB 17, asia-southeast1', 1), R({ c: 'gc-in', name: 'warehouse-main', kind: 'Primary', t: 1, via: way('Direct, private 10.20.0.31'), e: E(), sub: dbs([['stock', 1], ['postgres', 0]]) })], foot({ text: '3 changes, and 1 source: <b>warehouse / stock</b>.', main: 'Apply 3 changes, add 1 source' }).replace('<div class="gc-foot">', '<div class="gc-foot" style="margin-top:auto">'))),
  group('When Google says no', 256,
    T('GCP-6', 'gcloud not found', `<div class="l-in"><div class="note e"><b>gcloud not found</b><span>Tandem asks Google through the Google Cloud CLI. Choose the file, or install it and look again.</span></div><table class="l-places"><tbody>${pathRows.map(([a, b], i) => `<tr><td class="${i > 1 ? 'mono' : ''}">${a}</td><td class="dim">${b}</td></tr>`).join('')}</tbody></table>${acts(btn('Choose file…', { c: 'main' }), btn('Look for it again'))}</div>`),
    no('GCP-6', 'No account', 'gcloud knows no account', `Sign in once in your terminal, then try again.${code('gcloud auth login')}`, cmd()),
    no('GCP-6', 'Login expired', 'Google Cloud login has expired', `Run this in your terminal, then try again.${code('gcloud auth login linh@example.com')}`, cmd()),
    no('GCP-6', 'No permission for either', 'linh@example.com may not see databases in shop-prod', `Ask for these roles in the project:${code('roles/alloydb.viewer<br>roles/cloudsql.viewer')}`, btn('Copy role names', { c: 'main' }) + btn('Try again')),
    no('GCP-6', 'Unknown project', 'Google does not know the project “shop-prd”', 'It does not exist, or linh@example.com has no role in it. Google does not say which.', btn('Another project', { c: 'main' }) + btn('Try again')),
    no('GCP-6', 'Too many requests', 'Google takes no more requests for shop-prod right now', 'Its limit holds for everybody who uses the project. It is over in about a minute.', btn('Try again', { c: 'main' })),
    no('GCP-6', 'gcloud is silent', 'gcloud gave no answer for 60 s', 'Tandem ended it. If it happens again, run the same command in your terminal to see what it waits for.', btn('Try again', { c: 'main' }) + btn('Copy gcloud command'))),
);

export { plist, field, pathRows, cmd, code };
export const screens = [google, again, states];
