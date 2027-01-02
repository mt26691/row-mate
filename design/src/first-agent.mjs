// The first agent: it is connected, reads and runs nothing. Modes here are Off and Draft only, later ones are in agents.mjs. Exports screens in the shape screens.mjs uses.
import { ic, A, env, btn, tick, sep, close, bar, safe, tools, grid, stat, zone, shell } from './lib.mjs';
import { orders, orderCols, facts, vnd } from './screens.mjs';
import { ed, t1, strip, menu, k, ask, tree, li, side, resBar, pane, human, oSql, T as tile, prog } from './data.mjs';
import { P, R, m, quiet, amber, table, row, back, steps, group } from './agents.mjs';

/* ---- pieces ---- */
// An agent's state in the title bar. It is a button and opens the Agents tab.
const state = (text, acts = '', mark = A) => `<button class="btn bare" title="Open Agents">${mark}<span>${text}</span></button>${acts}`;
const pause = btn('Pause agents', { i: 'pause', k: '⌘⇧.' }), resume = btn('Resume agents', { c: 'main', k: '⌘⇧.' });
const last = '<b>Claude Code</b> <span class="mid">last call 10:34</span>', none = state('<span class="dim">No agent connected</span>', '', '');
// What agents can do stands beside a source, and nothing stands there when it is off.
const DRAFT = '<span class="can" title="Agents see your tabs, the schema and results you load. They run nothing.">Draft</span>';
const draft = (html, ...names) => names.reduce((s, n) => s.replace(new RegExp(`(<span class="cut ">${n}</span>(?:<span class="env production" title="Production">PROD</span>)?)(</li>)`), `$1${DRAFT}$2`), html);
const sideA = (on = 'orders', ...names) => draft(side(on), ...(names.length ? names : ['prod-replica', 'staging-primary']).filter(Boolean));
const win = o => shell({ solo: 1, agent: state(last, pause), side: sideA(), status: stat('Connected', 'PostgreSQL 16.4', '34 rows, all loaded', '184 ms') + zone, ...o });
// What agents get from the result below. Its words are the whole state, the card behind it has the reason.
const gets = (text, open, quietly) => `<button class="btn bare" aria-expanded="${!!open}" title="What agents get from this result"><span class="${quietly ? 'mid' : 'agent'}">${text}</span>${ic('down')}</button>`;
const card = (title, body, foot = '', w = 440) => `<div class="pop f-card" role="dialog" aria-label="What agents get" style="width:${w}px"><div class="g-pad"><b>${title}</b>${body}</div>${foot ? `<div class="bar">${foot}</div>` : ''}</div>`;
const why = (rows, w = '128px') => `<div class="g-frame soft">${table([['Column', w], ['Why agents do not get it']], rows.map(([c, text]) => row([c.includes(' other') ? c : m(c), text], '', ['', 'wrap'])), 'tight')}</div>`;
const always = '<p class="mid">In every column, Tandem also replaces what looks like an email address, a card number, a login token or an API key, as far as it recognises it.</p>';
const openMasked = `<span class="grow"></span>${btn('Open masked columns')}`;
const agentCols = orderCols;
const orderTabs = o => strip(t1('orders by status', { on: 1, ...o }), t1('attempts for 8841'), t1('refunds today'));
// Values (EDIT-4) come later than the first agent, so the time stands in the text.
const sqlNow = oSql.map(([x, o]) => [x.replace(':since', "'2027-01-01 10:00:00+07'"), o]);
const ordersPane = (right, over = '') => pane(orderTabs(), `${tools()}${ed(sqlNow)}<div class="res">${resBar('Results', right)}${over}<div class="scroll">${grid(agentCols, orders)}</div></div>`);

/* ---- connecting ---- */
// One line, because not every shell waits for the end of a paste. In a folder that had an agent already, the new one takes its place.
const cmd = (token = 'tdm_••••••••••••', again) => `<pre class="codeb f-line">${again ? 'claude mcp remove tandem -s local; ' : ''}claude mcp add --transport http tandem http://127.0.0.1:7433/mcp --header "Authorization: Bearer ${token}"</pre>`;
const kinds = on => `<span class="seg">${['Claude Code', 'JSON with the address', 'JSON with a program'].map(n => `<span class="${n === on ? 'on' : ''}">${n}</span>`).join('')}</span>`;
const srcRow = (n, e, text, b) => `<li>${ic('db')}<span class="r">${n} ${env(e)}</span><span class="mid">${text}</span>${b}</li>`;
const srcs = `<ul class="pick">${srcRow('prod-replica', 'production', 'Off', btn('Let agents see it…'))}${srcRow('prod-primary', 'production', 'Off', btn('Let agents see it…'))}${srcRow('staging-primary', 'staging', 'Off', btn('Let agents see it'))}${srcRow('checkout_dev', 'local', 'Off', btn('Let agents see it'))}</ul>`;
const connect = `<section class="pane">${strip(t1('orders by status'), t1('Connect an agent', { on: 1, icon: '' }))}<div class="start"><div><h1>Connect an agent</h1><p class="mid" style="margin-top:4px">It can read what you let it see, and it cannot run anything. Each agent gets its own token, which you can revoke.</p></div>
  <label class="rowf" for="f-name" style="max-width:420px"><span>Name</span><input id="f-name" class="field" value="Claude Code"></label>
  <div><div class="r" style="margin-bottom:6px">${kinds('Claude Code')}<span class="grow"></span>${btn('Copy command', { c: 'main' })}</div>${cmd()}
  <p class="dim sm" style="margin-top:6px">Run it in a terminal, in the folder where you use Claude Code. It works only there. The full token is in the copied command and can be copied once. After you have run it, it also stands in the history of your shell.</p>
  <p class="dim sm">The agent exists once you have copied this. Until then you can close the page, and nothing is left.</p></div>
  <div><h2>What agents can see</h2><p class="mid" style="margin:2px 0 8px">Every source is off until you choose it. An agent does not even learn its name. Your choice holds for every agent, and you can change it later in the menu of a source. They get the results that you load from then on, with masked columns replaced. But <b>the text of your tabs is sent as you typed it</b>: an address in ${m("'a@example.com'")} reaches them.</p>${srcs}</div></div></section>`;

/* ---- the Agents tab ---- */
const clients = on => `<div class="g-frame">${table([['Name'], ['Last call', '104px'], ['Calls today', '86px', 'num'], ['Token from', '98px']], [
  row([`${A}<b>Claude Code</b>`, '10:34', '9', 'Today, 10:24'], on === 0 ? 'on' : '', ['', '', 'num']),
  row([`${P}<b>Payments terminal</b>`, '09:12', '4', '30 December'], '', ['', '', 'num'])])}</div><p class="mid">Two terminals that share a token look like one agent here. Give each its own.</p>`;
const server = `<div class="r" style="margin-top:10px"><h2 class="grow">MCP server</h2><span class="toggle on"><i></i>On</span></div><div class="rowf"><span>Port</span><span class="r"><input id="f-port" aria-label="Port" class="field mono" value="7433" style="width:84px">${btn('Change port')}</span></div><p class="mid">Listens on 127.0.0.1, so only programs on this Mac can reach it.</p>`;
const refused = why => `<b>Nothing.</b> ${why}`;
const callRows = [
  ['10:34', 'Read your result <b>orders by status</b>', '20 of 34 rows, email masked'],
  ['10:33', 'Read your result <b>refunds today</b>', refused('You loaded it before agents could see prod-replica.')],
  ['10:33', 'Read your tab <b>attempts for 8841</b>', 'Its text, as you typed it'],
  ['10:32', 'Read your result <b>total with tax</b>', '1 row, with_tax masked'],
  ['10:31', 'Read your result <b>orders by status</b>', refused('Tandem was still checking it.')],
  ['10:30', 'Read the columns of <b>payments</b>', '10 columns, none masked'],
  ['10:29', 'Searched the schema for “capture”', '3 names'],
  ['10:28', 'Asked for a source it cannot see', refused('It was told that there is none.')],
  ['10:26', 'Asked what you are looking at', 'prod-replica, 3 tabs'],
].map(c => row([`<span class="dim">${c[0]}</span>`, c[1], c[2]], '', ['', 'wrap', 'wrap']));
const detail = end => `<div class="r">${A}<h2 class="grow">Claude Code</h2>${btn('Revoke…')}</div>
  <label class="rowf" for="f-n2"><span>Name</span><input id="f-n2" class="field" value="Claude Code"></label>
  <div class="rowf"><span>Token</span><span class="r"><span class="grow mid">Created today, 10:24. Only its hash is kept.</span>${btn('New token…')}</span></div>${end}`;
const lastCalls = `<h2 style="margin-top:10px">Last calls</h2><div class="g-frame">${table([['Time', '56px'], ['What it asked'], ['What it got']], callRows, 'f-calls')}</div><p class="mid">The last 50, without any value. An agent is told the same reason as you.</p>`;
const agentsMain = (right, left = clients(0)) => `<section class="pane">${strip(t1('orders by status'), t1('attempts for 8841'), t1('Agents', { on: 1, icon: '' }))}<div class="form"><section><div class="r"><h2 class="grow">Connected agents</h2>${btn('Connect an agent', { c: 'main' })}</div>${left}${server}</section><section>${right}</section></div></section>`;

/* ---- masked columns ---- */
const maskLine = ([n, why]) => { const at = n.lastIndexOf('.'); return row([`<span class="f-two">${m(n.slice(at + 1))}<small class="mono mid">${n.slice(0, at)}</small></span>`, why, btn('Unmask…', { c: 'bare' })], '', ['', 'wrap', 'num']); };
const reasons = [
  ['public.customers.email', 'Name contains “email”'],
  ['public.customers.phone_2', 'Name contains “phone”'],
  ['public.customers.reach_by', 'Was called phone until 2 days ago. A mask stays when the name changes'],
  ['public.customers.search_text', 'Generated from customers.email'],
  ['public.refunds.bank_account', 'Masked by you, 4 days ago'],
  ['public.refunds_2026_12.bank_account', 'Its table is a part of refunds, where this column is masked'],
  ['reporting.daily_contacts.contact', 'Materialized view, made from customers.email'],
  ['support.customer_contact.contact', 'View, made from customers.email. View, made from customers.phone_2'],
  ['support.order_contacts.note', 'Tandem cannot tell what is in it, so agents get nothing of it'],
];
const maskTable = rows => `<div class="g-frame">${table([['Column', '320px'], ['Why'], ['', '92px']], rows.map(maskLine))}</div>`;
const newTable = quiet('New: refund_contacts.', 'Its column phone is masked, the others are not.', btn('Look at the columns'));
const masked = `<section class="pane">${strip(t1('orders by status'), t1('attempts for 8841'), t1('Masked columns, prod-replica', { on: 1, icon: '' }))}<div class="work production"><div class="tools"><span class="r">${ic('db')}prod-replica ${env('production')}</span><span class="grow"></span><span class="dim">Columns last checked 19 min ago</span>${btn('Check again')}</div>
  <div class="g-page"><div class="r"><div class="grow"><h2>Masked for agents</h2><p class="mid">You always see full values. In the place of a value from one of these columns, agents get ${m('[masked]')}, or ${m('[masked:email]')} where Tandem can say what it is.</p></div>${btn('Mask another column', { i: 'plus' })}</div>${newTable}
  <div class="r"><span class="field" style="width:280px">${ic('search')}<span class="dim">Filter by table or column</span></span><span class="seg"><span class="on">Masked</span><span>Unmasked by you</span><span>All columns</span></span><span class="grow"></span><span class="dim">9 columns</span></div>
  ${maskTable(reasons)}
  <p class="mid" style="max-width:none">Masked in every column: email addresses, card numbers, login tokens (JWT) and API keys, as far as Tandem recognises them by their form, and in JSON the values whose key has a sensitive name. This cannot be switched off.</p></div></div></section>`;

const emailCard = card('34 rows, 1 of 8 columns masked', `${why([['email', 'Name contains “email”'], ['7 others', 'As you see them']])}${always}`, openMasked);
const first = { id: 'first-agent', name: 'First agent, reads only', states: {
  'Beside your work': win({ main: ordersPane(gets('Agents: 1 column masked')) }),
  'What agents get': win({ main: ordersPane(gets('Agents: 1 column masked', 1), emailCard) }),
  'Connect an agent': win({ agent: none, side: side(''), status: stat('MCP server on 127.0.0.1:7433', 'No agent connected') + zone, main: connect }),
  'Agents and their last calls': win({ side: sideA(''), status: stat('MCP server on 127.0.0.1:7433', '2 agents, both called today') + zone, main: agentsMain(detail(lastCalls)) }),
  'Masked columns': win({ side: sideA('prod-replica'), status: stat('Connected', 'PostgreSQL 16.4') + zone, main: masked }),
  'Agents paused': win({ agent: state('<b>Agents paused</b>', resume, ''), main: ordersPane(gets('Agents: paused', 0, 1)) }),
  'Cannot be recorded': win({ agent: state('<b>Agents stopped</b>', '', ''), top: bar('<b>Agent activity cannot be recorded, so agents are stopped.</b><span>The disk is full. Free some space, then try again. Your own work goes on.</span>', btn('Show the file') + btn('Try again', { c: 'main' }), 'e'), main: ordersPane(gets('Agents: stopped', 0, 1)) }),
} };

/* ---- the states beside them ---- */
const t = (name, ids, body, c = '') => tile(ids, name, body, c);
const json = body => `<pre class="codeb">{
  "mcpServers": {
    "tandem": {
${body}
    }
  }
}</pre>`;
const jsonTile = (on, body, text) => `<div class="g-pad"><div class="r">${kinds(on)}<span class="grow"></span>${btn('Copy JSON', { c: 'main' })}</div>${json(body)}<p class="mid">${text}</p></div>`;
const serverLog = quiet('Server’s log', `To find masked columns, Tandem asks prod-replica how it reads your statement. That leaves the statement in the server’s log, because ${m('linh_ro')} may not switch it off.`);
const radio = (on, n, d) => `<li class="f-mode" role="menuitemradio" aria-checked="${on}"><span class="${on ? 'on' : ''} r"><span class="radio"></span></span><b>${n}</b><span class="mid">${d}</span></li>`;
const srcMenu = (mode, prod, hide) => `<div class="pop f-menu" role="menu" style="left:92px;top:34px"><ul><li role="menuitem">New tab here<span class="end">${k('⌘T')}</span></li><li role="menuitem">Read the schema again<span class="end">12 min ago</span></li><li class="d-rule"></li>
  <li class="d-head">What agents can do here</li>${radio(mode === 'Off', 'Off', 'They do not know this source')}${radio(mode === 'Draft', 'Draft', 'See your tabs and results, run nothing')}
  <li role="menuitemcheckbox" aria-checked="${!!hide}" class="${mode === 'Off' ? 'd-no' : ''}">${tick(hide)}Hide my tabs and results<span class="end">schema only</span></li><li role="menuitem">Masked columns…<span class="end">${prod ? '9, 1 new table' : '4'}</span></li>
  <li class="d-rule"></li><li role="menuitem">Edit…</li><li role="menuitem">Copy…</li><li role="menuitem">Group…<span class="end">${k('⌘G')}</span></li><li class="d-rule"></li><li role="menuitem">Remove…<span class="end">${k('⌫')}</span></li></ul></div>`;
const menuTile = (name, prod, mode, hide) => `<div class="g-chrome" style="position:relative;min-height:386px"><ul class="tree" style="width:256px;padding-top:8px">${draft(li(['', 'right', 'db', name, prod], name), mode === 'Draft' ? name : '-')}</ul>${srcMenu(mode, prod, hide)}</div>`;
// A piece of a result with the card open over it.
const piece = (cols, rows, text, body, { h = 250, quietly, top = '' } = {}) => `<div class="res" style="min-height:${h}px;position:relative">${resBar('Results', gets(text, 1, quietly))}${body}${top}<div class="scroll">${grid(cols, rows)}</div></div>`;
const num = { num: 1 }, mk = { masked: 1 };
const taxCols = [['id', 'int8', num], ['total_vnd', 'numeric', num], ['with_tax', 'numeric', { num: 1, masked: 1 }]], taxRows = [['8841', '458010', '503811'], ['8838', '2150011', '2365012'], ['8836', '89012', '97913']];
const contactCols = [['id', 'int8', num], ['mail', 'text', mk], ['mail_start', 'text', mk], ['captures', 'int8', num]], contactRows = [['8841', 'vy.tran@example.com', 'vy.', '2'], ['8838', 'bao.le@example.com', 'bao', '2'], ['8836', 'bao.le@example.com', 'bao', '2']];
const plain = orderCols.slice(0, 3).concat([orderCols[5]]).map(([n, ty, o = {}]) => [n, ty, { ...o, masked: 0 }]), plainRows = orders.slice(0, 6).map(r => [r[0], r[1], r[2], r[5]]);
const fresh = [['phone', 'Name contains “phone”', 1], ['recipient', 'Masked by you, just now', 1], ['id', 'Not masked'], ['refund_id', 'Not masked'], ['created_at', 'Not masked']];
// An email address stays masked wherever it stands, so the question does not promise the real values.
const unmask = (column, reason, copies, go, stay) => ask(`Unmask ${column} for agents?`, 'production', `<p>${reason}</p>${copies}${facts([['Agents get', 'The values as they are. Phone numbers, names and dates of birth too: Tandem does not recognise those'], ['Still masked', 'What looks like an email address, a card number, a login token or an API key, as far as Tandem recognises it'], ['Who', 'Every agent, also from results that are already open']])}<div class="note"><b>Cannot be taken back</b><span>You can mask it again at any time, but not undo what an agent has received.</span></div>`, btn(go, { c: 'big' }) + safe(stay));
const bars = rows => `<div class="f-bars">${rows.map(([when, h]) => `<div><p class="mid">${when}</p><span class="presence">${h}</span></div>`).join('')}</div>`;

const states = { id: 'first-agent-states', name: 'First agent, states', sheet: 1, states: { Default: `<div><h1>The first agent, which only reads</h1><p class="mid">Its modes are Off and Draft. It sees what you let it see and runs nothing. The windows are on the screen First agent.</p></div>${[
  group('g-two', [
    t('Another client, by address', 'AGT-1', jsonTile('JSON with the address', `      "type": "http",
      "url": "http://127.0.0.1:7433/mcp",
      "headers": { "Authorization": "Bearer tdm_••••••••••••" }`, 'For a client that calls an address. If you change the port, change it there too.')),
    t('Another client, by program', 'AGT-1', jsonTile('JSON with a program', `      "command": "/Applications/Tandem.app/Contents/Resources/bin/tandem",
      "args": ["mcp"],
      "env": { "TANDEM_TOKEN": "tdm_••••••••••••" }`, 'For a client that can only start a program. It finds the port by itself, and says “Open Tandem, then try again” while Tandem is closed.')),
  ], 'Connecting') ,
  group('g-three', [
    t('Copied, waiting', 'AGT-1', back('Connect Claude Code', `${cmd('<span class="dim">hidden</span>')}<p>Copied 8 s ago. The full token is in your clipboard now, and a clipboard manager may keep it. It cannot be copied again. If you lost it, make a new one. The old one stops working then.</p>`, `<span class="r grow">${ic('clock')}Waiting for the first call</span>${btn('Make a new token')}`)),
    t('Connected, with nothing to see yet', 'AGT-1, AGT-4', back('Claude Code is connected', `<p class="r">${ic('ok')}<span>Its last call came 4 s ago.</span></p><ul class="pick">${srcRow('prod-replica', 'production', '', btn('Let agents see it…'))}${srcRow('staging-primary', 'staging', '', btn('Let agents see it'))}</ul><p class="mid">You can also do this later, in the menu of a source.</p>`, `<span class="grow"></span>${btn('Connect another')}${btn('Go to your tabs')}`)),
    t('A call came, with another token', 'AGT-1, AGT-2', back('No call from Claude Code yet', `${quiet('A program called with a token that Tandem does not know,', '12 s ago.')}${steps(['Did you run the copied command in the folder where you use Claude Code? It works only there.', 'An older entry may still be there. Make a new token. The command for it takes the place of that entry.', 'Start Claude Code again. It looks for servers when it starts.'])}`, `<span class="r grow">${ic('clock')}Still waiting, 0:52</span>${btn('Make a new token')}`)),
    t('A second one of the same kind', 'AGT-1, AGT-2', back('Connect another agent', `<label class="rowf" for="f-n3"><span>Name</span><input id="f-n3" class="field focus" value="Claude Code 2"></label><p>Claude Code is connected already. This one gets its own token and its own name.</p><p><b>One folder has one agent.</b> In a folder that has one already, this takes its place. A Git repository is one folder, with all its worktrees.</p>${cmd(undefined, 1)}<p class="mid">It first removes the entry ${m('tandem')} of this folder. If there is none, Claude Code says so, and the rest works all the same.</p>`, `<span class="grow"></span>${btn('Copy command', { c: 'main' })}`)),
    t('What masking does not cover', 'AGT-12', back('What agents will see', `<ul class="checks"><li>${ic('ok')}<span><b>Results, errors, names and comments:</b> what is masked is replaced before it leaves.</span></li><li><span class="warn">${ic('warn')}</span><span><b>The text of your tabs:</b> sent as you typed it. An address in ${m("'a@example.com'")} reaches them.</span></li></ul>`, '')),
    t('Statements stay in the server’s log', 'AGT-1, SAFE-1', back('What stays in the log of a server', `<p>To find masked columns, Tandem asks the server how it reads your statement. That leaves the statement in the server’s log, with the values in it, unless the role of the source may set ${m('log_min_messages')}.</p><div><div class="r" style="margin-bottom:6px"><span class="grow mid">An administrator of the server can allow it, from PostgreSQL 15 on:</span>${btn('Copy')}</div><pre class="codeb">GRANT SET ON PARAMETER log_min_messages
  TO linh_ro;</pre></div>`, '')),
  ]),
  group('g-three', [
    t('Menu of a source, off', 'AGT-4, AGT-12', menuTile('staging-primary', 0, 'Off')),
    t('Menu of a source on production', 'AGT-4, AGT-12', menuTile('prod-replica', 1, 'Draft')),
    t('Only the schema is left', 'AGT-12', menuTile('prod-replica', 1, 'Draft', 1)),
    t('Question on production', 'AGT-4', ask('Let agents see prod-replica?', 'production', `<p>Every agent, from now on. They run nothing. They see:</p>${facts([['Results you load', 'Masked columns are replaced, the rest has its real values'], ['Your tabs here', 'Their text as you typed it, values too'], ['The schema', 'Names, types, comments'], ['The server’s log', 'Keeps your statements, unless linh_ro may set log_min_messages']])}<div class="note"><b>Cannot be taken back</b><span>You can switch it off at any time, but not undo what an agent has received.</span></div>`, btn('Let agents see it', { c: 'big' }) + btn('Masked columns…', { c: 'big' }) + safe('Keep it off'))),
    t('Off again', 'AGT-4', `${bar('<b>Agents no longer see prod-replica.</b><span>What they have received cannot be taken back.</span>', close('Hide this message'))}<div class="res" style="min-height:210px">${resBar('Results', '')}<div class="scroll">${grid(plain, plainRows)}</div></div>`),
    t('Off again, with another label or address', 'AGT-4, SAFE-1', `${bar('<b>Agents no longer see staging-primary.</b><span>The columns that you had unmasked are masked again. What they have received cannot be taken back.</span>', close('Hide this message'))}`),
  ], 'Which sources agents see'),
  group('g-two', [
    t('Made from a masked column', 'AGT-12, SAFE-1', piece(contactCols, contactRows, 'Agents: 2 columns masked', card('3 rows, 2 of 4 columns masked', why([['mail', `Is ${m('public.customers.email')}`], ['mail_start', `Made from ${m('public.customers.email')}`], ['2 others', 'As you see them']]) + always, openMasked), { h: 330 })),
    t('A part of the statement is not known', 'AGT-12, SAFE-1', piece(taxCols, taxRows, 'Agents: 1 column masked', card('3 rows, 1 of 3 columns masked', why([['with_tax', `Tandem does not know what ${m('price_with_tax(numeric)')} reads`], ['2 others', 'As you see them']]) + '<p class="mid">What Tandem cannot follow is masked. Your own rows are complete.</p>' + always, openMasked), { h: 350 })),
    t('Nothing of the statement is known', 'AGT-12, SAFE-1', piece(plain.map(([n, ty, o]) => [n, ty, { ...o, masked: 1 }]), plainRows, 'Agents: every column masked', card('Agents get names and types, and no value', '<p>Tandem cannot follow this statement, so it cannot tell which columns come from masked ones. Your own rows are complete.</p><p class="mid">Tandem does not know this part of SQL: recursive query.</p><p class="mid">Written in a simpler way, it may be known. Then run it again.</p>'))),
    t('Loaded before agents could see the source', 'AGT-12', piece(plain, plainRows, 'Agents: not shared', card('Loaded before agents could see prod-replica', '<p>Agents get nothing of it. Run it again to share it.</p>', `<span class="grow"></span>${btn('Run again', { k: '⌘↩' })}`, 380), { quietly: 1 })),
    t('Still being checked', 'AGT-12', piece(plain, plainRows, 'Agents: checking', card('Tandem checks which columns are masked', '<p>Until it knows, agents get nothing of this result. Your rows do not wait for it. Usually this takes less than a second.</p>', '', 380), { quietly: 1 })),
    t('The check failed', 'AGT-12', piece(plain, plainRows, 'Agents: not shared', card('This result could not be checked', '<p>Tandem got no answer from the server. Agents get nothing of it. Your rows are complete.</p>', `<span class="grow"></span>${btn('Check again')}`, 380), { quietly: 1 })),
    t('Hidden by you', 'AGT-12', piece(plain, plainRows, 'Agents: not shared', card('You hide your tabs and results here', '<p>Agents see only the schema of prod-replica.</p>', `<span class="grow"></span>${btn('Share tabs and results')}`, 380), { quietly: 1 })),
    t('No column is masked', 'AGT-12', piece(plain, plainRows, 'Agents: no column masked', card('34 rows, no column masked', `<p>Agents get every column as you see it.</p>${always}`, openMasked))),
    t('Rows of an earlier run', 'AGT-12', piece(plain, plainRows, 'Agents: not shared', card('These rows are from an earlier run', '<p>Agents get only the newest result of a tab, and that one has no rows.</p>', '', 380), { quietly: 1 })),
    t('Its last calls: every reason', 'AGT-4, AGT-12, SAFE-2', `<div class="g-frame f-all">${table([['What it asked', '44%'], ['What it got']], [
      ['Read your result <b>refunds today</b>', refused('You loaded it before agents could see prod-replica.')],
      ['Read your result <b>orders by status</b>', refused('Tandem was still checking it.')],
      ['Read your tab <b>attempts for 8841</b>', refused('You hide your tabs and results on prod-replica.')],
      ['Asked for a source it cannot see', refused('It was told that there is none.')],
      ['Read your result <b>failed captures</b>', refused('Its rows are no longer in memory.')],
      ['Read the columns of <b>customers</b>', refused('The columns of prod-replica could not be read.')],
      ['Read your error in <b>retry queue</b>', '22P02, in Tandem’s words. The server’s can hold values.'],
      ['Called 3 times', refused('You had paused agents.')],
    ].map(c => row(c, '', ['wrap', 'wrap'])), 'f-calls')}</div>`),
  ], 'What agents get from a result of yours'),
  group('g-two', [
    t('A new table', 'SAFE-1', `<div class="g-pad" style="flex:1"><div><h2>New: refund_contacts.</h2><p class="mid">Mask what agents should not get. The rest stays visible to them, and Tandem does not ask about these tables again.</p></div><div class="g-frame soft">${table([['Column', '170px'], ['Why'], ['', '92px']], fresh.map(([n, text, on]) => row([m(n), on ? text : `<span class="mid">${text}</span>`, btn(on ? 'Unmask…' : 'Mask', { c: 'bare' })], '', ['', '', 'num'])), 'tight')}</div><p class="mid">Masked by their name at once, without you: email, phone, token and others. This question is about the rest, and it waits for you in the list of masked columns.</p></div><div class="bar"><span class="grow"></span>${btn('Leave the rest visible')}</div>`),
    t('The columns were not read yet', 'SAFE-1', `<div class="g-pad" style="flex:1"><h2>Masked for agents</h2>${quiet('The list of columns of prod-replica could not be read.', 'Until it is, agents get nothing from this source.', btn('Try again'))}<p class="mid">Below is the list from before, yesterday. It is not used, because a new column could be missing in it.</p></div>`),
    t('Unmasking a copy', 'SAFE-1', unmask('support.customer_contact.mail', 'View, made from customers.email.', `<p>${m('public.customers.email')} itself stays masked.</p>`, 'Unmask mail', 'Keep it masked')),
    t('Unmasking a column that has copies', 'SAFE-1', unmask('public.customers.email', 'Name contains “email”.', `<p>Its 3 copies are unmasked with it:<br>${['public.customers.search_text', 'reporting.daily_contacts.contact', 'support.customer_contact.mail'].map(m).join('<br>')}</p>`, 'Unmask email and its 3 copies', 'Keep them masked')),
    t('Unmasking while the columns cannot be read', 'SAFE-1', unmask('public.customers.phone', 'Name contains “phone”.', `<p>Its copy is unmasked with it:<br>${m('support.customer_contact.mail_or_phone')}</p><p>The columns could not be read again, so a copy can be missing here. It is unmasked too.</p>`, 'Unmask phone and its copy', 'Keep them masked')),
    t('Unmasking before the columns were read once', 'SAFE-1', `<div class="g-pad" style="flex:1"><h2>Masked for agents</h2>${quiet('The columns are being read.', 'Until that is done, agents get nothing from this source.')}${quiet('You cannot unmask a column yet.', 'Tandem has not read the columns of prod-replica, so it does not know which copies would be unmasked too. Until then, agents get nothing from this source.')}</div>`),
  ], 'Masked columns'),
  group('g-two', [
    t('The title bar, in every state', 'AGT-1, AGT-3, AGT-5', bars([
      ['Nobody yet', none],
      ['Connected, every source is off', state('<b>Claude Code</b> <span class="mid">sees no source</span>', pause)],
      ['The one that called last. Its time, never what it does: a read is over at once', state(last, pause)],
      ['More than one', state('<b>Payments terminal</b> <span class="mid">last call 10:42, 2 agents</span>', pause, P)],
      ['You paused them, also after a restart', state('<b>Agents paused</b>', resume, '')],
      ['The audit log cannot be written', state('<b>Agents stopped</b>', '', '')],
      ['The port is taken, or you switched the server off', state('<b>Agents cannot connect</b>', '', '')]])),
    t('Wrong tokens', 'AGT-2, AGT-3', `<div class="g-pad" style="flex:1">${amber('Wrong token, 10 times', 'Between 10:43 and 10:44, from a program on this Mac. Further ones are slowed down. Agents with a valid token are not.', btn('Dismiss'))}<b>What to check</b>${steps(['Did you make a new token or revoke an agent? You revoked Report script at 10:41. Its terminal may still use the old token.', 'If not, another program is guessing. Switch the server off and look at what runs.'])}</div>`),
    t('Revoking', 'AGT-2', back('Revoke Claude Code?', `<ul class="checks"><li>${ic('x')}<span><b>Ends at once:</b> its token. Its next call is refused like one from a stranger.</span></li><li>${ic('ok')}<span><b>Stays:</b> your tabs, your results, other agents, and the list of its calls.</span></li></ul><p class="mid">What it has received cannot be taken back. To let it in again, connect it as a new agent.</p>`, `${btn('Revoke Claude Code')}${btn('Keep it connected', { c: 'focus', k: 'Esc' })}`)),
    t('A new token', 'AGT-2', back('Make a new token for Claude Code?', `<p>The old one stops working at once. Claude Code cannot call until you run the new command in its terminal.</p><p class="mid">Its name and the list of its calls stay.</p>`, `${btn('Make a new token')}${btn('Keep the old one', { c: 'focus', k: 'Esc' })}`)),
  ], 'Agents that come and go'),
].join('')}` } };

export const screens = [first, states];
