// Agent, approval, safety, notes. Export screens in the shape screens.mjs uses: { id, name, sheet?, states: { name: html } }.
import { esc, ic, who, H, A, env, btn, off, close, tick, bar, safe, veil, sql, editor, grid, tab, tabs, source, tools, paramRow, notice, send, rtabs, sidebar, feedItem, panel, shell, stat, budget } from './lib.mjs';
import { orders, orderCols, feed, activity, attempts, attemptCols, facts, reject, upd, mid, tile } from './screens.mjs';

// More agents, so that terminals can be told apart.
const P = who('a', 'P', 'Payments terminal'), R = who('a', 'R', 'Report script'), Cl = who('a', 'Cl', 'Claude Code'), Co = who('a', 'Co', 'Code review');
const m = t => `<span class="mono">${t}</span>`;
const code = t => `<pre>${sql(t)}</pre>`;
const quiet = (b, t, a = '') => `<div class="note g-quiet ${a ? 'g-act' : ''}"><b>${b}</b><span class="grow">${t}</span>${a}</div>`;
const amber = (b, t, a = '') => `<div class="note ${a ? 'g-act' : ''}"><b>${b}</b><span class="grow">${t}</span>${a}</div>`;
const red = (b, t) => `<div class="note e"><b>${b}</b><span>${t}</span></div>`;
const sep = '<span class="sep" style="margin:0 4px"></span>';
const more = t => `<span class="more">${t}</span>`, said = t => `<span class="more q">“${t}”</span>`;
const acts = (t, b) => `<span class="more r"><span class="grow">${t}</span>${b}</span>`;
const list = items => `<ul class="feed">${items.map(([c, ...r]) => feedItem(...r, c)).join('')}</ul>`;

// cols: [name, width, class]
const table = (cols, rows, c = '') => `<table class="g-tb ${c}"><thead><tr>${cols.map(([n, w, k = '']) => `<th class="${k}"${w ? ` style="width:${w}"` : ''}>${n}</th>`).join('')}</tr></thead><tbody>${rows.join('')}</tbody></table>`;
const row = (cells, c = '', cls = []) => `<tr class="${c}">${cells.map((x, i) => `<td class="${cls[i] || ''}">${x}</td>`).join('')}</tr>`;
const card = ({ by = A, title, e = 'staging', body, foot = '', after = '', c = '' }) => `<div class="card ${c}"><header>${by}<h3 class="grow">${title}</h3>${e ? env(e) : ''}</header><div class="in">${body}</div>${after}${foot ? `<footer>${foot}</footer>` : ''}</div>`;
// top: a whole toolbar from tools(), or what goes into one.
const pane = (tb, e, top, body, over = '') => `<section class="pane">${tabs(...tb)}<div class="work ${e === 'production' ? 'production' : 'other'}">${top.startsWith('<div class="tools">') ? top : `<div class="tools">${top}</div>`}${body}</div>${over}</section>`;
const decide = (run, k = '⌃⌘R') => `${btn(run, { c: 'main big', k })}${btn('Edit first', { c: 'big' })}${sep}${reject}`;
const decided = `<div class="sec">Decided today</div>${list([
  ['', A, 'Create an index on staging-primary', '09:58', more('Expired after 30 minutes, nothing ran')],
  ['', A, 'Delete 12 test orders on staging-primary', '09:20', more(`${H} You rejected it`) + said('Keep them, QA is using them.')],
  ['', A, 'Update 1 row in <b>feature_flags</b> on staging-primary', '09:04', more(`${H} You committed it, 1 row`)]])}`;
const connected = (...a) => stat('Connected', 'PostgreSQL 16.4', ...a) + budget;

/* ---- APR-5 masked read ---- */
const maskedSql = `SELECT o.id, c.phone, substr(c.email, 1, 3) AS email_start,
       count(p.id) AS captures
FROM orders o
JOIN customers c ON c.id = o.customer_id
JOIN payments p ON p.order_id = o.id AND p.status = 'captured'
WHERE c.email <> 'qa@example.com'
GROUP BY o.id, c.id
HAVING count(p.id) > 1
ORDER BY o.id DESC;`;
const uses = t => t.replace('substr(c.email, <span class="n">1</span>, <span class="n">3</span>)', '<span class="g-use">$&</span>').replace(/c\.email &lt;&gt; <span class="s">.*?<\/span>/, '<span class="g-use">$&</span>').replace('c.phone,', '<span class="g-use">c.phone</span>,');
const maskTabs = (name, badge) => [tab('h', 'orders by status'), tab('a', name, { on: 1, badge }), tab('h', 'checkout-api errors', { icon: 'logs' })];
const maskedCard = card({ title: 'Claude Code wants values from a masked column', e: 'production', body: `
  ${amber('Values leave this app', 'Claude Code will receive values made from <b class="mono" style="color:inherit">customers.email</b>, up to 200 rows. Nothing in the database changes.')}
  <pre>${uses(sql(maskedSql))}</pre>
  <div class="g-frame">${table([['Masked column', '140px'], ['Where it is used'], ['Claude Code receives', '230px']], [
    row([m('customers.email'), `Made into ${m('email_start')}`, 'The first 3 characters']),
    row([m('customers.email'), 'In a condition', 'No values, only which rows match']),
    row([m('customers.phone'), 'Shown as it is', `${m('[masked:phone]')}`])], 'tight')}</div>
  ${facts([['Source', `prod-replica, as your role ${m('linh_ro')}. No agent role yet.`], ['Valid for', 'This one run. The same statement asks again.'], ['Reason given', '“The start of the address shows whether one person ordered twice from two accounts.”']])}`,
  foot: decide('Run and send the values') });
const sentCols = [['id', 'int8', { num: 1 }], ['phone', 'text', { masked: 1 }], ['email_start', 'text <span class="agent" title="Claude Code received these values for this run">sent to agent</span>'], ['captures', 'int8', { num: 1 }]];
const sentRows = [['8841', '0900 000 041', 'vy.', '2'], ['8838', '0900 000 027', 'bao', '2'], ['8836', '0900 000 027', 'bao', '2']];
const byAgent = (t, edge = {}) => editor(t.split('\n').map((l, i) => [l, { in: 1, by: 'a', ...(edge[i] || {}) }]));
const refusedSql = 'SELECT order_id, contact, last_seen\nFROM support.order_contacts\nWHERE order_id = 8841;';
const maskedRead = {
  id: 'masked-read', name: 'Masked read', states: {
    'Waiting for approval': shell({ doing: 'waiting for your approval', side: sidebar('customers'), status: connected('Waiting for you', 'Revision 2, by Claude Code'),
      main: pane(maskTabs('charged twice today', 'needs approval'), 'production', `${source('prod-replica', 'production')}<span class="grow"></span><span class="dim">Editing the text cancels this request.</span>`, `<div class="scroll">${maskedCard}</div>`),
      right: panel('Approvals', list([['live', A, '<b>Read values from a masked column on prod-replica</b>', '10:47', more('Changes nothing. Waiting 0:12.')]]) + decided, 1) }),
    'Values sent': shell({ doing: 'idle', side: sidebar('customers'), status: connected('3 rows, all loaded', '340 ms', 'Revision 2, by Claude Code'),
      main: pane(maskTabs('charged twice today', ''), 'production', tools({ right: send }),
        `${byAgent(maskedSql)}<div class="res">${rtabs('Results', `<span class="r">${H}<span>You let Claude Code read <b>email_start</b> in this run</span></span>`)}<div class="scroll">${grid(sentCols, sentRows)}</div></div>`),
      right: activity([
        ['live', A, 'Ran a query on <b>customers</b>, 3 rows', '10:48', more('Received 3 rows with values made from email. Phone stayed masked.')],
        ['', H, 'You let Claude Code read values from <b>customers.email</b>', '10:48', more('For one run on prod-replica')],
        ['', A, 'Asked for values from a masked column', '10:47', said('The start of the address shows whether one person ordered twice from two accounts.')], ...feed.slice(1, 5)]) }),
    'Refused': shell({ doing: 'idle', side: sidebar('prod-replica'), status: connected('Not run', 'Revision 1, by Claude Code'),
      main: pane(maskTabs('contacts for 8841', 'refused'), 'production', tools({ right: send }),
        `${byAgent(refusedSql)}<div class="res">${rtabs('Results', '')}<div class="start" style="padding:24px 28px;justify-content:start;grid-template-columns:minmax(0,600px);gap:12px;font-size:12px"><h2>Claude Code was not allowed to run this</h2>
        <p>The view ${m('support.order_contacts')} reads the masked column ${m('customers.email')} through the function ${m('contact_line')}. Tandem cannot look inside that function, so it cannot tell whether an address would reach Claude Code.</p>
        <p class="mid">You can run it yourself and see everything. If Claude Code then reads your result, ${m('contact')} and ${m('last_seen')} stay masked.</p>
        <div class="r">${btn('Run it yourself', { c: 'main', k: '⌘↩' })}${btn('See masking rules')}</div></div></div>`),
      right: activity([
        ['live', A, 'Was not allowed to read <b>support.order_contacts</b>', '10:52', more('Claude Code was told: masked values may pass through a function that cannot be checked.')],
        ['', A, 'Opened <b>contacts for 8841</b>', '10:52', said('Looking for who reported the double charge.')], ...feed.slice(1, 6)]) }),
  },
};

/* ---- APR-2 several requests, AGT-5 paused ---- */
const voidSql = "UPDATE payments\nSET status = 'refund_pending', updated_at = now()\nWHERE id = 9128\n  AND order_id = 8841;";
const queue = (paused) => panel('Approvals', list([
  ['', A, '<b>Commit 37 rows on staging-primary?</b>', '10:41', more(paused ? 'The countdown goes on while agents are paused. Rolls back in 0:48.' : 'Rolls back on its own in 1:12.')],
  ['live', A, '<b>Update payments on staging-primary</b>', '10:42', more(paused ? 'About 1 row. Cannot run while agents are paused.' : 'About 1 row. Waiting for the open transaction.')],
  ['', P, '<b>Delete orders on staging-primary</b>', '10:42', more(paused ? 'About 3 rows. Cannot run while agents are paused.' : 'About 3 rows. Waiting for the open transaction.')],
  ['', A, '<b>Read values from a masked column on prod-replica</b>', '10:42', more(paused ? 'Cannot run while agents are paused.' : 'Changes nothing. Ready for you.')]]) + decided, 4);
const requestCard = note => card({ title: 'Claude Code wants to change data', body: `${note}${code(voidSql)}
  ${facts([['Changes', `About <b>1 row</b> in ${m('public.payments')}, estimated by the planner`], ['Source', `staging-primary, as role ${m('tandem_agent')}`], ['Statement', 'UPDATE with a WHERE clause'], ['Expires', 'At 11:12. Its text stays in this tab.'], ['Reason given', '“Trying the fix for order 8841 on staging before you do it on production.”']])}
  <p class="mid">It runs in a transaction. You see the changed rows first, then commit or roll back.</p>`,
  foot: `${off(btn('Run, then ask to commit', { c: 'main big', k: '⌃⌘R' }))}${btn('Edit first', { c: 'big' })}${sep}${reject}` });
const requestTabs = left => [tab('a', 'release stuck orders', { badge: `not committed, ${left}` }), tab('a', 'second capture of 8841', { on: 1, badge: 'needs approval' })];
const requestMain = (left, note) => pane(requestTabs(left), 'staging', `${source('staging-primary', 'staging')}<span class="grow"></span><span class="dim">Editing the text cancels this request.</span>`, `<div class="scroll">${requestCard(note)}</div>`);
const requests = {
  id: 'requests', name: 'Several requests', states: {
    'One transaction open': shell({ doing: 'waiting for you, 4 requests', follow: false, side: sidebar('staging-primary'), status: connected('Waiting for you', 'Revision 1, by Claude Code'), right: queue(),
      main: requestMain('1:12', quiet('Waiting for the open transaction', 'Commit or roll back “release stuck orders” first.', btn('Go to the tab'))) }),
    'Agents paused': shell({ paused: true, side: sidebar('staging-primary'), status: connected('Agents paused', 'Revision 1, by Claude Code'), right: queue(1),
      main: requestMain('0:48', quiet('You paused agents', 'This request stays, but cannot run until you resume. Edit first and Reject still work.')) }),
  },
};

/* ---- AGT-2 connected agents, AGT-3 server ---- */
const clients = (on, now = '10:44, running') => `<div class="g-frame">${table([['Name'], ['Last call', '104px'], ['Calls today', '86px', 'num'], ['Token from', '98px']], [
  row([`${A}<b>Claude Code</b>`, now, '63', '28 December'], on === 0 ? 'on' : '', ['', '', 'num']),
  row([`${P}<b>Payments terminal</b>`, '10:42', '12', on === 1 ? 'Today, 10:45' : 'Today, 08:50'], on === 1 ? 'on' : '', ['', '', 'num']),
  row([`${R}<b>Report script</b>`, '30 December', '0', '12 December'], '', ['', '', 'num'])])}</div>
  <p class="mid">Two terminals that share a token look like one agent here. Give each its own.</p>`;
const server = (body = `<div class="rowf"><span>Port</span><span class="r"><input id="g-port" aria-label="Port" class="field mono" value="7433" style="width:84px">${btn('Change port')}</span></div><p class="mid">Listens on 127.0.0.1, so only programs on this Mac can reach it.</p>`, on = 1) =>
  `<div class="r" style="margin-top:10px"><h2 class="grow">MCP server</h2><span class="toggle ${on ? 'on' : ''}"><i></i>${['Off', 'On', 'On, but not running'][on]}</span></div>${body}`;
const agentDetail = (token, end) => `<div class="r">${A}<h2 class="grow">Claude Code</h2></div>
  <label class="rowf" for="g-name"><span>Name</span><input id="g-name" class="field" value="Claude Code"></label>
  <div class="rowf"><span>Token</span><span class="r"><span class="grow mid">Created 28 December. Only its hash is kept, so it cannot be shown again.</span>${btn('New token')}</span></div>${token}
  <div class="rowf"><span>Now</span><span>Running a query on <b>payment_attempts</b></span></div>
  <div class="rowf"><span>Today</span><span class="r"><span class="grow">41 reads, 3 writes you decided, 2 refused</span>${btn('Show in audit log')}</span></div>
  <h2 style="margin-top:10px">Where it can work</h2><div class="g-frame">${table([['Source'], ['Mode', '170px']], [['db', 'prod-replica', 'production', 'Read'], ['db', 'staging-primary', 'staging', 'Write with approval'], ['logs', 'checkout-logs', 'production', 'Read']].map(([i, n, e, k]) => row([`<span class="r">${ic(i)}${n} ${env(e)}</span>`, k])))}</div>
  <p class="mid">The mode belongs to the source and is the same for every agent.</p>${end}`;
const agentsPane = (left, right, badge = 'running') => `<section class="pane">${tabs(tab('h', 'orders by status'), tab('a', 'attempts for 8841', { badge }), tab('h', 'Agents', { on: 1, icon: '' }))}<div class="form"><section>${left}</section><section>${right}</section></div></section>`;
const agentsHead = `<div class="r"><h2 class="grow">Connected agents</h2>${btn('Connect an agent', { c: 'main' })}</div>`;
const agentsShell = (left, right, o = {}) => shell({ doing: 'running a query on payment_attempts', follow: false, side: sidebar(''), status: stat('MCP server on 127.0.0.1:7433', '3 agents, 2 called today') + budget, main: agentsPane(left, right, o.badge), ...o });
const agents = {
  id: 'agents', name: 'Connected agents', states: {
    'List': agentsShell(agentsHead + clients(0) + server(), agentDetail('', `<div class="r" style="margin-top:6px">${btn('Revoke…', { c: 'big' })}<span class="mid">Ends its work at once and refuses its next call.</span></div>`)),
    'Revoke': agentsShell(agentsHead + clients(0) + server(), agentDetail('', `<div class="g-frame"><div class="g-pad"><h2>Revoke Claude Code?</h2><ul class="checks"><li>${ic('stop')}<span><b>Ends now:</b> its running query on payment_attempts</span></li><li>${ic('x')}<span><b>Cancelled:</b> 2 requests that wait for your approval</span></li><li>${ic('clock')}<span><b>Stays for you:</b> 37 rows on staging-primary, waiting for commit</span></li><li>${ic('ok')}<span><b>Stays:</b> its tabs, results and notes</span></li></ul><div class="r">${btn('Revoke and end its query')}${btn('Keep it connected', { c: 'focus', k: 'Esc' })}</div></div></div>`)),
    'New token': agentsShell(agentsHead + clients(1) + server(), `<div class="r">${P}<h2 class="grow">New token for Payments terminal</h2></div>
      ${amber('Copy it now', 'Once you leave this page the token cannot be shown again.')}
      <div><div class="r" style="margin-bottom:6px"><span class="seg"><span class="on">Claude Code</span><span>Other client, JSON</span></span><span class="grow"></span>${btn('Copy command', { c: 'main' })}</div>
      <pre class="codeb f-line">claude mcp remove tandem -s local; claude mcp add --transport http tandem http://127.0.0.1:7433/mcp --header "Authorization: Bearer tdm_••••••••••••"</pre><p class="dim sm" style="margin-top:6px">The copied command contains the full token.</p></div>
      <p class="mid">The old token stopped working at 10:45. Run this in a terminal, in the folder where Payments terminal works.</p><div class="r">${ic('clock')}<span class="grow">Waiting for the first call with the new token</span>${btn('Done')}</div>`),
    'Wrong tokens': agentsShell(agentsHead + amber('Wrong token, 10 times', 'Between 10:43 and 10:44, from a program on this Mac. Further ones are slowed down. Agents with a valid token are not.', btn('Dismiss')) + clients(0) + `<div class="g-pad g-frame"><b>What to check</b><ul class="checks"><li>1.<span>Did you make a new token or revoke an agent? Then a terminal still uses the old one.</span></li><li>2.<span>If not, another program is guessing. Turn the server off and look at what runs.</span></li></ul></div>` + server(), agentDetail('', `<div class="r" style="margin-top:6px">${btn('Revoke…', { c: 'big' })}<span class="mid">Ends its work at once and refuses its next call.</span></div>`)),
    'Port taken': agentsShell(agentsHead + clients(-1, '10:44') + server(`<div class="rowf"><span>Port</span><span class="r"><input id="g-port2" aria-label="Port" class="field mono" value="7434" style="width:84px">${btn('Use this port', { c: 'main' })}${btn('Try 7433 again')}</span></div>
      <p style="color:var(--error)">7433 is used by another program.</p>`, 2), `<h2>After you change the port</h2><p class="mid">Agents that were set up with the address need the new one. The ${m('tandem mcp')} bridge finds the port by itself.</p>
      <div class="g-frame">${table([['Agent'], ['Connects by', '104px'], ['', '152px']], [row([`${A}<b>Claude Code</b>`, 'Address', btn('Copy new address')], '', ['', '', 'num']), row([`${P}<b>Payments terminal</b>`, m('tandem mcp'), '<span class="mid">Nothing to do</span>'], '', ['', '', 'num']), row([`${R}<b>Report script</b>`, 'Address', btn('Copy new address')], '', ['', '', 'num'])])}</div>
      <p class="mid">Put it where the old address stands. The tokens stay the same.</p>`, { badge: '', doing: '', status: stat('MCP server is not running', 'Port 7433 is taken') + budget, top: bar('<b>Port 7433 is used by another program, so agents cannot connect.</b><span>Your own work goes on.</span>', btn('Change port') + close('Hide this message'), 'w') }),
  },
};

/* ---- SAFE-1 masking rules ---- */
const unmaskBox = `<tr class="open flat"><td colspan="4"><div class="g-lines" style="gap:10px;max-width:640px"><div class="r">${ic('warn').replace('<svg', '<svg style="color:var(--warning)"')}<b>Unmask customers.email_domain for agents?</b></div>
  <p>Every agent on prod-replica will receive its values, also from results that are already open. What looks like an email address in them stays masked. What an agent has received cannot be taken back.</p>
  <p class="mid">Type text. Comment in the database: “Only what follows the @”.</p>
  <div class="r">${btn('Unmask email_domain')}${btn('Keep it masked', { c: 'focus', k: 'Esc' })}</div></div></td></tr>`;
const addBox = `<div class="g-frame" style="overflow:visible;position:relative"><div class="g-pad"><label class="b" for="g-add">Mask another column</label><div class="r"><input id="g-add" class="field mono" value="customers.no" style="max-width:420px">${btn('Mask customers.note', { c: 'main' })}${btn('Do not mask')}</div>
  <p class="mid">Applies from the next call, also to results that are already open.</p></div><ul class="pop" style="left:16px;top:73px;width:420px"><li class="on"><span class="mono">customers.note</span><span class="end">text</span></li><li><span class="mono">customers.no_show_count</span><span class="end">int4</span></li></ul></div>`;
const maskRows = (open) => [
  ['customers.email', 'Name contains “email”', '[masked:email]', 'Unmask…'],
  ['customers.email_domain', 'Name contains “email”', '[masked:email]', 'Unmask…', open],
  ['customers.phone', 'Name contains “phone”', '[masked:phone]', 'Unmask…'],
  ['customers.phone_2', '<b>New today, 10:05.</b> Name contains “phone”', '[masked:phone]', 'Unmask…'],
  ['api_clients.secret_hash', 'Name contains “secret”', '[masked:secret]', 'Unmask…'],
  ['refunds.bank_account', `${H}Added by you, 28 December`, '[masked:bank_account]', 'Unmask…'],
  ['support.customer_contact.contact', 'Shows customers.email through a view', '[masked:email]', 'Unmask…'],
  ['support.order_contacts.*', 'A view Tandem cannot look into, so every column', '[masked]', 'Unmask…'],
].flatMap(([n, why, get, b, o]) => [row([m(n), why, `<span class="mono agent">${get}</span>`, btn(b, { c: 'bare' })], o ? 'on' : '', ['', '', '', 'num']), o ? unmaskBox : '']).filter(Boolean);
// One page for each source: masked columns, what you unmasked, and the functions you allowed (SAFE-4).
const maskingMain = (open, add = '', { src = 'prod-replica', e = 'production', rows = maskRows(open), role, unmasked = [['payments.token_type', '28 December']], funcs = [] } = {}) => pane([tab('h', 'orders by status'), tab('a', 'attempts for 8841'), tab('h', `Masking, ${src}`, { on: 1, icon: '' })], e,
  `${source(src, e)}<span class="grow"></span><span class="dim">Columns last checked at 10:05</span>${btn('Check again')}`, `<div class="g-page">
  <div class="r"><div class="grow"><h2>Masked for agents</h2><p class="mid">You always see full values. Agents get what the third column shows.</p></div>${btn('Mask another column', { i: 'plus' })}</div>${add}
  ${role ? '' : amber('No agent role here', 'Masking is the only thing between an agent and these values. Privileges of its own role would be a real barrier.', btn('Create an agent role'))}
  <div class="g-frame">${table([['Column'], ['Why'], ['Agents receive', '180px'], ['', '112px']], rows)}</div>
  <p class="mid" style="max-width:none">Always masked, in any column: login tokens (JWT), API keys, card numbers, and email addresses inside log text. They are recognised by their form, and this cannot be switched off.</p>
  <div class="two" style="gap:16px 32px"><div><h2 style="margin-bottom:6px">Unmasked by you</h2>${unmasked.length ? `<div class="g-frame">${table([['Column'], ['When', '110px'], ['', '112px']], unmasked.map(([c, d]) => row([m(c), d, btn('Mask again', { c: 'bare' })], '', ['', '', 'num'])))}</div>` : '<p class="mid">No column. Every match above is masked.</p>'}</div>
  <div><h2 style="margin-bottom:6px">Functions you allowed</h2>${funcs.length ? `<div class="g-frame">${table([['Function'], ['Allowed', '110px'], ['', '112px']], funcs)}</div>` : '<p class="mid">None. When an agent is refused because of a function Tandem does not know, you can allow it from that run.</p>'}</div></div></div>`);
const maskShell = main => shell({ doing: 'idle', follow: false, side: sidebar('prod-replica'), status: connected('8 columns masked', '1 unmasked by you'), main });
const masking = { id: 'masking', name: 'Masking rules', states: { 'Rules': maskShell(maskingMain()), 'Unmask a false hit': maskShell(maskingMain(1)), 'Add a column': maskShell(maskingMain(0, addBox)) } };

/* ---- SAFE-4 allow a function for agents ---- */
const fnTabs = [tab('h', 'orders by status'), tab('a', 'total with tax', { on: 1, badge: 'refused' }), tab('a', 'attempts for 8841')];
const fnRefused = (call, text, over = '') => pane(fnTabs, 'staging', tools({ name: 'staging-primary', e: 'staging', commit: 'Automatic', right: send }),
  `${byAgent(text)}<div class="res">${rtabs('Results')}<div class="start" style="padding:24px 28px;justify-content:start;grid-template-columns:minmax(0,600px);gap:12px;font-size:12px"><h2>Claude Code was not allowed to run this</h2>
  <p>Tandem does not know what ${m(call)} does, so it cannot tell that this is only a read.</p>
  <p class="mid">You can run it yourself. Or allow the function on this source, then Claude Code has to ask again.</p>
  <div class="r">${btn('Run it yourself', { c: 'main', k: '⌘↩' })}${btn('Allow on staging-primary…')}</div></div></div>`, over);
const fnAsk = ({ call, writes = '', def, receives }) => veil(card({ c: 'g-done', by: H, title: `Allow ${call} for agents?`, body: `${writes}<p>Claude Code can then use it in reads without asking you. So can every other agent here.</p>
  ${code(def)}${facts([['Exactly', `${m(call)}. The same name with other types stays refused.`], ['Agents receive', receives], ['Ends', 'When its definition changes, or when you take it back.']])}
  <p class="mid">Nothing runs now. Claude Code has to ask for its read again.</p>`, foot: `${btn(`Allow ${call}`, { c: 'big' })}${safe('Do not allow')}` }));
const taxSql = 'SELECT id, total_vnd, price_with_tax(total_vnd) AS with_tax\nFROM orders\nWHERE id = 8841;', checkSql = 'SELECT id, checked_total(id) AS total\nFROM orders\nWHERE id = 8841;';
const masksIt = `${m('[masked]')} instead of its result. This source has masked columns, and Tandem cannot tell which ones the function reads.`;
const fnShell = (main, call, extra = {}) => shell({ doing: 'idle', side: sidebar('orders'), status: connected('Not run', 'Revision 1, by Claude Code'), main, right: activity([
  ['live', A, `Was not allowed to call <b>${call}</b>`, '10:56', more('Claude Code was told: Tandem does not know this function.')],
  ['', A, 'Opened <b>total with tax</b>', '10:56', said('Checking the amount to refund for 8841.')], ...feed.slice(1, 6)]), ...extra });
const stagingMasks = [
  ['customers.email', 'Name contains “email”', '[masked:email]'], ['customers.phone', 'Name contains “phone”', '[masked:phone]'],
  ['api_clients.secret_hash', 'Name contains “secret”', '[masked:secret]'], ['refunds.bank_account', `${H}Added by you, 28 December`, '[masked:bank_account]'],
].map(([n, why, get]) => row([m(n), why, `<span class="mono agent">${get}</span>`, btn('Unmask…', { c: 'bare' })], '', ['', '', '', 'num']));
const allowFunction = { id: 'allow-function', name: 'Allow a function', states: {
  'Refused': fnShell(fnRefused('price_with_tax(numeric)', taxSql), 'price_with_tax(numeric)'),
  'The question': fnShell(fnRefused('price_with_tax(numeric)', taxSql, fnAsk({ call: 'price_with_tax(numeric)', receives: masksIt,
    def: 'CREATE FUNCTION public.price_with_tax(numeric)\n  RETURNS numeric LANGUAGE sql STABLE\nAS $$\n  SELECT round($1 * (1 + rate)) FROM tax_rates WHERE is_current\n$$;' })), 'price_with_tax(numeric)'),
  'The question, it writes': fnShell(fnRefused('checked_total(bigint)', checkSql, fnAsk({ call: 'checked_total(bigint)', receives: masksIt,
    writes: amber('This function writes', `It inserts into ${m('public.price_checks')}. PostgreSQL refuses that inside a read of an agent, so allowing it will probably not help.`),
    def: 'CREATE FUNCTION public.checked_total(bigint)\n  RETURNS numeric LANGUAGE sql VOLATILE\nAS $$\n  INSERT INTO price_checks (order_id, checked_at) VALUES ($1, now());\n  SELECT total_vnd FROM orders WHERE id = $1\n$$;' })), 'checked_total(bigint)'),
  'In the source settings': shell({ doing: 'idle', follow: false, side: sidebar('staging-primary'), status: connected('4 columns masked', '1 function allowed'),
    main: maskingMain(0, '', { src: 'staging-primary', e: 'staging', role: 1, rows: stagingMasks, unmasked: [], funcs: [
      row([m('price_with_tax(numeric)'), '1 January', btn('Take back', { c: 'bare' })], '', ['', '', 'num']),
      row([`${m('order_weight(bigint)')}<span class="warn" style="display:block;font-weight:400">Ended on 30 December, its definition changed</span>`, '28 December', btn('Allow again…', { c: 'bare' })], '', ['wrap', '', 'num'])] }) }),
} };

/* ---- SAFE-3 audit log ---- */
const calls = [
  // time, who, source, statement, kind, outcome, rows changed or sent
  ['09:04:12', A, 'staging-primary', "UPDATE feature_flags SET enabled = true WHERE name = 'retry_v2'", 'w', `${H}Committed`, '1'],
  ['09:20:31', A, 'staging-primary', 'DELETE FROM orders WHERE id BETWEEN 7001 AND 7012', 'w', `${H}Rejected`, ''],
  ['09:28:05', A, 'staging-primary', 'CREATE INDEX CONCURRENTLY idx_orders_status_created ON orders (status, created_at)', 'w', 'Expired', ''],
  ['10:41:08', A, 'staging-primary', "UPDATE orders SET status = 'payment_failed', updated_at = now() WHERE status = 'capturing' AND …", 'w', `${H}Committed`, '37'],
  ['10:42:20', A, 'staging-primary', "UPDATE payments SET status = 'refund_pending', updated_at = now() WHERE id = 9128 AND …", 'w', 'Timer rolled back', '1'],
  ['10:42:51', P, 'staging-primary', 'DELETE FROM orders WHERE id IN (7013, 7014, 7015)', 'w', 'Failed, 23503', ''],
  ['10:47:10', A, 'prod-replica', "SELECT o.id, c.phone, substr(c.email, 1, 3) AS email_start, count(p.id) AS captures FROM …", 'm', `${H}Approved`, '3'],
  ['10:52:40', A, 'prod-replica', 'SELECT order_id, contact, last_seen FROM support.order_contacts WHERE order_id = 8841', 'r', 'Refused, masking', ''],
  ['10:58:03', P, 'prod-replica', 'SELECT pg_terminate_backend(4127)', 'r', 'Refused, mode Read', ''],
  ['11:06:44', A, 'prod-replica', "UPDATE payments SET status = 'refund_pending' WHERE id = 9128", 'r', 'Refused, mode Read', ''],
];
const reads = [
  ['10:28:16', A, 'prod-replica', 'Searched tables for “capture”', '3 matches', ''], ['10:29:02', A, 'prod-replica', 'Edited orders by status, 1 line', 'Applied', ''],
  ['10:31:20', A, 'prod-replica', 'Read your result orders by status', 'Masked email', '20'], ['10:32:04', A, 'prod-replica', 'SELECT pa.id, pa.payment_id, pa.attempt_no, pa.status FROM payment_attempts pa …', 'Read', '3'],
  ['10:38:47', P, 'prod-replica', "SELECT count(*) FROM payments WHERE status = 'capture_failed'", 'Read', '1'], ['10:40:12', A, 'staging-primary', "SELECT count(*) FROM orders WHERE status = 'capturing'", 'Read', '1'],
  ['10:55:30', A, 'prod-replica', 'SELECT id, status, captured_at FROM payments WHERE order_id = 8841', 'Read', '2'],
];
const nOf = k => calls.filter(c => c[4] === k).length, otherCalls = 131, total = calls.length + otherCalls;
const auditCols = [['Time', '78px'], ['Who', '46px'], ['Source', '116px'], ['What it asked', ''], ['Decision', '154px'], ['Rows', '50px', 'num']];
const callRow = (c, on) => row([`<span class="dim">${c[0]}</span>`, c[1], c[2], c[3].startsWith('S') || /^[A-Z]{4}/.test(c[3]) ? (/^(Searched)/.test(c[3]) ? c[3] : `<span class="mono">${esc(c[3])}</span>`) : c[3], c[c.length - 2], c[c.length - 1]], on ? 'on' : '', ['', '', '', '', '', 'num']);
const pickBtn = (l, v) => `<button class="btn">${l}: ${v} ${ic('down')}</button>`;
const auditDetail = `<aside class="g-side"><div class="r"><h2 class="grow" style="font-size:13px">Update orders</h2>${env('staging')}</div>${code(upd.join('\n'))}
  ${facts([['Asked', '10:41:08'], ['By', `<span class="r">${A}Claude Code</span>`], ['Tool', m('query_run')], ['Class', 'Write, one transaction'], ['Approved', `<span class="r">${H}You, 10:41:50</span>`], ['Committed', `<span class="r">${H}You, 10:42:16</span>`], ['Took', '96 ms'], ['Changed', '37 rows'], ['Sent', 'The count only, no rows'], ['Masked', 'Nothing to mask']])}
  <div class="g-q">“These orders will never capture. Marking them failed lets the retry job pick them up.”</div><div class="r">${btn('Open its tab')}${btn('Copy entry')}</div></aside>`;
const auditMain = (over = '') => `<section class="pane">${tabs(tab('h', 'orders by status'), tab('a', 'attempts for 8841'), tab('h', 'Audit log', { on: 1, icon: 'logs' }))}<div class="work">
  <div class="tools"><button class="btn bare icon" aria-label="Day before">${ic('right').replace('<svg', '<svg style="transform:scaleX(-1)"')}</button><button class="btn">Yesterday, 1 January 2027 ${ic('down')}</button><button class="btn bare icon" aria-label="Day after">${ic('right')}</button>${pickBtn('Agent', 'all')}${pickBtn('Source', 'all')}${pickBtn('Decision', 'all')}<span class="grow"></span>${btn('Delete old entries…', { c: 'bare' })}${btn('Export…')}</div>${over}
  <div style="display:flex;flex:1;min-height:0"><div style="flex:1;display:flex;flex-direction:column;overflow:hidden">
  <div class="g-counts"><div><b>52</b><span>reads</span></div><div><b>${nOf('w')}</b><span>writes asked for</span><small>2 committed, 4 not</small></div><div><b>${nOf('m')}</b><span>masked read</span><small>approved by you</small></div><div><b>${nOf('r')}</b><span>refused</span><small>by the app</small></div><div><b>1,846</b><span>rows received</span></div><div><b>2</b><span>masked columns</span><small>email, phone</small></div></div>
  <div class="g-h">Writes, masked reads and refusals <span class="dim">${calls.length}</span></div>${table(auditCols, calls.map((c, i) => callRow(c, i === 3)), 'tight')}
  <div class="g-h" style="margin-top:8px;border-top:1px solid var(--line-strong)">Everything else <span class="dim">${otherCalls}</span></div><div style="overflow:hidden;flex:1;min-height:0">${table(auditCols, reads.map(r => callRow(r)), 'tight')}</div></div>${auditDetail}</div></div></section>`;
const exportBox = `<div class="pop" style="right:10px;top:72px;width:400px;white-space:normal"><div class="g-pad"><h2>Export ${total} entries</h2><div class="note"><b>Contains statements</b><span>They can hold order numbers, names or addresses that an agent typed. Read the file before you share it.</span></div>
  <p class="mid">Yesterday, every agent and source. One JSON object per line. Row values are never in the log.</p><div class="r">${btn('Save as JSON Lines…', { c: 'main' })}${btn('Do not export', { k: 'Esc' })}</div></div></div>`;
const auditShell = over => shell({ doing: 'idle', follow: false, side: sidebar(''), status: stat('Audit log on this Mac', `${total} entries this day`, 'Oldest from 12 December 2026') + budget, main: auditMain(over) });

const audit = {
  id: 'audit-log', name: 'Audit log', states: {
    'A day': auditShell(), 'Export': auditShell(exportBox),
    'Cannot be recorded': shell({ paused: true, top: bar('<b>Agent activity cannot be recorded, so agents are stopped.</b><span>The disk is full. Free some space, then try again. Your own work goes on.</span>', btn('Show the file') + btn('Try again', { c: 'main' }), 'e'), side: sidebar(), status: connected('34 rows, all loaded', '184 ms', 'Revision 12'),
      main: pane([tab('h', 'orders by status', { on: 1 }), tab('a', 'attempts for 8841', { badge: 'cancelled' }), tab('h', 'checkout-api errors', { icon: 'logs' })], 'production', tools({ right: send }),
        `${editor([['SELECT id, created_at, status, total_vnd', { in: 1, by: 'h' }], ['FROM orders', { in: 1, by: 'h' }], ["WHERE status = 'capturing'", { in: 1, by: 'h' }], ['ORDER BY created_at DESC;‸', { in: 1, by: 'h', cur: 1 }]])}<div class="res">${rtabs('Results', '<span class="dim">Filter and sort apply to loaded rows</span>')}<div class="scroll">${grid([0, 1, 2, 5].map(i => orderCols[i]), orders.map(r => [0, 1, 2, 5].map(i => r[i])))}</div></div>`),
      right: activity([['', '<span class="dim">' + ic('warn') + '</span>', '<b>Agents were stopped</b>', '10:49', more('The audit log could not be written. New calls are told so.')], ['', A, 'Query on <b>payment_attempts</b> ended', '10:49', more('After 0.4 s, no rows loaded')], ...feed.slice(1, 6)]) })
      .replace('<b>Agents paused</b>', '<b>Agents stopped</b>').replace(/<span class="toggle " title="Move.*?Resume agents.*?<\/button>/, ''),
  },
};

/* ---- TAB-3 earlier versions ---- */
const diff = lines => `<div class="ed g-diff">${lines.map(([k, by, a, b, t]) => `<div class="ln ${k} ${by}"><span class="by">${by ? `<i class="${by}"></i>` : ''}</span><span class="no">${a}</span><span class="no">${b}</span><span class="run"></span><span class="tx">${sql(t) || ' '}</span></div>`).join('')}</div>`;
const changes = diff([
  ['', 'a', 1, 1, '-- Why was order 8841 charged twice?'], ['del', 'a', 2, '', 'SELECT pa.id, pa.payment_id, pa.attempt_no, pa.status,'], ['add', 'a', '', 2, 'SELECT pa.id, pa.attempt_no, pa.status, pa.idempotency_key,'],
  ['', 'h', 3, 3, '       pa.provider_ref, pa.created_at, pa.error_code'], ['', 'a', 4, 4, 'FROM payment_attempts pa'], ['', 'a', 5, 5, 'JOIN payments p ON p.id = pa.payment_id'], ['', 'h', 6, 6, 'WHERE p.order_id = :order_id'],
  ['add', 'a', '', 7, "  AND pa.created_at >= timestamptz '2027-01-01 10:00+07'"], ['add', 'a', '', 8, "  AND pa.status <> 'voided'"], ['del', 'a', 7, '', 'ORDER BY pa.created_at;'], ['add', 'h', '', 9, 'ORDER BY pa.created_at, pa.attempt_no;'],
]);
const before = ['-- Why was order 8841 charged twice?', 'SELECT pa.id, pa.payment_id, pa.attempt_no, pa.status,', '       pa.provider_ref, pa.created_at, pa.error_code', 'FROM payment_attempts pa', 'JOIN payments p ON p.id = pa.payment_id', 'WHERE p.order_id = :order_id', 'ORDER BY pa.created_at;'];
const verTabs = [tab('h', 'orders by status'), tab('a', 'attempts for 8841', { on: 1 }), tab('h', 'checkout-api errors', { icon: 'logs' })];
const param = paramRow('g-oid', 'order_id', '8841', 'int8');
const attemptRes = t => `<div class="res">${rtabs('Results', `<span class="mid">${t}</span>`)}<div class="scroll">${grid(attemptCols, attempts)}</div></div>`;
const versionList = panel('Versions', list([
  ['', A, '<b>Now, revision 9</b>', '10:36', more('Claude Code changed 1 line')], ['', H, 'You changed 1 line', '10:35', more('Revision 8')], ['', A, 'Claude Code changed 2 lines', '10:34', more('Revision 5')],
  ['g-on', H, '<b>You ran it, 3 rows</b>', '10:33', more('Revision 4, before the last 2 edits by Claude Code')], ['', H, 'You changed 2 lines', '10:33', more('Revision 4')], ['', A, 'Ran it, 3 rows', '10:32', more('Revision 2')], ['', A, 'Opened this tab', '10:32', more('Revision 1')]]))
  .replace(/<div class="ptabs">.*?<\/div>/, `<div class="g-h" style="height:34px;padding:0 12px;border-bottom:1px solid var(--line)"><span class="grow">Versions</span><span class="dim">7 of at most 50</span></div>`).replaceAll('<li class', '<li tabindex="0" class');
const versions = {
  id: 'versions', name: 'Earlier versions', states: {
    'Comparison': shell({ doing: 'idle', follow: false, side: sidebar('payment_attempts'), status: connected('3 rows, all loaded', '212 ms', 'Comparing revision 4 with revision 9'), right: versionList,
      main: pane(verTabs, 'production', `<span class="cut"><b>Revision 4, 10:33</b> <span class="mid">compared with now</span></span><span class="grow"></span>${btn('Restore this version', { c: 'main' })}${btn('Back to the editor', { k: 'Esc' })}`,
        `${changes}<div class="params"><span class="mid">Struck out: only in revision 4. Tinted: written since, 3 lines by Claude Code and 1 by you. Restoring is one step, and you can undo it.</span></div>${attemptRes('Result of revision 4')}`) }),
    'Restored': shell({ doing: 'idle', follow: false, side: sidebar('payment_attempts'), status: connected('3 rows, all loaded', '212 ms', 'Revision 10, by you'),
      main: pane(verTabs, 'production', tools({ right: notice(H, 'You restored revision 4') }),
        `${editor(before.map((l, i) => [l + (i === 6 ? '‸' : ''), { in: i > 0, by: [2, 5].includes(i) ? 'h' : 'a', cur: i === 6 }]))}${param}${attemptRes('Result of revision 4, the same text as now')}`),
      right: activity([['live', H, 'You restored <b>attempts for 8841</b>', '10:38', acts('To revision 4, from 10:33', btn('Undo', { c: 'bare' }))], ['', A, 'Changed <b>attempts for 8841</b>', '10:36', more('1 line, revision 9') + said('The key shows whether it was the same request.')], ...feed.slice(1, 5)]) }),
  },
};

/* ---- RUN-5 the agent changed what you are about to run ---- */
const refundSql = (last, by) => editor([['-- Hoàn lại lần trừ tiền thứ hai', { by: 'h' }], ['UPDATE payments', { in: 1, by: 'h' }], ["SET status = 'refund_pending', updated_at = now()", { in: 1, by: 'h' }], ['WHERE order_id = 8841' + (by === 'a' ? '‸' : ''), { in: 1, by: 'h', cur: by === 'a' }], [last, { in: 1, by, cur: by === 'h' }]]);
const changedCard = (title, d, effect, run) => card({ c: 'g-done', title, body: `<p>You have not accepted this change, and the statement is not a read. Nothing has run. Running it accepts the change.</p>${d}
  ${facts([['Effect', effect], ['Source', `staging-primary, as your role ${m('linh_rw')}`], ['Afterwards', 'Commits by itself. You cannot roll it back.']])}`,
  foot: `${btn(run, { c: 'big' })}${btn('Undo Claude Code’s change', { c: 'big' })}<span class="grow"></span>${safe('Do not run')}` });
const changedPane = (ed, params, tool, c) => pane([tab('h', 'orders by status'), tab('h', 'refund for 8841', { on: 1 }), tab('a', 'attempts for 8841')], 'staging', tools({ name: 'staging-primary', e: 'staging', commit: 'Automatic', right: notice(A, tool) }),
  `${ed}${params}<div class="res">${rtabs('Results')}${mid('Run a statement to see rows here', '')}</div>`, veil(c));
const changedShell = (main, said1, t) => shell({ doing: 'idle', follow: false, side: sidebar('staging-primary'), status: connected('Not run yet', 'Revision 4, by Claude Code'), main, right: activity([['live', A, t, '10:54', more('2 s before you pressed Run') + said(said1)], ['', H, 'You edited <b>refund for 8841</b>', '10:53', more('4 lines')], ...feed.slice(1, 5)]) });
const runChanged = {
  id: 'run-changed', name: 'Run after an agent edit', states: {
    'Text changed': changedShell(changedPane(refundSql("  AND status = 'captured';", 'a'), '', 'Claude Code changed 1 line', changedCard('Claude Code changed this after you wrote it', diff([['', 'h', 4, 4, 'WHERE order_id = 8841'], ['del', 'h', 5, '', '  AND id = 9128;'], ['add', 'a', '', 5, "  AND status = 'captured';"]]), `About <b>2 rows</b> in ${m('public.payments')}, estimated by the planner`, 'Update about 2 rows')), 'Both captures look wrong to me.', 'Edited <b>refund for 8841</b>'),
    'Value changed': changedShell(changedPane(refundSql('  AND id = :payment_id;‸', 'h'), paramRow('g-pid', 'payment_id', '9127', 'int8', `${A}<span>Changed by Claude Code</span>`), 'Claude Code changed 1 value',
      changedCard('Claude Code changed a value after you set it', `<div class="g-frame soft">${table([['Parameter', '180px'], ['You set'], ['Claude Code set']], [row([m(':payment_id'), `<span class="mono old">9128</span>`, `<span class="mono new">9127</span>`], 'flat')])}</div>`, `About <b>1 row</b> in ${m('public.payments')}, estimated by the planner`, 'Update about 1 row')), 'The first capture is the one without a receipt.', 'Changed <b>:payment_id</b> in <b>refund for 8841</b>'),
  },
};

/* ---- sheets ---- */
const t = (name, ids, body) => tile(name, body, ids);
const sheet = (id, name, title, sub, body) => ({ id, name, sheet: 1, states: { Default: `<div><h1>${title}</h1><p class="mid">${sub}</p></div>${body}` } });
const group = (c, tiles, h = '') => `<div>${h ? `<h2>${h}</h2>` : ''}<div class="${c}">${tiles.join('')}</div></div>`;
const countdown = (left, pct, text, c = '') => `<div class="r" style="gap:16px"><span class="clock ${c}">${left}</span><div class="grow"><div class="meter"><i style="width:${pct}%"></i></div><p class="mid" style="margin-top:6px">${text}</p></div></div>`;
const commitFoot = (n, k = {}) => `${btn(`Commit ${n}`, { c: 'main big', k: '⌃⌘K' })}${btn('Roll back', { c: 'big', k: '⌃⌘N' })}`;

/* APR-1, APR-3: variants of the card */
const given = rows => `<div class="g-frame soft">${table([['Parameter', '140px'], ['Value'], ['Type', '110px']], rows.map(([n, v, k]) => row([m(n), m(v), `<span class="dim">${k}</span>`])), 'tight')}</div>`;
const agentRole = `staging-primary, as role ${m('tandem_agent')}`;
const cards = sheet('approval-cards', 'Approval cards', 'What an approval card can say', 'The card for a plain write, and the two after it, are on the Approval screen. These are the cases where a person could misjudge the effect.', group('g-two', [
  t('With parameter values', 'APR-1', card({ title: 'Claude Code wants to change data', body: `${code("UPDATE payments\nSET status = 'refund_pending', updated_at = now()\nWHERE id = :payment_id AND order_id = :order_id;")}${given([[':payment_id', '9128', 'int8'], [':order_id', '8841', 'int8']])}
    ${facts([['Changes', `About <b>1 row</b> in ${m('public.payments')}, estimated by the planner`], ['Source', agentRole], ['Reason given', '“Trying the fix for order 8841 on staging first.”']])}<p class="dim sm">Changing a value cancels this request, like changing the text.</p>`, foot: decide('Run, then ask to commit') })),
  t('Copies a masked column', 'APR-1, SAFE-1', card({ title: 'Claude Code wants to change data', body: `${amber('Copies a masked column', `Copies ${m('customers.email')} into ${m('notes.body')}. ${m('notes.body')} will be masked too.`)}${code("INSERT INTO notes (customer_id, body)\nSELECT id, 'double charge, asked ' || email FROM customers\nWHERE id = 20411;")}
    ${facts([['Adds', `About <b>1 row</b> to ${m('public.notes')}, estimated by the planner`], ['Source', agentRole], ['Reason given', '“Support needs the address next to the refund note.”']])}<p class="mid">Claude Code does not receive the address. You always see it.</p>`, foot: decide('Run, then ask to commit') })),
  t('No estimate', 'APR-1', card({ title: 'Claude Code wants to call a function', body: `${amber('Effect unknown', 'PostgreSQL cannot say how many rows this changes, or in which tables. Read the function first.', btn('Open the function'))}${code('SELECT release_stuck_orders(older_than => 10);')}
    ${facts([['Changes', `Unknown. ${m('release_stuck_orders')} is declared volatile, so it may write.`], ['Source', agentRole], ['Reason given', '“The retry job uses the same function.”']])}<p class="mid">It runs in a transaction. Tandem can show the returned value, not the changed rows.</p>`, foot: decide('Run, then ask to commit') })),
  t('Other tables change too', 'APR-1, SAFE-2', card({ title: 'Claude Code wants to delete data', body: `${code('DELETE FROM orders\nWHERE id IN (7013, 7014, 7015);')}
    ${facts([['Deletes', `About <b>3 rows</b> in ${m('public.orders')}, estimated by the planner`], ['Also deletes', `Rows in ${m('order_items')} (foreign key)`], ['Also changes', `Rows in ${m('order_totals')} (trigger ${m('orders_touch_totals')})`], ['Source', agentRole], ['Reason given', `“These three were created by the replay at 10:20 and have no captures. I compared them with the provider export and with the queue: none of them was ever sent. Removing them makes the count of stuck orders match what support sees, and it keeps the report for order 8841 free of rows that nobody placed. I left out …” <button class="btn bare" style="height:18px;padding:0 4px;font-weight:600">Show all 612 characters</button>`]])}`, foot: decide('Run, then ask to commit') })),
  t('Far more rows than expected', 'APR-3', card({ title: '8,400,000 rows changed, not committed yet', body: `${amber('Far more than expected', '8,400,000 rows changed, about 37 expected. Look at the WHERE clause before you commit.')}${countdown('1:51', 92, 'Rolls back at zero. Until then, other sessions cannot update these rows.')}
    ${code("UPDATE orders SET status = 'payment_failed', updated_at = now()\nWHERE status = 'capturing'\n   OR created_at < now() - interval '10 minutes';")}`, foot: `${btn('Roll back', { c: 'main big', k: '⌃⌘N' })}${btn('Commit 8,400,000 rows', { c: 'big', k: '⌃⌘K' })}` })),
  t('No before and after', 'APR-3', card({ title: '37 rows changed, not committed yet', body: `${countdown('1:34', 78, 'Rolls back at zero. Until then, other sessions cannot update these 37 rows.')}${code("UPDATE orders o SET status = 'payment_failed'\nFROM payments p\nWHERE p.order_id = o.id AND p.last_error LIKE 'lock timeout%';")}
    ${quiet('Only the count', 'Tandem shows old and new values when a statement changes one table with a primary key. This one also reads payments.')}`, foot: commitFoot('37 rows') })),
  t('Fifteen seconds left', 'APR-3', `${tabs(tab('h', 'orders by status'), tab('a', 'release stuck orders', { on: 1, badge: 'rolls back in 0:15' }))}${card({ title: '37 rows changed, not committed yet', body: `${countdown('0:15', 12, '<b style="color:var(--text)">Rolls back in 15 seconds.</b> Commit now, or let it go and have Claude Code ask again.')}${code(upd.join('\n'))}`, foot: commitFoot('37 rows') })}`),
  t('Committing', 'APR-3', `<div class="prog"></div>${card({ title: 'Committing 37 rows', body: `${countdown('0:41', 34, 'The countdown has stopped. Waiting for the answer from staging-primary.', 'dim')}${code(upd.join('\n'))}`, foot: off(btn('Commit 37 rows', { c: 'main big', k: '⌃⌘K' })) + off(btn('Roll back', { c: 'big', k: '⌃⌘N' })) })}`),
  t('Nothing matched', 'APR-3', card({ title: 'No rows changed', body: `${countdown('1:58', 98, 'Rolls back at zero. Committing would change nothing either.')}${code("UPDATE payments SET status = 'refund_pending'\nWHERE id = 9182 AND order_id = 8841;")}<p>The statement ran and matched no row. About 1 was expected.</p>`, foot: `${btn('Roll back', { c: 'main big', k: '⌃⌘N' })}${btn('Roll back and edit', { c: 'big' })}` })),
]));

/* APR-6: how it ends */
const stmt = (s = "UPDATE orders SET status = 'payment_failed', updated_at = now() WHERE status = 'capturing' AND …") => `<button class="g-stmt" title="Show the whole statement">${ic('right')}<span class="cut mono">${sql(s)}</span></button>`;
const clock = `<span class="r mid">${ic('clock')}</span>`, bad = `<span class="r mid">${ic('x')}</span>`, odd = `<span class="r" style="color:var(--warning)">${ic('warn')}</span>`;
const self = btn('Run it yourself'), gone = btn('Dismiss');
const end = (name, ids, by, title, body, told, foot, s) => t(name, ids, card({ c: 'g-done', by, title, body: `${body}${stmt(s)}<p class="g-told">Claude Code was told: ${told}</p>`, foot }));
const endings = sheet('write-endings', 'How a write ends', 'Every way an agent’s write can end', 'The card stays until you dismiss it, then the editor comes back. It loses the agent’s green border, because nothing waits any more. “Run it yourself” shows the editor and runs nothing.',
  group('g-three', [
    end('Committed', 'APR-6', H, 'You committed 37 rows', '<p>At 10:42:16, after 54 s.</p>', 'committed, 37 rows.', gone),
    end('Rolled back by you', 'APR-6', H, 'You rolled back 37 rows', '<p>At 10:42:16. The rows are as they were before.</p>', 'rolled back by you, nothing changed.', self + gone),
    end('Rolled back by the timer', 'APR-6', clock, 'Rolled back after 2 minutes', '<p>Nobody decided in time. The 37 rows are as they were before. A new try needs a new approval.</p>', 'rolled back by the timer, nothing changed.', self + gone),
    end('Connection lost before commit', 'APR-6', bad, 'Rolled back, connection lost', '<p>The connection to staging-primary dropped while 37 rows waited for you. PostgreSQL undoes what was not committed.</p>', 'connection lost, nothing changed.', btn('Connect again', { c: 'main' }) + self + gone),
    end('Commit with unknown outcome', 'APR-6, RUN-7', odd, 'It is not known whether this was committed', `<p>The connection was lost while committing. 37 rows may or may not have changed. staging-primary has switched to another server since, so it can no longer say.</p><p>Look at the rows before you run anything again.</p>`, 'outcome unknown, do not repeat this write.', btn('Open a SELECT for the 37 rows', { c: 'main' }) + gone),
    end('Lost when Tandem quit', 'APR-6, RUN-6', bad, 'Lost when Tandem quit', '<p>37 rows waited for commit when Tandem stopped at 10:42. PostgreSQL undid them. Nothing runs again by itself.</p>', 'lost, nothing changed.', self + gone),
  ], 'After it ran') + group('g-three', [
    end('Failed', 'APR-6', bad, 'Failed, nothing changed', `${red('23503', 'update or delete on table “orders” violates foreign key constraint “refunds_order_id_fkey” on table “refunds”')}<p>A refund still points to order 7013. Delete the refund first, or leave that order out.</p>`, 'this error, after the value check.', self + gone, 'DELETE FROM orders WHERE id IN (7013, 7014, 7015)'),
    end('Lock not free', 'APR-6', bad, 'Stopped, the rows are locked', `<p>It waited 10 s for ${m('public.orders')}. Nothing changed.</p>${facts([['Held by', `pid 4127, role ${m('migrator')}`], ['Since', '10:38, for 3 minutes']])}`, 'lock not free after 10 s, nothing changed.', btn('Show who blocks whom', { c: 'main' }) + self + gone),
    end('Privilege missing', 'APR-6, SRC-6', bad, 'tandem_agent may not do this', `${red('42501', 'permission denied for table orders')}<div><div class="r" style="margin-bottom:6px"><span class="grow mid">To allow such requests, run this as the owner</span>${btn('Copy')}</div>${code('GRANT UPDATE ON orders TO tandem_agent;')}</div>`, 'missing privilege, nothing changed.', self + gone),
    end('Masked read, privilege taken away', 'APR-5, SRC-6', bad, 'Its role may no longer read this', `${red('42501', 'permission denied for table customers')}<p>${m('tandem_agent')} lost its right to ${m('customers.email')} after the request was made. Nothing was read. Run it yourself, then tell Claude Code what it needs to know.</p>`, 'missing privilege, nothing was read.', self + gone, 'SELECT o.id, substr(c.email, 1, 3) AS email_start FROM orders o JOIN customers c …'),
    end('Cancelled, no rollback', 'APR-4', H, 'You cancelled it after 41 s', `${amber('Something may be left', `An invalid index ${m('idx_orders_status_created')} may remain. It slows down writes and is never used.`)}<div><div class="r" style="margin-bottom:6px"><span class="grow mid">Remove it before the next try</span>${btn('Copy')}</div>${code('DROP INDEX CONCURRENTLY IF EXISTS\n  idx_orders_status_created;')}</div>`, 'cancelled, an invalid index may remain.', btn('Check the index', { c: 'main' }) + gone, 'CREATE INDEX CONCURRENTLY idx_orders_status_created ON orders …'),
    end('Paused while it ran', 'APR-6, AGT-5', H, 'You paused agents', '<p>The statement had run for 3 s and was cancelled. Nothing changed. Resuming does not start it again.</p>', 'cancelled, you paused agents.', btn('Resume agents', { c: 'main', k: '⌘⇧.' }) + self + gone),
  ], 'It could not run') + group('g-three', [
    end('Rejected', 'APR-6', H, 'You rejected this', `<p>Nothing ran. Your note:</p><div class="g-q">“The retry job does this at 11:00. Wait for it.”</div>`, 'rejected, with your note.', self + gone),
    end('Expired', 'APR-2', clock, 'Expired after 30 minutes', '<p>Nobody decided, and nothing ran. By now the rows and the reason may be different, so Claude Code has to ask again.</p>', 'cancelled, expired.', self + gone),
    end('Mode lowered', 'APR-2, AGT-4', H, 'You set staging-primary to Read', '<p>Read does not allow writes, so this request was cancelled. Nothing ran.</p>', 'cancelled, the mode changed.', btn('Change the mode') + self + gone),
    end('Agent revoked', 'APR-2, AGT-2', H, 'You revoked Payments terminal', '<p>Its request was cancelled with it. Nothing ran. The text stays in this tab.</p>', 'nothing, its token no longer works.', self + gone, 'DELETE FROM orders WHERE id IN (7013, 7014, 7015)').replace('Claude Code was told', 'Payments terminal was told'),
    t('Edited: a line, not a card', 'APR-1, APR-2', `${tabs(tab('a', 'release stuck orders', { on: 1, badge: 'cancelled' }))}<div class="tools">${btn('Run', { c: 'main', k: '⌘↩' })}<span class="grow cut">${H} You edited it, so the request ended. Run uses your role.</span></div>
      ${editor([['UPDATE orders', { in: 1, by: 'a' }], ["SET status = 'payment_failed', updated_at = now()", { in: 1, by: 'a' }], ["WHERE status = 'capturing'", { in: 1, by: 'a' }], ["  AND created_at < now() - interval '30‸ minutes';", { in: 1, by: 'h', cur: 1 }]])}`),
    t('Tab closed: only in the panel', 'APR-2', `<div class="g-chrome"><div class="sec">Decided today</div>${list([['', A, 'Update payments on staging-primary', '10:44', more(`${H} You closed its tab, so it was cancelled`) + acts('Nothing ran', btn('Reopen the tab'))], ['', A, 'Update orders on staging-primary', '10:42', more(`${H} You committed it, 37 rows`)], ['', A, 'Create an index on staging-primary', '09:58', acts('Expired after 30 minutes, nothing ran', btn('Go to the tab'))]])}</div>`),
  ], 'It never ran'));

/* AGT-8, 9, 10, 11, TAB-4, GRID-10: working side by side */
const prop = (title, hint, acts, del, add, c = '') => `<div class="pwrap"><div class="prop ${c}"><header>${A}<span class="grow cut"><b>${title}</b> <span class="mid">${hint}</span></span>${acts}</header><span class="del">${del}</span><span class="add">${add}</span></div></div>`;
const twoProps = editor([
  ['SELECT pa.id, pa.payment_id, pa.attempt_no,', { in: 1, by: 'a' }], ['       pa.provider_ref, pa.created_at', { in: 1, by: 'h', after: prop('Suggestion 1 of 2.', 'Held back because you were typing.', btn('Accept', { k: '⌃⌘Y' }) + btn('Reject', { c: 'bare', k: '⌃⌘N' }), '       <s>pa.provider_ref, pa.created_at</s>', '       pa.provider_ref, pa.created_at, <b>pa.idempotency_key</b>', 'g-next') }],
  ['FROM payment_attempts pa', { in: 1, by: 'a' }], ['JOIN payments p ON p.id = pa.payment_id', { in: 1, by: 'a' }], ['WHERE p.order_id = :order_id', { in: 1, by: 'h', after: prop('Suggestion 2 of 2.', '', btn('Accept') + btn('Reject', { c: 'bare' }), '<s>WHERE p.order_id = :order_id</s>', "WHERE p.order_id = :order_id <b>AND pa.status &lt;&gt; 'voided'</b>") }], ['ORDER BY pa.created_at, pa.attempt_no‸;', { in: 1, by: 'h', cur: 1 }]]);
const outdated = editor([
  ['FROM payment_attempts pa', { in: 1, by: 'a' }], ['JOIN payments p ON p.id = pa.payment_id', { in: 1, by: 'a' }], ['WHERE p.order_id IN (8841, 8838)‸', { in: 1, by: 'h', cur: 1, after: prop('Outdated.', 'You changed this line, so it no longer fits.', btn('Copy') + btn('Dismiss', { c: 'bare' }), '<s>WHERE p.order_id = :order_id</s>', "WHERE p.order_id = :order_id AND pa.status &lt;&gt; 'voided'", 'g-out') }], ['ORDER BY pa.created_at, pa.attempt_no;', { in: 1, by: 'h' }]]);
const undoNo = `<div class="tools" style="position:relative;z-index:3">${btn('Run', { c: 'main', k: '⌘↩' })}<span class="grow"></span>${A}<span>Claude Code changed 2 lines</span>${btn('Undo', { k: '⌘Z' })}<div class="pop" style="right:10px;top:33px;width:344px;white-space:normal"><div class="g-pad" style="padding:12px 14px;gap:8px"><b>This edit cannot be undone alone</b><p>You changed line 8 after it. Undoing the edit would take your words with it.</p><div class="r">${btn('See earlier versions', { c: 'main' })}${btn('Close')}</div></div></div></div>
  ${editor([['WHERE p.order_id = :order_id', { in: 1, by: 'h' }], ['  AND pa.created_at >= :since', { in: 1, by: 'a' }], ["  AND pa.status = 'captured'‸", { in: 1, by: 'h', cur: 1 }], ['ORDER BY pa.created_at;', { in: 1, by: 'a' }], ['', {}], ['', {}]], { start: 6 })}`;
const viewBar = (text, b) => `<div class="from">${A}<span class="grow cut">${text}</span>${b}</div>`;
const pick = i => [orders[i][0], orders[i][2], orders[i][5], orders[i][7]], miniCols = [['id', 'int8', { num: 1 }], ['status', 'order_status'], ['total_vnd', 'numeric', { num: 1 }], ['last_error', 'text']];
const mineRows = [0, 1, 2, 3, 4].map(pick), lock = orders.map((_, i) => i).filter(i => orders[i][7] === 'lock timeout on payments');
const agentGrid = grid(miniCols, lock.slice(0, 5).map(pick)).replace(/<tr>(?=<td class="i">\d+<\/td><td class="num ">8841)/, '<tr class="g-hi">');
const handed = `<div class="sec">Handed over <span class="dim" style="font-weight:400">4 of at most 20</span></div>${list([
  ['', ic('table'), '<b>Row, order 8841</b>', '10:31', acts('From orders by status, email masked', btn(ic('x'), { c: 'bare icon' }))], ['', ic('warn'), '<b>Error 42703</b>', '10:36', acts('column o.total does not exist', btn(ic('x'), { c: 'bare icon' }))],
  ['', ic('save'), '<b>Stuck captures</b>', '10:36', acts('Saved query, text only', btn(ic('x'), { c: 'bare icon' }))], ['', ic('logs'), '<b>Note on order 8841</b>', '10:37', acts('“Khách gọi lên tổng đài lúc 10:20 …”', btn(ic('x'), { c: 'bare icon' }))]])}
  <div class="g-write"><p class="mid">Claude Code sees these on its next call. They go after 24 hours.</p><div class="r">${btn('Copy prompt', { c: 'main' })}${btn('Remove all')}</div></div>`;
const cleanup = `<div class="g-pad"><h2>Close 14 finished agent tabs?</h2><p>You can reopen each one with its text, values and notes.</p><div class="g-frame soft">${table([['6 stay open', ''], ['Because', '220px']], [['attempts for 8841', 'You edited it'], ['release stuck orders', 'It waits for your approval'], ['captures by hour', 'It is running'], ['refunds without order', 'It has a note'], ['retry queue', 'You edited it'], ['lock waits', 'It has 2 notes']].map(([n, w]) => row([`<span class="r">${A}${n}</span>`, w])), 'tight')}</div><div class="r">${btn('Close 14 tabs', { c: 'main' })}${btn('Keep all')}</div></div>`;
const shown = v => v === '' ? '<span class="empty">empty</span>' : /^\s+$/.test(v) ? `<span class="ws">${'·'.repeat(v.length)}</span>` : esc(v);
// The ten most frequent values of one column of the loaded orders, counted from the sample rows.
const columnSummary = (c, name, under) => {
  const seen = orders.map(r => r[c]).filter(v => v !== null), n = Object.entries(seen.reduce((o, v) => ({ ...o, [v]: (o[v] || 0) + 1 }), {})).sort((a, b) => b[1] - a[1]), sorted = [...seen].sort();
  return `<div class="g-pad"><div><b>${name}</b> <span class="dim">text</span><p class="dim sm">The ${orders.length} loaded rows only</p></div>${facts([['NULL', `${orders.length - seen.length} of ${orders.length}`], ['Distinct', `${n.length} values`], ['Minimum', m(shown(sorted[0]))], ['Maximum', m(shown(sorted.at(-1)))]])}
  <div class="g-sum">${n.slice(0, 10).map(([v, k]) => `<button title="Show only these rows"><span class="mono cut">${shown(v)}</span><i style="width:${k / n[0][1] * 100}%"></i><span class="num">${k}</span></button>`).join('')}</div><p class="dim sm">${under}</p></div>`;
};
const summary = columnSummary(7, 'last_error', 'Click a value to show only its rows. Agents get the same numbers.'), emailSummary = columnSummary(4, 'email', 'The 10 most frequent. This column is masked: you see it, agents are refused it.');
const work = sheet('working-together', 'Working together', 'When you and the agent are in the same place', 'Nothing here takes the focus, moves your rows or changes your text before you say so.',
  group('g-two', [
    t('Two suggestions in one tab', 'AGT-8', twoProps + `<div class="bar"><span class="grow">The keys act on the outlined one, then on the next.</span></div>`),
    t('Close finished agent tabs', 'TAB-4', cleanup),
    t('Suggestion that no longer fits', 'AGT-8', outdated + `<div class="bar"><span class="grow">Claude Code was told that you changed the line, and got the current text.</span></div>`),
    t('Undo refused', 'AGT-8, TAB-3', undoNo),
  ], 'In the editor') + group('g-three', [
    t('Queued', 'AGT-9', mid('Waiting for a free place', 'Claude Code runs at most 2 reads at once on prod-replica. This one is next. Your own runs do not wait.', btn('Cancel', { k: '⌘.' }))),
    t('Refused by mode', 'AGT-9, AGT-4', mid('Claude Code may not run this here', 'billing-replica is set to Draft: it writes the SQL, and you decide whether it runs.', btn('Run it yourself', { c: 'main', k: '⌘↩' }) + btn('Change the mode'))),
    t('Stopped at the time limit', 'AGT-9', mid('Stopped after 30 s', 'That is the limit for agents here. No rows were loaded. You have no such limit.', btn('Run it yourself', { c: 'main', k: '⌘↩' }))),
    t('The agent offers a view', 'AGT-10', `${viewBar('<b>Claude Code suggests a view</b>', btn('Show its view') + btn('Dismiss', { c: 'bare' }))}${grid(miniCols, mineRows)}<div class="bar"><span class="grow">34 rows, in your order</span></div>`),
    t('The agent’s view is showing', 'AGT-10', `${viewBar('<b>Claude Code’s view</b>, 12 of 34 rows', btn('Back to your view', { c: 'main' }))}${agentGrid}<div class="bar"><span class="grow">Only lock timeouts, order 8841 highlighted</span></div>`),
    t('Refused, seen in Activity', 'AGT-9, AGT-10, APR-5, TAB-4', `<div class="g-chrome">${list([
      ['', A, 'Was refused a read of <b>customers.email</b>', '10:40', more('Its role may not read that column. It was told which columns it may use. Nothing to approve.')],
      ['', A, 'Was refused a filter on <b>email</b>', '10:39', more('The column is masked, and a filter would show who matches. Your view did not change.')],
      ['', A, 'Was refused a run in <b>orders by status</b>', '10:38', more('You were running that tab. It was told to use another.')],
      ['', A, 'Could not open a tab', '10:37', more('It has 20 open, the most allowed. It was told to reuse one.') + `<span class="more">${btn('Close finished agent tabs…')}</span>`]])}</div>`),
  ], 'In the results') + group('g-panels', [
    t('Handed over', 'AGT-11', panel('Activity', handed)),
    t('Not handed over', 'AGT-11', panel('Activity', list([
      ['live', H, '<b>Nothing was sent to Claude Code</b>', '10:41', more('The row is from billing-replica. Its mode is Off, so agents do not see it.') + `<span class="more">${btn('Change the mode')}</span>`],
      ['', H, 'You sent a note to Claude Code', '10:37', more('On order 8841, prompt copied')], ['', H, 'You sent an error to Claude Code', '10:36', more('42703, prompt copied')]]))),
    t('Column summary', 'GRID-10', summary),
    t('Summary of a masked column', 'GRID-10, SAFE-1', emailSummary),
  ], 'Passing things on'));

/* SRC-6, AGT-1, AGT-3, AGT-4: letting an agent in */
const back = (title, body, foot) => `<div class="g-pad" style="flex:1"><h2>${title}</h2>${body}</div>${foot ? `<div class="bar">${foot}</div>` : ''}`;
const steps = items => `<ul class="checks">${items.map((x, i) => `<li><b>${i + 1}.</b><span>${x}</span></li>`).join('')}</ul>`;
const radio = (on, n, d, c = '') => `<li class="${on ? 'on' : ''} ${c}" tabindex="0" role="menuitemradio" aria-checked="${on}"><span class="radio"></span><b>${n}</b><span class="${c ? '' : 'mid'}">${d}</span></li>`;
const modeMenu = (rows, src, e, can, foot) => `<div class="g-chrome" style="min-height:246px"><ul class="tree" style="width:256px;padding-top:8px"><li class="on">${ic('right')}${ic('db')}<span class="cut">${src}</span>${e ? '<span class="env production">PROD</span>' : ''}<span class="can">${can}</span></li></ul>
  <div class="pop" style="left:12px;top:36px;right:12px;white-space:normal"><div class="sec">What agents can do here</div><ul class="modes g-menu">${rows}</ul><div class="bar">${foot}</div></div></div>`;
const script = w => sql(`CREATE ROLE tandem_agent LOGIN PASSWORD '…';
${w ? '' : 'ALTER ROLE tandem_agent SET default_transaction_read_only = on;\n'}GRANT USAGE ON SCHEMA public TO tandem_agent;
GRANT SELECT ON orders, payments, payment_attempts
  TO tandem_agent;
-- customers: every column except email, phone and phone_2
GRANT SELECT (id, full_name, created_at) ON customers
  TO tandem_agent;${w ? '\n-- Write with approval: only the tables you ticked\nGRANT INSERT, UPDATE, DELETE ON orders, payments\n  TO tandem_agent;' : '\n-- Left out, because they show masked columns:\n-- support.customer_contact, support.order_contacts'}`);
const roleTile = w => `<div class="g-pad"><div class="r"><h2 class="grow">Agent role for ${w ? 'staging-primary' : 'prod-replica'}</h2><span class="seg"><span class="${w ? '' : 'on'}">Read</span><span class="${w ? 'on' : ''}">Write with approval</span></span></div>
  ${w ? `<div><p style="margin-bottom:8px">Tables it may ask to change. Every write still waits for you.</p><div class="r" style="flex-wrap:wrap;gap:8px 18px">${[['orders', 1], ['payments', 1], ['payment_attempts', 0], ['refunds', 0], ['customers', 0]].map(([n, o]) => `<button class="r" role="checkbox" aria-checked="${!!o}" style="all:unset;display:flex;align-items:center;gap:7px">${tick(o)}${m(n)}</button>`).join('')}</div></div>` : ''}
  <div><div class="r" style="margin-bottom:6px"><span class="grow mid">Run this as the database owner</span>${btn('Copy script', { c: 'main' })}</div><pre class="codeb">${script(w)}</pre></div>
  <p class="mid">Tandem made the password and keeps it in the keychain. Only the copied script contains it.</p><div class="r">${btn('Test agent role')}</div></div>`;
const setup = sheet('agent-setup', 'Letting an agent in', 'Connecting an agent and deciding what it may do', 'The start of this path is on the First use screen, the list of agents on Connected agents.', group('g-three', [
  t('First call arrived', 'AGT-1', back('Claude Code is connected', `<p class="r">${ic('ok')}<span>First call at 10:26. It asked which sources it may use.</span></p>
    <label class="rowf" for="g-n1"><span>Name</span><input id="g-n1" class="field" value="Claude Code"></label><p class="mid">Name it after the terminal or folder, if you will connect more than one.</p>`, `<span class="grow"></span>${btn('Connect another')}${btn('Go to your tabs', { c: 'main' })}`)),
  t('No call after 2 minutes', 'AGT-1', back('No call from Claude Code yet', steps([`Did the command run without an error? ${m('claude mcp list')} should show ${m('tandem')}.`, 'Start Claude Code again. It looks for servers when it starts.', 'Ask it something about your database. It calls only when it needs to.']), `<span class="grow">Still waiting, 2:14</span>${btn('Make a new token')}`)),
  t('Token no longer shown', 'AGT-1, AGT-2', back('The token cannot be shown again', `<pre class="codeb f-line">claude mcp add --transport http tandem http://127.0.0.1:7433/mcp --header "Authorization: Bearer <span class="dim">hidden</span>"</pre><p>Tandem keeps only its hash. If you lost the command, make a new token. The old one stops working then.</p>`, `<span class="grow"></span>${btn('Make a new token', { c: 'main' })}`)),
  t('Two agents with the same initial', 'AGT-2, AGT-7', `${tabs(tab('a', 'attempts for 8841', { on: 1 }), tab('a', 'retry queue')).replace(A, Cl).replace(A, Co)}<div class="g-pad"><div class="g-frame soft">${table([['Agent'], ['Last call', '90px']], [row([`${Cl}<b>Claude Code</b>`, '10:44']), row([`${Co}<b>Code review</b>`, '10:41'])], 'tight')}</div><p class="mid">Both marks get their second letter, in every place at once. A single Claude Code stays C.</p></div>`),
  t('What masking does not cover', 'AGT-12', back('What Claude Code will see', `<ul class="checks"><li>${ic('ok')}<span><b>Results, errors, values and notes:</b> masked columns are replaced before they leave.</span></li><li><span style="color:var(--warning)">${ic('warn')}</span><span><b>Your SQL text:</b> sent as you typed it, because it has to edit it. An address in ${m("'a@example.com'")} reaches it.</span></li></ul><p class="mid">Put sensitive values in a parameter compared with a masked column. Then they are masked too.</p>`, '')),
  t('Server switched off', 'AGT-3', mid('The MCP server is off', 'Agents cannot call. Their tokens, tabs and notes stay. Your own work does not need it.', btn('Turn on', { c: 'main' }))),
  t('Port changed', 'AGT-3', back('The server now uses port 7434', `<p>These agents still call 7433 and will fail until you change it:</p><div class="g-frame soft">${table([['Agent'], ['', '150px']], [row([`${A}Claude Code`, btn('Copy new address', { c: 'bare' })], '', ['', 'num']), row([`${R}Report script`, btn('Copy new address', { c: 'bare' })], '', ['', 'num'])], 'tight')}</div><p class="mid">Payments terminal uses ${m('tandem mcp')} and finds the port itself.</p>`, '')),
], 'Connecting') + group('g-three', [
  t('Mode menu', 'AGT-4', modeMenu(radio(0, 'Off', 'Does not see this source') + radio(0, 'Draft', 'Writes SQL in tabs. You press Run.') + radio(0, 'Read', 'Also runs reads on its own') + radio(1, 'Write with approval', 'Also asks you to run writes'), 'staging-primary', 0, 'Write, ask', '<span>Going lower cancels 2 waiting requests.</span>')),
  t('Mode menu on production', 'AGT-4', modeMenu(radio(0, 'Off', 'Does not see this source') + radio(0, 'Draft', 'Writes SQL in tabs. You press Run.') + radio(1, 'Read', 'Also runs reads on its own') + radio(0, 'Write with approval', 'Locked on production', 'off'), 'prod-primary', 1, 'Read', `<span class="grow">Only its settings can unlock writes.</span>${btn('Open the source settings')}`)),
  t('Switch for writes on production', 'AGT-4', back('Write requests on prod-primary', `<div>${env('production')}</div><p>If you allow them, agents can ask to change data on <b>prod-primary</b>. Each write still waits for you before it runs, and again before it is committed.</p>${facts([['Runs as', `role ${m('tandem_agent')}`], ['May change', `${m('orders')} and ${m('payments')}`]])}<p class="mid">Applies to every agent. You can take it back at any time, which cancels what waits.</p>`, `${btn('Allow on prod-primary')}${btn('Keep it at Read', { c: 'focus', k: 'Esc' })}`)),
], 'Modes') + group('g-two', [
  t('Script for Read', 'SRC-6', roleTile(0)), t('Script for Write with approval', 'SRC-6', roleTile(1)),
  t('Test passed', 'SRC-6', back('tandem_agent works', `<ul class="checks"><li>${ic('ok')}<span>Connected to staging-primary in 38 ms.</span></li><li>${ic('ok')}<span>Can read 3 tables and 3 columns of ${m('customers')}.</span></li><li>${ic('ok')}<span>Can change ${m('orders')} and ${m('payments')}, and nothing else.</span></li><li>${ic('ok')}<span>Cannot read any of the 8 masked columns.</span></li></ul>`, `<span class="grow"></span>${btn('Use this role', { c: 'main' })}`)),
  t('Test finds masked columns it can read', 'SRC-6', back('tandem_agent can read 1 masked column', `${amber('customers.phone_2', 'The role may read it, so masking in the app is the only barrier.')}<div><div class="r" style="margin-bottom:6px"><span class="grow mid">Run this as the database owner, then test again</span>${btn('Copy')}</div><pre class="codeb">${sql('REVOKE SELECT (phone_2) ON customers FROM tandem_agent;')}</pre></div>`, `<span class="grow"></span>${btn('Use it anyway')}${btn('Test again', { c: 'main' })}`)),
], 'Its own database role'));

/* AGT-13, NOTE-1, APP-8, SAFE-3: what is left behind */
const pt = (name, ids, on, body, n = 0) => t(name, ids, panel(on, body, n));
const filterBar = `<div class="g-row" style="padding:8px 12px;border-bottom:1px solid var(--line)">${btn(`Payments terminal ${ic('down')}`)}${btn(`All sources ${ic('down')}`)}</div>`;
const toast = (title, text, when) => `<div class="g-toast"><span class="g-app"><i></i><i></i></span><b>${title}</b><span class="dim sm">${when}</span><span>${text}</span></div>`;
const noteBox = (label, text, under, b) => `<div class="g-write"><label class="b" for="g-${label.length}">${label}</label><textarea id="g-${label.length}" class="g-area">${text}</textarea>${under}<div class="r">${b}</div></div>`;
const sw = (on, t1) => `<li class="r" style="height:28px"><span class="grow">${t1}</span><span class="toggle ${on ? 'on' : ''}"><i></i></span></li>`;
const records = sheet('activity-notes', 'Activity and notes', 'What stays visible afterwards', 'The agent panel at its real width of 300 px, and the texts that reach you outside the window.', group('g-panels', [
  pt('Failed and refused calls', 'AGT-13', 'Activity', list([
    ['', A, 'Could not edit <b>attempts for 8841</b>', '10:41', more('You had changed the same line. It was given the current text.')],
    ['', A, 'Was refused a write on <b>prod-replica</b>', '10:40', more('Its mode is Read. The text is in <b>second capture of 8841</b>.') + `<span class="more">${btn('Go to the tab')}</span>`],
    ['', A, 'Query on <b>orders</b> failed', '10:39', more('42703, column o.total does not exist')],
    ['', A, 'Waited for <b>attempts for 8841</b>', '10:38', more('Asked 20 times in 41 s')],
    ['', A, 'Was told that agents are paused', '10:26', more('3 calls')]])),
  pt('Since you last looked', 'AGT-13', 'Activity', list([
    ['', A, 'Ran a query on <b>refunds</b>, 0 rows', '10:58', more('18 ms, received 0 rows')],
    ['', P, 'Ran a query on <b>payments</b>, 1 row', '10:57', more('44 ms, received 1 row')]]) + '<div class="g-since">You last looked at 10:55</div>' + list([
    ['', A, 'Ran a query on <b>payments</b>, 2 rows', '10:55', more('21 ms, received 2 rows')], ['', H, 'You let Claude Code read values from <b>customers.email</b>', '10:48', more('For one run on prod-replica')], ['', A, 'Asked for values from a masked column', '10:47', said('The start of the address shows whether one person ordered twice from two accounts.')]])),
  pt('Filter open', 'AGT-13', 'Activity', `<div style="position:relative">${filterBar}<ul class="pop" style="left:12px;top:36px;width:230px">${[[0, `${A}Claude Code`, '63'], [1, `${P}Payments terminal`, '12'], [0, `${R}Report script`, '0'], [0, `${H}You`, '9']].map(([o, n, c]) => `<li class="${o ? 'on' : ''}" tabindex="0" role="menuitemcheckbox" aria-checked="${!!o}">${tick(o)}${n}<span class="end">${c}</span></li>`).join('')}</ul></div>${list([
    ['', P, 'Ran a query on <b>payments</b>, 1 row', '10:57', more('44 ms, received 1 row')], ['', P, 'Asked to delete rows in <b>orders</b>', '10:42', more('Waiting for the open transaction')], ['', P, 'Ran a query on <b>payments</b>, 1 row', '10:38', more('39 ms, received 1 row')], ['', P, 'Read the columns of <b>payments</b>', '10:37', '']])}`),
  pt('Its tab is closed', 'AGT-13, TAB-1', 'Activity', list([
    ['', A, 'Ran a query on <b>refunds</b>, 0 rows', '10:58', more('18 ms, received 0 rows')],
    ['g-on', A, 'Ran a query on <b>payment_attempts</b>, 14 rows', '09:41', more('The tab <b>failed captures</b> is closed. Its rows are gone, its text is kept.') + `<span class="more r">${btn('Reopen the tab', { c: 'main' })}</span>`],
    ['', A, 'Opened <b>failed captures</b>', '09:41', said('Counting failures by hour.')]])),
], 'Activity') + group('g-panels', [
  pt('Only for this run', 'NOTE-1', 'Notes', list([['', H, '<b>This tab</b>', '10:30', more('Dùng lại câu này cho báo cáo sự cố.')]]) + noteBox('Note on row 11, id 8841', 'Khách gọi lên tổng đài lúc 10:20, bị trừ tiền hai lần.‸'.replace('‸', ''), `<p><b>Only for this run.</b> <span class="mid">These rows come from 3 tables, so the note cannot find its row again.</span></p>`, btn('Add note', { c: 'main', k: '⌘↩' }) + btn('Discard'))),
  pt('Its row is not here', 'NOTE-1', 'Notes', list([['', H, '<b>Row 3, id 8841</b>', '10:33', more('Ưu tiên đơn này.')],
    ['gone', A, '<b>Order 8838</b>', '10:36', more('Two captures as well, same provider.') + '<span class="more gone">Row not in this result</span>'], ['gone', H, '<b>Order 8812</b>', '10:20', more('Đã hoàn tiền, không cần làm gì.') + '<span class="more gone">Row not in this result</span>']])),
  pt('Edit your own note', 'NOTE-1', 'Notes', list([['', A, '<b>Row 11, status</b>', '10:33', acts('Two captures at the provider for this order.', btn('Delete', { c: 'bare' }))]]) + noteBox('Your note on row 6, total_vnd', 'Đối chiếu lại với cổng thanh toán. Kế toán đã xác nhận số tiền.', '', btn('Save', { c: 'main', k: '⌘↩' }) + btn('Discard') + '<span class="grow"></span>' + btn('Delete', { c: 'bare' }))),
  pt('Deleted, with the way back', 'NOTE-1', 'Notes', list([['', H, '<b>Row 11, id 8841</b>', '10:33', more('Khách gọi lên tổng đài lúc 10:20, bị trừ tiền hai lần.')], ['gone', A, 'Note on row 11, status', '', acts('You deleted it', btn('Undo', { k: '⌘Z' }))], ['', H, '<b>This tab</b>', '10:30', more('Dùng lại câu này cho báo cáo sự cố.')]])),
], 'Notes') + group('g-three', [
  t('Notifications, only while Tandem is in the background', 'APP-8', `<div class="g-desk">${toast('Claude Code is waiting for you', 'A write on staging-primary needs your approval.', 'now')}${toast('Claude Code is waiting for you', 'It asks for masked values on prod-replica.', 'now')}${toast('Commit or roll back?', 'A write on staging-primary rolls back in 2 minutes.', 'now')}${toast('15 seconds left', 'The write on staging-primary is about to roll back.', 'now')}${toast('Your run finished', 'prod-replica answered after 14 s.', 'now')}</div>`),
  t('Which ones, and the Dock icon', 'APP-8', `<div class="g-pad"><div class="r" style="gap:16px"><span class="g-app" style="width:48px;height:48px;border-radius:11px;gap:5px"><i style="width:13px;height:13px"></i><i style="width:13px;height:13px"></i><span class="g-badge">3</span></span><p class="grow mid">The Dock icon counts requests that wait for you. It stays until you decide.</p></div>
    <div><b>Notify me when</b><ul>${sw(1, 'a request waits for approval')}${sw(1, 'a write waits for commit')}${sw(1, '15 seconds are left')}${sw(1, 'my own run took over 10 s')}</ul></div><p class="mid">A notification names the source and the kind, never the statement or a value. Clicking it opens the tab. You cannot approve from it.</p></div>`),
  t('Delete old audit entries', 'SAFE-3', back('Delete audit entries up to a date', `<label class="rowf" for="g-del"><span>Up to and with</span><input id="g-del" class="field mono" value="2026-12-15" style="width:130px"></label><p><b>318 entries</b> from 12 to 15 December 2026 will be deleted. They cannot be brought back.</p><p class="mid">One entry stays and says that you deleted them, and when.</p>`, `${btn('Delete 318 entries')}${btn('Keep them', { c: 'focus', k: 'Esc' })}`)),
], 'Outside the panel'));

export { P, R, m, quiet, amber, table, row, back, steps, group, unmaskBox };
export const screens = [maskedRead, requests, cards, endings, agents, setup, masking, allowFunction, audit, versions, runChanged, work, records];
