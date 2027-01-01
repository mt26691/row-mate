import { esc, ic, H, A, env, btn, sql, editor, val, grid, tab, tabs, source, tools, paramRow, rowTools, notice, send, rtabs, sidebar, feedItem, panel, shell, stat, zone, budget } from './lib.mjs';

const vnd = n => n.toLocaleString('en-US');
const names = ['Nguyễn Thị Hằng', 'Đỗ Quốc Bảo', 'Trần Ngọc Ánh', 'Lê Hữu Phước', 'Phạm Thùy Dương', 'Vũ Đình Khuê', 'Hoàng Mỹ Lệ', 'Bùi Tuấn Kiệt', 'Đặng Thu Uyên', 'Ngô Bảo Ngọc', 'Dương Khánh Vy', 'Lý Gia Hưng'];
const mails = ['hang.nt', 'bao.dq', 'anh.tn', 'phuoc.lh', 'duong.pt', 'khue.vd', 'le.hm', 'kiet.bt', 'uyen.dt', 'ngoc.nb', 'vy.dk', 'hung.lg'];
const errs = ['provider returned 504', null, 'lock timeout on payments', '', 'lock timeout on payments', null, '   ', 'lock timeout on payments'];
const pad = n => String(n).padStart(2, '0');
const orders = Array.from({ length: 34 }, (_, i) => {
  // Order 8841 is row 11, created at 10:11:57, ten seconds before the log entry that started this.
  const at = 717 + (10 - i) * 31 + (i * 7) % 11 - 4, total = [1290000, 458000, 2150000, 89000, 730000, 1045000, 319000][i % 7] + (i * 1000);
  return [String(8871 - i * 3 - (i % 2)), `2027-01-01 10:${pad(Math.floor(at / 60))}:${pad(at % 60)}+07`, 'capturing', names[i % 12], `${mails[i % 12]}@example.com`, vnd(total), i % 3 ? 'card_gateway' : 'qr_gateway', errs[i % 8]];
});
const orderCols = [['id', 'int8', { num: 1 }], ['created_at', 'timestamptz'], ['status', 'order_status'], ['full_name', 'text'], ['email', 'text', { masked: 1 }], ['total_vnd', 'numeric', { num: 1 }], ['provider', 'text'], ['last_error', 'text']];
const sel = [3, 4, 5, 6], selSum = sel.reduce((s, y) => s + +orders[y][5].replaceAll(',', ''), 0);

const ordersSql = [
  ['-- Đơn hàng kẹt ở "capturing", kèm lỗi thanh toán gần nhất', { in: 0 }],
  ['SELECT o.id, o.created_at, o.status, c.full_name, c.email,', { in: 1, by: 'h' }],
  ['       o.total_vnd, p.provider, p.last_error', { in: 1, by: 'h' }],
  ['FROM orders o', { in: 1 }],
  ['JOIN customers c ON c.id = o.customer_id', { in: 1 }],
  ['LEFT JOIN payments p ON p.order_id = o.id', { in: 1, by: 'a' }],
  ["WHERE o.status = 'capturing'", { in: 1, by: 'h' }],
  ['  AND o.created_at >= :since‸', { in: 1, by: 'h', cur: 1 }],
  ['ORDER BY o.created_at DESC;', { in: 1 }],
  ['', {}],
  ["SELECT count(*) FROM payments WHERE status = 'capture_failed';", {}],
];

const feed = [
  ['live', A, 'Running a query on <b>payment_attempts</b>', '10:32', `<span class="more r"><span class="grow">1.8 s so far, limit 1,000 rows</span>${btn('Cancel', { c: 'bare', k: '⌘.' })}</span>`],
  ['', A, 'Opened <b>attempts for 8841</b>', '10:32', '<span class="more q">“Checking whether both captures reached the provider.”</span>'],
  ['', A, 'Read the columns of <b>payments</b> and <b>payment_attempts</b>', '10:31', ''],
  ['', A, 'Read your result <b>orders by status</b>', '10:31', '<span class="more">Received 20 of 34 rows, email masked</span>'],
  ['', H, 'You sent 1 row to Claude Code', '10:31', '<span class="more">Order 8841, prompt copied</span>'],
  ['', A, 'Added a join to <b>orders by status</b>', '10:29', `<span class="more r"><span class="grow">1 line</span>${btn('Undo', { c: 'bare' })}</span>`],
  ['', A, 'Searched tables for “capture”', '10:28', '<span class="more">3 matches on prod-replica</span>'],
  ['', H, 'You resumed agents', '10:27', ''],
];
const activity = (items = feed) => panel('Activity', `<ul class="feed">${items.map(([c, ...r]) => feedItem(...r, c)).join('')}</ul>`);

const ordersPane = (agentBadge = 'running', noted = 0) => `<section class="pane">${tabs(tab('h', 'orders by status', { on: 1 }), tab('a', 'attempts for 8841', { badge: agentBadge }), tab('h', 'checkout-api errors', { icon: 'logs' }))}
  <div class="work production">${tools({ right: send })}
  ${editor(ordersSql)}
  ${paramRow('p-since', 'since', '2027-01-01 10:00:00+07', 'timestamptz')}
  <div class="res">${rtabs('Results', rowTools)}
  <div class="scroll">${grid(orderCols, orders, { cell: (y, x) => noted ? (y === 10 && x === 2 ? 'noted by-a' : y === 10 && x === 0 ? 'noted sel a1' : y === 5 && x === 5 ? 'noted' : '') : x === 5 && sel.includes(y) ? `sel ${y === 3 ? 'a1' : ''}` : '' })}</div></div></div></section>`;

const ordersStatus = stat('Connected', 'PostgreSQL 16.4', '34 rows, all loaded', '184 ms', 'Revision 12', `Selected 4: sum <b>${vnd(selSum)}</b>, average <b>${vnd(selSum / 4)}</b>`) + budget;

// groups: [name, rows of [icon or mark, text, where it is, key]]. The typed part is bold. A command has the name of its button.
const palette = (typed, groups) => `<div class="pop pal" role="dialog" aria-label="Search"><div class="q">${typed}<span class="caret h"></span></div>${groups.map(([g, rows], y) => `<div class="g">${g}</div><ul>${rows.map(([i, t, where = '', end = ''], x) =>
  `<li class="${y + x ? '' : 'on'}">${i && !i.startsWith('<') ? ic(i) : i}<span>${t}</span><span class="dim">${where}</span><span class="end">${end}</span></li>`).join('')}</ul>`).join('')}</div>`;
const agentPalette = palette('pa', [
  ['Tables', [['table', '<b>pa</b>yments', 'prod-replica, public', 'Open rows'], ['table', '<b>pa</b>yment_attempts', 'prod-replica, public'], ['table', '<b>pa</b>yments', 'staging-primary, public']]],
  ['Tabs', [[A, 'attempts for 8841', 'reads <b>pa</b>yment_attempts']]],
  ['Commands', [['', '<b>Pa</b>use agents', '', '<kbd>⌘⇧.</kbd>'], ['', 'Hide the agent <b>pa</b>nel', '', '<kbd>⌘2</kbd>']]],
]);

const notes = panel('Notes', `<ul class="feed">${[
  ['live', H, '<b>Row 11, id 8841</b>', '10:33', '<span class="more">Khách gọi lên tổng đài lúc 10:20, bị trừ tiền hai lần. Ưu tiên đơn này.</span>'],
  ['', A, '<b>Row 11, status</b>', '10:33', '<span class="more">Still “capturing”, but the provider has two captures for it: cap_3QkV8841b and cap_3QkV8841c.</span>'],
  ['', H, '<b>Row 6, total_vnd</b>', '10:31', '<span class="more">Đối chiếu lại với cổng thanh toán.</span>'],
  ['', H, '<b>This tab</b>', '10:30', '<span class="more">Dùng lại câu này cho báo cáo sự cố.</span>'],
].map(([c, ...r]) => feedItem(...r, c)).join('')}</ul><div style="padding:10px 12px;border-top:1px solid var(--line)"><input id="note" class="field" placeholder="Add a note to row 11" aria-label="Add a note to row 11"></div>`);

const workspace = {
  id: 'workspace', name: 'Workspace', states: {
    'Agent working': shell({ doing: 'running a query on payment_attempts', follow: false, main: ordersPane(), right: activity(), status: ordersStatus }),
    'Agents paused': shell({ paused: true, main: ordersPane('cancelled'), status: ordersStatus, right: activity([
      ['', H, '<b>You paused agents</b>', '10:32', '<span class="more">New calls are told you paused them. Nothing runs until you resume.</span>'],
      ['', A, 'Query on <b>payment_attempts</b> cancelled by the pause', '10:32', '<span class="more">After 1.9 s, no rows loaded</span>'], ...feed.slice(1)]) }),
    'Notes': shell({ doing: 'idle', follow: false, main: ordersPane('', 1), right: notes, status: stat('Connected', 'PostgreSQL 16.4', '34 rows, all loaded', '184 ms', 'Revision 12', '4 notes') + budget }),
    'Command palette': shell({ doing: 'running a query on payment_attempts', follow: false, main: ordersPane(), right: activity(), status: ordersStatus, over: agentPalette }),
  },
};

/* ---- agent edits a tab ---- */
const attemptCols = [['id', 'int8', { num: 1 }], ['payment_id', 'int8', { num: 1, fk: 1 }], ['attempt_no', 'int4', { num: 1 }], ['status', 'attempt_status'], ['provider_ref', 'text'], ['created_at', 'timestamptz'], ['error_code', 'text']];
const attempts = [
  ['20117', '9127', '1', 'timed_out', 'cap_3QkV8841a', '2027-01-01 10:12:04.118+07', 'lock_timeout'],
  ['20118', '9127', '2', 'captured', 'cap_3QkV8841b', '2027-01-01 10:12:07.412+07', null],
  ['20121', '9128', '3', 'captured', 'cap_3QkV8841c', '2027-01-01 10:12:09.950+07', null],
];
const editPane = (ed, right, res) => `<section class="pane">${tabs(tab('h', 'orders by status'), tab('a', 'attempts for 8841', { on: 1 }), tab('h', 'checkout-api errors', { icon: 'logs' }))}
  <div class="work production">${tools({ right })}${ed}
  ${paramRow('p-oid', 'order_id', '8841', 'int8')}
  <div class="res">${rtabs('Results', res)}<div class="scroll">${grid(attemptCols, attempts)}</div></div></div></section>`;
const applied = editor([
  ['-- Why was order 8841 charged twice?', { by: 'a' }],
  ['SELECT pa.id, pa.payment_id, pa.attempt_no, pa.status,', { in: 1, by: 'a' }],
  ['       pa.provider_ref, pa.created_at, pa.error_code', { in: 1, by: 'h' }],
  ['FROM payment_attempts pa', { in: 1, by: 'a' }],
  ['JOIN payments p ON p.id = pa.payment_id', { in: 1, by: 'a' }],
  ['WHERE p.order_id = :order_id', { in: 1, by: 'h' }],
  ["⟦  AND pa.created_at >= timestamptz '2027-01-01 10:00+07'⟧", { in: 1, by: 'a' }],
  ["⟦  AND pa.status <> 'voided'⟧⁁", { in: 1, by: 'a' }],
  ['ORDER BY pa.created_at;', { in: 1, by: 'a' }],
]);
const proposal = `<div class="pwrap"><div class="prop"><header>${A}<span class="grow cut"><b>Claude Code suggests 1 change.</b> <span class="mid">Held back because you are typing here.</span></span>${btn('Accept', { k: '⌃⌘Y' })}${btn('Reject', { c: 'bare', k: '⌃⌘N' })}</header>
  <span class="del">       <s>pa.provider_ref, pa.created_at, pa.error_code</s></span><span class="add">       pa.provider_ref, pa.created_at, pa.error_code,
       <b>pa.idempotency_key</b></span></div></div>`;
const typing = editor([
  ['-- Why was order 8841 charged twice?', { by: 'a' }],
  ['SELECT pa.id, pa.payment_id, pa.attempt_no, pa.status,', { in: 1, by: 'a' }],
  ['       pa.provider_ref, pa.created_at, pa.error_code', { in: 1, by: 'h', after: proposal }],
  ['FROM payment_attempts pa', { in: 1, by: 'a' }],
  ['JOIN payments p ON p.id = pa.payment_id', { in: 1, by: 'a' }],
  ['WHERE p.order_id = :order_id', { in: 1, by: 'h' }],
  ["  AND pa.created_at >= timestamptz '2027-01-01 10:00+07'", { in: 1, by: 'a' }],
  ["  AND pa.status <> 'voided'", { in: 1, by: 'a' }],
  ['ORDER BY pa.created_at, pa.att‸', { in: 1, by: 'h', cur: 1 }],
]).replace('class="ed"', 'class="ed" style="overflow:visible;z-index:3"').replace('<span class="caret h"></span>', '<span class="caret h"><ul class="pop" style="left:-26px;top:calc(100% + 3px);width:260px"><li class="on"><span class="mono">attempt_no</span><span class="end">int4</span></li></ul></span>');
const editFeed = first => activity([first,
  ['', A, 'Ran a query on <b>payment_attempts</b>, 3 rows', '10:33', '<span class="more">212 ms, received 3 rows</span>'],
  ['', H, 'You edited <b>attempts for 8841</b>', '10:33', '<span class="more">2 lines</span>'], ...feed.slice(1, 5)]);
const agentEdit = {
  id: 'agent-edit', name: 'Agent edits a tab', states: {
    'Edit applied': shell({ doing: 'editing attempts for 8841', main: editPane(applied, notice(A, 'Claude Code changed 2 lines'), '<span class="mid">Result of revision 4. The text has changed since.</span>'), side: sidebar('payment_attempts'),
      right: editFeed(['live', A, 'Edited <b>attempts for 8841</b>', '10:34', '<span class="more">Added 2 conditions, revision 5</span><span class="more q">“Limiting to the incident window.”</span>']), status: stat('Connected', 'PostgreSQL 16.4', '3 rows, all loaded', '212 ms', 'Revision 5, by Claude Code') + budget }),
    'You are typing': shell({ doing: 'waiting for you in attempts for 8841', follow: false, main: editPane(typing, `<span class="r notice mid">Following is off while you type</span>`, '<span class="mid">Result of revision 4. The text has changed since.</span>'), side: sidebar('payment_attempts'),
      right: editFeed(['live', A, 'Suggested a change to <b>attempts for 8841</b>', '10:34', '<span class="more q">“The same key on both captures would rule out a retry bug.”</span>']), status: stat('Connected', 'PostgreSQL 16.4', '3 rows, all loaded', '212 ms', 'Revision 9, by you') + budget }),
  },
};

/* ---- approval ---- */
const upd = ["UPDATE orders", "SET status = 'payment_failed', updated_at = now()", "WHERE status = 'capturing'", "  AND created_at < now() - interval '10 minutes';"];
const idx = ['CREATE INDEX CONCURRENTLY idx_orders_status_created', '  ON orders (status, created_at);'];
// The card shows the exact statement, so the editor stays hidden until the human chooses Edit first.
const apPane = (name, badge, body, hint = 'Editing the text cancels this request.') => `<section class="pane">${tabs(tab('h', 'orders by status'), tab('a', name, { on: 1, badge }), tab('h', 'checkout-api errors', { icon: 'logs' }))}
  <div class="work other"><div class="tools">${source('staging-primary', 'staging')}<span class="grow"></span><span class="dim">${hint}</span></div>
  <div class="scroll">${body}</div></div></section>`;
const apPanel = (title, sub) => panel('Approvals', `<ul class="feed"><li class="live">${A}<span><b>${title}</b></span><time>10:41</time><span class="more">${sub}</span></li></ul><div class="sec">Decided today</div><ul class="feed">
  ${feedItem(A, 'Delete 12 test orders on staging-primary', '09:20', `<span class="more">${H} You rejected it</span><span class="more q">“Keep them, QA is using them.”</span>`)}
  ${feedItem(A, 'Update 1 row in <b>feature_flags</b> on staging-primary', '09:04', `<span class="more">${H} You committed it, 1 row</span>`)}</ul>`, 1);
const facts = rows => `<dl class="facts">${rows.map(([a, b]) => `<dt>${a}</dt><dd>${b}</dd>`).join('')}</dl>`;
const reject = `<input id="why" class="field grow" placeholder="Note to Claude Code" aria-label="Note to Claude Code">${btn('Reject', { c: 'big', k: '⌃⌘N' })}`;
const before = [['8790', 'capturing', 'payment_failed', '2027-01-01 10:02:51+07'], ['8787', 'capturing', 'payment_failed', '2027-01-01 10:02:08+07'], ['8783', 'capturing', 'payment_failed', '2027-01-01 10:01:25+07'], ['8780', 'capturing', 'payment_failed', '2027-01-01 10:00:42+07'], ['8776', 'capturing', 'payment_failed', '2027-01-01 10:00:11+07']];
const apStatus = stat('Connected', 'PostgreSQL 16.4', 'Waiting for you', 'Revision 3, by Claude Code') + budget;
const approval = {
  id: 'approval', name: 'Approval', states: {
    'Waiting for approval': shell({ doing: 'waiting for your approval', side: sidebar('staging-primary'), status: apStatus, right: apPanel('Update orders on staging-primary', 'About 37 rows. Waiting 0:42.'),
      main: apPane('release stuck orders', 'needs approval', `<div class="card"><header>${A}<h3 class="grow">Claude Code wants to change data</h3>${env('staging')}</header><div class="in">
      <pre>${sql(upd.join('\n'))}</pre>${facts([['Changes', 'About <b>37 rows</b> in <span class="mono">public.orders</span>, estimated by the planner'], ['Source', 'staging-primary, as role <span class="mono">tandem_agent</span>'], ['Statement', 'UPDATE with a WHERE clause'], ['Reason given', '“These orders will never capture. Marking them failed lets the retry job pick them up.”']])}
      <p class="mid">It runs in a transaction. You see the changed rows first, then commit or roll back.</p></div>
      <footer>${btn('Run, then ask to commit', { c: 'main big', k: '⌃⌘R' })}${btn('Edit first', { c: 'big' })}<span class="sep" style="margin:0 4px"></span>${reject}</footer></div>`) }),
    'Waiting for commit': shell({ doing: 'waiting for you to commit', side: sidebar('staging-primary'), status: stat('Connected', 'Transaction open', '37 rows changed, not committed', '96 ms') + budget, right: apPanel('Commit 37 rows on staging-primary?', 'Rolls back on its own in 1:34.'),
      main: apPane('release stuck orders', 'not committed', `<div class="card"><header>${A}<h3 class="grow">37 rows changed, not committed yet</h3>${env('staging')}</header><div class="in">
      <div class="r" style="gap:16px"><span class="clock">1:34</span><div class="grow"><div class="meter"><i style="width:78%"></i></div><p class="mid" style="margin-top:6px">Rolls back at zero. Until then, other sessions cannot update these 37 rows.</p></div></div><pre>${sql(upd.join('\n'))}</pre></div>
      <div style="border-top:1px solid var(--line);overflow:auto">${grid([['id', 'int8', { num: 1 }], ['status', 'before → after'], ['updated_at', 'before → after'], ['created_at', 'timestamptz']], before.map(([id, a, b, t]) => [id, { html: `<span class="old">${a}</span> → <span class="new">${b}</span>` }, { html: `<span class="old">${t.slice(11, 19)}</span> → <span class="new">10:41:22</span>` }, t]))}</div>
      <footer>${btn('Commit 37 rows', { c: 'main big', k: '⌃⌘K' })}${btn('Roll back', { c: 'big', k: '⌃⌘N' })}<span class="grow"></span><span class="dim sm">Showing 5 of 37</span></footer></div>`, 'Transaction open on staging-primary') }),
    'Cannot be rolled back': shell({ doing: 'waiting for your approval', side: sidebar('staging-primary'), status: apStatus, right: apPanel('Create an index on staging-primary', 'Cannot be rolled back. Waiting 0:08.'),
      main: apPane('index for stuck orders', 'needs approval', `<div class="card"><header>${A}<h3 class="grow">Claude Code wants to create an index</h3>${env('staging')}</header><div class="in">
      <div class="note"><b>Cannot be rolled back</b><span>PostgreSQL does not allow this statement inside a transaction. It takes effect as it runs. If it fails partway, it leaves an invalid index that you have to drop.</span></div>
      <pre>${sql(idx.join('\n'))}</pre>${facts([['Affects', '<span class="mono">public.orders</span>, about 8.4M rows to scan'], ['Source', 'staging-primary, as role <span class="mono">tandem_agent</span>'], ['Reason given', '“The stuck-order query scans the whole table.”']])}</div>
      <footer>${btn('Run without rollback', { c: 'main big', k: '⌃⌘R' })}${btn('Edit first', { c: 'big' })}<span class="sep" style="margin:0 4px"></span>${reject}</footer></div>`) }),
  },
};

/* ---- logs beside SQL ---- */
// Sample counts per two-minute bucket, 10:00 to 11:00: [error, warning, info and below]
const buckets = [[0, 1, 22], [0, 0, 25], [1, 2, 21], [0, 1, 24], [2, 3, 26], [9, 8, 30], [38, 14, 33], [31, 12, 29], [17, 9, 27], [8, 6, 24], [5, 4, 26], [3, 3, 23], [1, 2, 25], [1, 1, 22], [0, 2, 24], [0, 0, 23], [0, 1, 26], [1, 0, 22], [0, 1, 21], [0, 0, 24], [0, 1, 25], [0, 0, 22], [1, 1, 23], [0, 0, 24], [0, 1, 20], [0, 0, 23], [0, 0, 22], [0, 1, 25], [0, 0, 21], [0, 0, 22]];
const loaded = buckets.flat().reduce((a, b) => a + b), top = Math.max(...buckets.map(b => b[0] + b[1] + b[2]));
const sum = k => buckets.reduce((a, b) => a + b[k], 0);
const hist = `<div class="hist"><div class="r" style="margin-bottom:6px"><b class="sm">${loaded} loaded entries</b><span class="dim sm">not the full count in Cloud Logging</span><span class="grow"></span><span class="key"><span><i style="background:var(--error-mark)"></i>Error ${sum(0)}</span><span><i style="background:var(--warning-mark)"></i>Warning ${sum(1)}</span><span><i style="background:var(--quiet-mark)"></i>Info ${sum(2)}</span></span></div>
  <div class="bars">${buckets.map((b, i) => `<div class="bk" data-tip="10:${pad(i * 2)} to ${i === 29 ? '11:00' : '10:' + pad(i * 2 + 2)}&#10;Error ${b[0]}, warning ${b[1]}, info ${b[2]}">${['E', 'W', 'I'].map((c, k) => b[k] ? `<i class="${c}" style="height:${b[k] / top * 100}%"></i>` : '').join('')}</div>`).join('')}<div class="brush" style="left:${5 / 30 * 100}%;width:${4 / 30 * 100}%"></div></div>
  <div class="ticks"><span>10:00</span><span>10:15</span><span>10:30</span><span>10:45</span><span>11:00</span></div></div>`;
const logs = [
  ['10:12:10.031', 'I', 'checkout-api', 'order 8841 marked paid'], ['10:12:09.958', 'W', 'checkout-api', 'duplicate capture accepted for order 8841'], ['10:12:09.411', 'I', 'payment-worker', 'retry 3 scheduled by sweeper'],
  ['10:12:07.412', 'E', 'checkout-api', 'capture failed: lock timeout on payments', 1], ['10:12:07.120', 'I', 'payment-worker', 'retry 2 started'], ['10:12:06.870', 'E', 'checkout-api', 'capture failed: lock timeout on payments'],
  ['10:12:06.302', 'W', 'payment-worker', 'slow statement, 2,004 ms'], ['10:12:05.977', 'E', 'checkout-api', 'capture failed: lock timeout on payments'], ['10:12:04.118', 'E', 'checkout-api', 'capture failed: lock timeout on payments'],
  ['10:12:03.640', 'I', 'checkout-api', 'POST /orders/8841/capture'], ['10:12:02.215', 'I', 'checkout-api', 'GET /orders/8841'], ['10:12:01.008', 'W', 'payment-worker', 'queue depth 412'], ['10:12:00.551', 'I', 'checkout-api', 'POST /orders/8838/capture'], ['10:11:59.902', 'I', 'checkout-api', 'POST /orders/8836/capture'], ['10:11:57.204', 'I', 'checkout-api', 'POST /orders, created 8841'],
];
const json = `<div class="json"><div><span class="dim">insertId:</span> <span class="s">"1k9x2c4f8a1b7"</span></div><div>${ic('down')} <span class="dim">jsonPayload</span></div>
  <div style="padding-left:22px"><span class="dim">message:</span> <span class="s">"capture failed: lock timeout on payments"</span></div>
  <div class="on" style="padding-left:30px"><span class="dim">order_id:</span> <span class="n">8841</span><span class="acts">${btn('Add to filter')}${btn('Exclude')}${btn('Show as column')}${btn('Open payments by order', { c: 'main' })}</span></div>
  <div style="padding-left:22px"><span class="dim">waited_ms:</span> <span class="n">2000</span></div><div>${ic('right')} <span class="dim">resource</span> <span class="dim">{ cloud_run_revision }</span></div>
  <div><span class="dim">trace:</span> <span class="s">"…/traces/4bf92f3577b34da6"</span><span class="acts">${btn('Show this trace')}</span></div></div>`;
const lql = t => esc(t).replace(/(&quot;.*?&quot;)/g, '<span class="s">$1</span>').replace(/\b(AND|OR|NOT)\b/g, '<span class="k">$1</span>').replace(/(?<==)([A-Z]+)\b/g, '<span class="n">$1</span>').replace('‸', '<span class="caret h"></span>');
const sevName = { E: 'ERR', W: 'WRN', I: 'INF' };
const logPane = `<section class="pane back" style="flex:1.12">${tabs(tab('h', 'checkout-api errors', { on: 1, icon: 'logs' }), tab('h', 'orders by status'))}<div class="work production">
  <div class="tools"><button class="btn">${ic('logs')}checkout-logs ${env('production')}${ic('down')}</button><button class="btn">${ic('clock')}10:00 to 11:00, UTC+7 ${ic('down')}</button>${btn('Run', { c: 'main', k: '⌘↩' })}<span class="grow"></span><span class="toggle" title="Poll every 5 seconds"><i></i>Follow new entries</span></div>
  ${editor([['resource.type="cloud_run_revision"', { in: 1 }], ['resource.labels.service_name=("checkout-api" OR "payment-worker")', { in: 1, by: 'h' }]], { hl: lql })}
  ${hist}<div class="logs">${logs.map(([t, s, sv, m, o]) => `<div class="log ${o ? 'open' : ''}">${ic(o ? 'down' : 'right')}<span class="dim">${t}</span><span class="sv ${s}">${sevName[s]}</span><span class="mid cut">${sv}</span><span class="cut">${esc(m)}</span></div>${o ? json : ''}`).join('')}</div></div></section>`;
const payCols = [['id', 'int8', { num: 1 }], ['status', 'payment_status'], ['provider_ref', 'text'], ['amount_vnd', 'numeric', { num: 1 }], ['captured_at', 'timestamptz']];
const pays = [['9127', 'captured', 'cap_3QkV8841b', '99,000', '2027-01-01 10:12:07+07'], ['9128', 'captured', 'cap_3QkV8841c', '99,000', '2027-01-01 10:12:09+07']];
const sqlPane = `<section class="pane">${tabs(tab('h', 'payments by order', { on: 1 }), tab('a', 'attempts for 8841'))}<div class="work production">${tools()}
  <div class="from"><span class="dim">Opened from</span><a href="#logs">log entry 10:12:07.412</a><span class="mono dim">jsonPayload.order_id</span></div>
  ${editor([['SELECT id, status, provider_ref, amount_vnd, captured_at', { in: 1 }], ['FROM payments', { in: 1 }], ['WHERE order_id = :order_id', { in: 1 }], ['ORDER BY captured_at;', { in: 1 }]])}
  <div class="params"><label class="mono" for="p-o2">:order_id</label><input id="p-o2" class="field mono" value="8841" style="width:110px"><span class="dim">int8, from the log entry</span></div>
  <div class="res">${rtabs('Results')}<div class="scroll">${grid(payCols, pays, { cell: (y, x) => y === 1 && x === 2 ? 'sel a1' : '' })}</div>
  <ul class="pop" style="left:150px;top:126px;width:300px"><li class="on">Find cap_3QkV8841c in checkout-logs</li><li>Copy<span class="end"><kbd>⌘C</kbd></span></li><li>Add a note</li><li>Send to agent<span class="end"><kbd>⌘⇧A</kbd></span></li></ul></div></div></section>`;
const logView = { id: 'logs', name: 'Logs beside SQL', states: { Default: shell({ doing: 'idle', follow: false, side: '', main: logPane + sqlPane, status: stat('Connected', `${loaded} entries loaded`, 'Oldest 10:00:01', '2 rows in payments by order', '38 ms') + budget }) } };

/* ---- connection setup ---- */
const f = (l, v, id, c = 'mono') => `<label class="rowf" for="${id}"><span>${l}</span><input id="${id}" class="field ${c}" value="${esc(v)}"></label>`;
const modes = [['Off', 'Does not see this source'], ['Draft', 'Writes SQL in tabs. You press Run.'], ['Read', 'Also runs reads on its own'], ['Write with approval', 'Locked on production until you turn it on in this source’s settings']];
/* ---- first use ---- */
export const emptySide = `<aside class="side"><div class="sec">Sources <button class="btn bare" title="Add source">${ic('plus')}</button></div><p class="dim" style="padding:4px 12px;font-size:12px">Sources you add appear here.</p></aside>`;
const firstTab = name => `<section class="pane">${tabs(tab('h', name, { on: 1, icon: '' }))}`;
// Phase 1 knows PostgreSQL only. all: also logs and agents.
const startBody = all => `<div><h1>Add a source to start</h1><p class="mid" style="margin-top:4px">Found on this Mac. Nothing connects until you choose it.</p></div>
    <ul class="pick">${[['db', 'replica-1.db.example.com / checkout', 'PostgreSQL, from ~/.pgpass'], ['db', 'localhost:5432 / checkout_dev', 'PostgreSQL, from ~/.pgpass'], ['db', 'service “staging”', 'PostgreSQL, from ~/.pg_service.conf'], ['logs', 'checkout-prod', 'Google Cloud logs, gcloud in /opt/homebrew/bin']].slice(0, all ? 4 : 3).map(([i, n, d], k) => `<li>${ic(i)}<span class="cut">${n}</span><span class="dim sm">${d}</span>${btn('Add', { c: k ? '' : 'main' })}</li>`).join('')}</ul>
    <div class="r">${btn('Enter PostgreSQL details', { c: 'big' })}${all ? btn('Set up Google Cloud logs', { c: 'big' }) : ''}</div>`;
const first = { id: 'first-use', name: 'First use', states: {
  'No source': shell({ solo: 1, side: emptySide, status: stat('No source connected') + zone, main: `<section class="pane"><div class="tabs"><div class="tab on">Start</div><div class="tab" title="New tab ⌘T">${ic('plus')}</div></div><div class="start">${startBody()}</div></section>` }),
  'No source, with logs and agents': shell({ doing: '', side: emptySide, status: stat('No source connected') + zone, main: `${firstTab('Start')}<div class="start">${startBody(1)}
    <p class="mid">You can connect Claude Code afterwards. It sees only the sources you allow.</p></div></section>` }),
  'Connect an agent': shell({ doing: '', side: sidebar('prod-replica', 1), status: stat('Connected', 'PostgreSQL 16.4', 'MCP server on 127.0.0.1:7433') + zone, main: `${firstTab('Connect an agent')}<div class="start"><div><h1>Connect Claude Code</h1><p class="mid" style="margin-top:4px">Run this in the terminal where you use Claude Code. Each client gets its own token, which you can revoke.</p></div>
    <div><div class="r" style="margin-bottom:6px"><span class="seg"><span class="on">Claude Code</span><span>Other client, JSON</span></span><span class="grow"></span>${btn('Copy command', { c: 'main' })}</div>
    <pre class="codeb">claude mcp add --transport http tandem http://127.0.0.1:7433/mcp \\
  --header "Authorization: Bearer tdm_••••••••••••4f2a"</pre><p class="dim sm" style="margin-top:6px">The copied command contains the full token.</p></div>
    <div class="r">${ic('clock')}<span>Waiting for the first call from Claude Code</span></div>
    <div><h2 style="margin-bottom:8px">What it can do once connected</h2><ul class="pick"><li>${ic('db')}<span class="r">prod-replica ${env('production')}</span><span class="mid">Runs reads. Cannot write.</span>${btn('Change')}</li></ul></div>
    <p class="mid">Everything it does shows up in a tab you can see. Pause it at any time with <kbd>⌘⇧.</kbd></p></div></section>` }),
} };

/* ---- state sheet ---- */
const mini = grid([['id', 'int8', { num: 1 }], ['status', 'order_status'], ['total_vnd', 'numeric', { num: 1 }], ['last_error', 'text']], orders.slice(0, 4).map(r => [r[0], r[2], r[5], r[7]]));
const mid = (t, p, a = '') => `<div class="mid-c"><strong>${t}</strong><p>${p}</p>${a ? `<div class="r" style="justify-content:center">${a}</div>` : ''}</div>`;
// id: the feature the tile belongs to, as in FEATURES.md.
const tile = (t, b, id = '', c = '', box = '') => `<div class="tile ${c}"><h3>${t}${id ? `<span class="id">${id}</span>` : ''}</h3><div class="box ${box}">${b}</div></div>`;
const states = { id: 'states', name: 'States', sheet: 1, states: { Default: `<div><h1>Every state of the results panel</h1><p class="mid">The other panels use the same nine states. Their copy is in DESIGN.md.</p></div><div class="tiles">
  ${tile('First use', mid('Run a statement to see rows here', 'Put the cursor in a statement. The bracket beside the line numbers shows what will run.', btn('Run', { c: 'main', k: '⌘↩' })), 'EDIT-3')}
  ${tile('Empty', mid('No rows match', 'The statement ran in 31 ms and returned 0 rows.'), 'GRID-1')}
  ${tile('Loading', `<div class="prog"><i></i></div>${mid('Running for 4.2 s', 'Waiting for the first row from prod-replica.', btn('Cancel', { k: '⌘.' }))}`, 'RUN-1')}
  ${tile('Streaming', `<div class="prog"><i></i></div>${mini}<div class="bar"><span class="grow">3,500 rows so far</span>${btn('Cancel', { k: '⌘.' })}</div>`, 'RUN-1')}
  ${tile('Partial', `${mini}<div class="bar"><span class="grow">10,000 rows, more available</span>${btn('Load more')}</div>`, 'RUN-2')}
  ${tile('Error', `<div style="padding:12px;display:grid;gap:10px;font-size:12px"><div class="note e"><b>42703</b><span>column o.total does not exist</span></div><pre>${sql('SELECT o.id, ⟪o.total⟫ FROM orders o').replace('⟪', '')}</pre><p>Hint from PostgreSQL: perhaps you meant <span class="mono">o.total_vnd</span>.</p><div class="r">${btn('Go to the error', { c: 'main' })}${btn('Send to agent', { k: '⌘⇧A' })}</div></div>`, 'EDIT-5')}
  ${tile('Disconnected', `${mini}<div class="bar"><span class="grow"><b>Connection lost.</b> Rows are from 10:31. Run connects again.</span>${btn('Connect again')}</div>`, 'RUN-1')}
  ${tile('Waiting for approval', mid('Claude Code is waiting for you', 'It wants to update about 37 rows on staging-primary. Nothing has run.', btn('Review the statement', { c: 'main' })), 'APR-1')}
  ${tile('Agents paused', mid('This run was cancelled when you paused agents', 'It had run for 1.9 s and loaded no rows. Your own runs are not affected.', btn('Resume agents', { c: 'main', k: '⌘⇧.' }) + btn('Run it yourself')), 'AGT-5')}</div>
  <div><h2>Agent panel and sources</h2><div class="tiles">
  ${tile('Agent panel, no client yet', mid('No agent connected', 'Connect Claude Code and everything it does is listed here.', btn('Connect an agent', { c: 'main' })), 'AGT-13')}
  ${tile('Agent panel, client went quiet', mid('Claude Code last called at 10:34', 'Agents call in when they need something. This app cannot wake them. Send something, then paste the prompt in your terminal.', btn('Copy prompt')), 'AGT-13')}
  ${tile('Logs, login expired', mid('Google Cloud login has expired', 'Run this in your terminal, then try again.<br><br><code>gcloud auth login linh@example.com</code>', btn('Copy command', { c: 'main' }) + btn('Try again')), 'LOG-10')}</div></div>` } };

/* ---- foundations ---- */
export const foundations = (T, ratio) => {
  const swatch = (k) => { const c = T.color[k]; const bg = k.startsWith('on-') ? k.slice(3) : /^series|-mark$/.test(k) ? 'canvas' : 'chrome'; const r = m => ratio(c[m], T.color[bg][m]).toFixed(1);
    return `<div><i style="background:var(--${k})"></i><span><b>${k}</b> <span class="dim mono sm">${c.light} ${c.dark}</span><br><span class="mid">${c.use}</span>${/tint|canvas|chrome|raised|hover|^line$/.test(k) ? '' : ` <span class="dim sm nowrap">${r('light')} light, ${r('dark')} dark</span>`}</span></div>`; };
  const K = Object.keys(T.color), g = (t, ks) => `<div><h2>${t}</h2><div class="sw">${ks.map(swatch).join('')}</div></div>`;
  return { id: 'foundations', name: 'Foundations', sheet: 1, states: { Default: `<div><h1>Foundations</h1><p class="mid">Saturated colour means one of three things: who did it, production, or severity. Everything else is neutral. Numbers are contrast ratios: text on chrome, bars on canvas.</p></div>
  ${g('Neutral', K.slice(0, 9))}${g('People and production', K.slice(9, 17))}${g('Severity', K.slice(17, 24))}${g('Chart', K.slice(24, 28))}${g('Syntax', K.slice(28))}
  <div class="two"><div><h2>Who did it</h2><div class="demo"><div class="line">${H}<b>You</b><span class="mid">Round, human accent, always named</span></div><div class="line">${A}<b>Claude Code</b><span class="mid">Square, agent accent, always named</span></div>
    <div class="line mono">WHERE id = 8841<span class="caret a"><span class="flag">Claude Code</span></span><span style="width:96px"></span>AND status<span class="caret h"></span></div><div class="line"><i style="width:5px;height:5px;border-radius:50%;background:var(--human)"></i>Line you changed last<i style="width:5px;height:5px;background:var(--agent);margin-left:12px"></i>Line the agent changed last</div><div class="line">${env('production')}${env('staging')}${env('development')}</div></div></div>
  <div><h2>Values that look alike</h2><div class="demo">${[['NULL', null], ['Empty string', ''], ['Three spaces', '   '], ['The word NULL', 'NULL'], ['Long text', 'capture failed: lock timeout on payments while waiting for …']].map(([l, v]) => `<div class="line"><span class="mid" style="width:110px;flex:none">${l}</span><span class="mono cut">${val(v)}</span></div>`).join('')}</div></div>
  <div><h2>Vietnamese at every size</h2><div class="demo">${[['20 title', 'font-size:20px'], ['15 heading', 'font-size:15px;font-weight:600'], ['13 interface', ''], ['12 grid', 'font:12px/1.5 var(--mono)'], ['12.5 editor', 'font:12.5px/1.65 var(--mono)']].map(([l, s]) => `<div class="line"><span class="mid" style="width:90px;flex:none">${l}</span><span class="cut" style="${s}">NGUYỄN ẤT DẬU, Ễ Ặ Ộ Ữ</span></div>`).join('')}</div></div>
  <div><h2>Row density</h2><div class="demo">${Object.entries(T.row).map(([n, h]) => `<div style="height:${h}px;display:flex;align-items:center;gap:12px;padding:0 12px;box-shadow:0 1px var(--line)" class="mono"><span class="mid" style="width:90px">${n}, ${h}</span>8841 capturing Đỗ Quốc Bảo</div>`).join('')}</div></div></div>` } };
};

// Building blocks reused by data.mjs, agents.mjs and logs.mjs.
export { orders, orderCols, ordersSql, feed, activity, attempts, attemptCols, apPane, apPanel, apStatus, facts, reject, upd, logs as logRows, hist, lql, sevName, f as field, modes, palette, startBody, mini, mid, tile, pad, vnd };
export const screens = [workspace, agentEdit, approval, logView, first, states];
