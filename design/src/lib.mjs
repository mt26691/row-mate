// Shared pieces of the mockups: escaping, SQL colouring, the window shell.
export const esc = s => String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));

const P = {
  down: 'M3.5 5.5 7 9l3.5-3.5', right: 'M5.5 3.5 9 7l-3.5 3.5', search: 'M6 10a4 4 0 1 0 0-8 4 4 0 0 0 0 8ZM9 9l3.2 3.2',
  table: 'M2 3h10v8H2zM2 6h10M5.5 6v5', view: 'M2 3h10v8H2zM2 6h10', db: 'M2.5 3.5c0-2 9-2 9 0v7c0 2-9 2-9 0zM2.5 3.5c0 2 9 2 9 0',
  logs: 'M2 3.5h10M2 7h7M2 10.5h9', schema: 'M2 4h4l1 1.5h5V11H2z', run: 'M4 2.5v9L11 7z', stop: 'M3.5 3.5h7v7h-7z',
  pause: 'M4.5 3v8M9.5 3v8', close: 'M4 4l6 6M10 4l-6 6', plus: 'M7 3v8M3 7h8', clock: 'M7 12A5 5 0 1 0 7 2a5 5 0 0 0 0 10ZM7 4.5V7l2 1.5',
  up: 'M3.5 8.5 7 5l3.5 3.5', asc: 'M7 11.5v-9M3.5 6 7 2.5 10.5 6', pin: 'M5 2h4l-.6 4L11 8.5H3L5.6 6zM7 8.5V12', fn: 'M10 2.5c-2-.3-2.5.8-2.8 2.5L6.3 10c-.3 1.4-.9 2-2.3 1.7M4.8 5.8h4.6',
  hash: 'M5.3 2 4.2 12M9.8 2 8.7 12M2.5 5h9.5M2 9h9.5', type: 'M5.2 2.2C3.6 2.2 3.6 3.2 3.6 4.5S3.2 7 2 7c1.2 0 1.6 1.2 1.6 2.5s0 2.3 1.6 2.3M8.8 2.2c1.6 0 1.6 1 1.6 2.3S10.8 7 12 7c-1.2 0-1.6 1.2-1.6 2.5s0 2.3-1.6 2.3',
  box: 'M7 1.7 11.8 4.3v5.4L7 12.3 2.2 9.7V4.3zM2.2 4.3 7 7l4.8-2.7M7 7v5.3M4.6 3l4.8 2.7', file: 'M3.5 2h5L11 4.5V12H3.5z', key: 'M5 11a2.3 2.3 0 1 0 0-4.6A2.3 2.3 0 0 0 5 11ZM6.7 7 11.5 2.5M9.5 4.4l1.6 1.6',
  ok: 'M3 7.5 6 10l5-6', warn: 'M7 2.5 12.5 12h-11zM7 6v3M7 10.6v.1', bad: 'M7 12.5a5.5 5.5 0 1 0 0-11 5.5 5.5 0 0 0 0 11ZM7 4.2v3.3M7 9.8v.1', x: 'M4 4l6 6M10 4l-6 6', save: 'M4 2h6v10L7 9.5 4 12z',
};
export const ic = n => `<svg class="ic" viewBox="0 0 14 14" aria-hidden="true"><path d="${P[n]}"/></svg>`;
// Who did it. Two agents with the same initial both get their second letter: who('a', 'Cl', 'Claude Code'), who('a', 'Co', 'Code review').
export const who = (k, letters, name) => `<span class="who ${k}${letters.length > 1 ? ' duo' : ''}" title="${name}">${letters}</span>`;
export const H = who('h', 'L', 'You'), A = who('a', 'C', 'Claude Code');
export const env = (e, label = e) => `<span class="env ${e}">${label.toUpperCase()}</span>`;
export const btn = (t, { k = '', c = '', i = '' } = {}) => `<button class="btn ${c}">${i ? ic(i) : ''}${t}${k ? ` <kbd>${k}</kbd>` : ''}</button>`;

export const off = b => b.replace('<button', '<button disabled');
export const sep = '<span class="sep"></span>';
export const close = (label = 'Close') => `<button class="btn bare icon" title="${label}" aria-label="${label}">${ic('close')}</button>`;
export const tick = on => `<span class="tick ${on ? 'on' : ''}">${on ? ic('ok') : ''}</span>`;
// "Load more" with the numbers behind its arrow.
export const moreBtn = (label, open) => `<span class="t-split">${btn(label)}<button class="btn icon" aria-label="Rows at a time, for this tab" aria-expanded="${!!open}">${ic('down')}</button></span>`;
// A line of text with actions, across a tab or the window. c: '', 'w' for a warning, 'e' for an error.
export const bar = (text, acts = '', c = '') => `<div class="strip ${c}" role="status"><span class="grow">${text}</span>${acts}</div>`;
// One parameter under the editor. Its name, field and type, and the button that is not empty text.
export const paramRow = (id, name, v, type, more = btn('Use NULL', { c: 'bare' })) => `<div class="params"><label class="mono" for="${id}">:${name}</label><input id="${id}" class="field mono" value="${v}"><span class="dim">${type}</span>${more}</div>`;
// Right end of the results bar when every row is loaded.
export const rowTools = `<span class="dim">Filter and sort apply to loaded rows</span>${btn('Filter', { c: 'bare' })}${btn('Columns', { c: 'bare' })}${btn('Export', { c: 'bare' })}`;
// A question over the tab, or over the window when the window is what closes. Focus starts on the safe answer and Enter presses nothing.
export const safe = (t, key = 'Esc') => btn(t, { c: 'big focus', k: key });
export const veil = (card, c = '') => `<div class="veil ${c}">${card}</div>`;

const KW = new Set(`select from join left right full inner outer cross on where and or order by desc asc limit offset fetch union all distinct update set delete insert into values returning create table temp index concurrently
  interval is not null in as with group having count between like ilike exists if filter over partition timestamptz grant revoke usage schema to role login password case when then else end alter drop truncate add column
  default_transaction_read_only primary key foreign references constraint unique check default using generated always identity trigger before after for each row execute function comment call begin commit rollback explain analyze buffers`.split(/\s+/));
// ‸ marks the human caret, ⁁ the agent caret, ⟦ ⟧ fresh agent text, ⟪ ⟫ an error underline.
export function sql(src) {
  const out = src.replace(/(--.*$)|('(?:[^']|'')*'?)|(:[a-z_]+|\b\d+(?:\.\d+)?\b)|([A-Za-z_]+)|([&<>])/gm, (m, c, s, n, w, e) =>
    c ? `<span class="c">${esc(c)}</span>` : s ? `<span class="s">${esc(s)}</span>` : n ? `<span class="n">${n}</span>`
      : w ? (KW.has(w.toLowerCase()) ? `<span class="k">${w}</span>` : w) : esc(e));
  return marks(out);
}
export const marks = s => s.replace('‸', '<span class="caret h"></span>')
  .replace('⁁', '<span class="caret a"><span class="flag">Claude Code</span></span>')
  .replaceAll('⟦', '<span class="fresh">').replaceAll('⟧', '</span>').replaceAll('⟪', '<span class="err">').replaceAll('⟫', '</span>');

// lines: [text, {by:'h'|'a', in, cur, after}]
export function editor(lines, { start = 1, hl = sql, extra = '' } = {}) {
  let prev = false;
  return `<div class="ed">${lines.map(([t, o = {}], i) => {
    const next = lines[i + 1]?.[1]?.in, c = ['ln', o.in ? 'in' : 'out', o.in && !prev ? 'first' : '', o.in && !next ? 'last' : '', o.cur ? 'cur' : ''].join(' ');
    prev = o.in;
    return `<div class="${c}"><span class="by">${o.by ? `<i class="${o.by}"></i>` : ''}</span><span class="no">${start + i}</span><span class="run"></span><span class="tx">${hl(t) || ' '}</span></div>${o.after || ''}`;
  }).join('')}${extra}</div>`;
}

export const val = v => v === null ? '<span class="null">NULL</span>' : v === '' ? '<span class="empty">empty</span>'
  : /^\s+$/.test(v) ? `<span class="ws" title="${v.length} spaces">${'·'.repeat(v.length)}</span>` : esc(v);

// cols: [name, type, {num, fk, masked}]; cell(r,c) may return a class
export function grid(cols, rows, { cell = () => '', first = 1 } = {}) {
  return `<table class="grid"><thead><tr><th class="i">#</th>${cols.map(([n, t, o = {}]) =>
    `<th${o.num ? ' class="num"' : ''}>${n}<small${o.num ? ' style="justify-content:flex-end"' : ''}>${t}${o.masked ? '<span class="agent" title="Claude Code receives [masked:email]">masked for agents</span>' : ''}</small></th>`).join('')}</tr></thead>
  <tbody>${rows.map((r, y) => `<tr><td class="i">${y + first}</td>${r.map((v, x) => {
    const o = cols[x][2] || {};
    return `<td class="${o.num ? 'num ' : ''}${o.fk ? 'fk ' : ''}${cell(y, x)}">${v && v.html ? v.html : val(v)}</td>`;
  }).join('')}</tr>`).join('')}</tbody></table>`;
}

export const tab = (who, name, { on, badge = '', icon = 'table' } = {}) =>
  `<div class="tab ${on ? 'on' : ''}">${who === 'a' ? A : H}${icon ? ic(icon) : ''}${name}${badge ? `<span class="badge">${badge}</span>` : ''}</div>`;
export const tabs = (...t) => `<div class="tabs">${t.join('')}<div class="tab" title="New tab ⌘T">${ic('plus')}</div></div>`;
export const source = (name, e) => `<button class="btn">${ic('db')}${name} ${env(e)} ${ic('down')}</button>`;
// The same toolbar in every SQL tab. Cancel is off while nothing runs; Run stays on when the connection is gone and connects again.
export const commitMode = m => `<button class="btn bare" title="${m} commit, for this tab only"><span>${m}<span class="word"> commit</span></span>${ic('down')}</button>`;
// What somebody just did to this tab, at the right end of its toolbar, with the way back.
export const notice = (by, text) => `<span class="r notice">${by}<span>${text}</span></span>${btn('Undo', { k: '⌘Z' })}`;
export const tools = ({ name = 'prod-replica', e = 'production', busy, stuck, commit = 'Manual', right = '' } = {}) => {
  const idle = busy || stuck ? off : String;
  return `<div class="tools">${source(name, e)}${sep}${idle(btn('Run', { c: 'main', k: '⌘↩' }))}${idle(btn('Run all', { c: 'bare wide', k: '⌘⇧↩' }))}${(busy ? String : off)(btn('Cancel', { c: 'bare', k: '⌘.' }))}${idle(btn('Explain', { c: 'bare explain', k: '⌘⇧E' }))}<span class="grow"></span>${commitMode(commit)}${right}</div>`;
};
export const send = btn('Send to agent', { k: '⌘⇧A' });
// Chart joins in Phase 4, after Results.
export const rtabs = (on, right = '', names = ['Results', 'Plan', 'Raw']) =>
  `<div class="rtabs">${names.map(n => `<span class="t ${n === on ? 'on' : ''}">${n}</span>`).join('')}<span class="grow"></span>${right}</div>`;

// Right of "Sources": the field that filters the tree, and the form for a new source.
export const sideTools = `<span class="r" style="gap:0"><button class="btn bare icon" title="Filter the tree. Typing in it does the same">${ic('search')}</button><button class="btn bare icon" title="Add source">${ic('plus')}</button></span>`;
const tree = [
  ['', 'down', 'db', 'prod-replica', 'production', 'Read'], ['d1', 'down', 'schema', 'public', '', '41'],
  ['d2', 'right', 'table', 'customers', '', '1.2M'], ['d2', 'right', 'table', 'orders', '', '8.4M'],
  ['d2', 'down', 'table', 'payments', '', '8.6M'], ['d3', '', '', 'id', '', 'int8'], ['d3', '', '', 'order_id', '', 'int8 → orders'],
  ['d3', '', '', 'status', '', 'payment_status'], ['d3', '', '', 'provider_ref', '', 'text'],
  ['d2', 'right', 'table', 'payment_attempts', '', '11.3M'], ['d2', 'right', 'table', 'refunds', '', '212k'], ['d1', 'right', 'schema', 'billing', '', '12'],
  ['', 'right', 'db', 'staging-primary', 'staging', 'Write, ask'], ['', 'right', 'logs', 'checkout-logs', 'production', 'Read'],
];
export const sidebar = (on = 'orders', fresh = 0) => `<aside class="side"><div class="sec">Sources ${sideTools}</div>
  <ul class="tree">${(fresh ? tree.slice(0, 12) : tree).map(([d, ch, i, n, e, end]) => `<li class="${d} ${n === on ? 'on' : ''}">${ch ? ic(ch) : ''}${i ? ic(i) : ''}<span class="cut ${d === 'd3' ? 'mono sm' : ''}">${n}</span>${e === 'production' ? `<span class="env production" title="Production">PROD</span>` : ''}${d === '' ? `<span class="can" title="What the agent can do here">${end}</span>` : `<span class="end">${end}</span>`}</li>`).join('')}</ul>
  ${fresh ? '' : `<div class="sec" style="margin-top:8px">History</div><ul class="tree">
  ${[[A, 'attempts for 8841', '10:32'], [H, 'orders by status', '10:31'], [H, 'refunds today', '09:58'], [A, 'failed captures', '09:41']].map(([w, n, t]) => `<li>${w}<span class="cut">${n}</span><span class="end">${t}</span></li>`).join('')}</ul>
  <div class="sec" style="margin-top:8px">Saved</div><ul class="tree">
  ${['Stuck captures', 'Đối soát hoàn tiền', 'Slow statements'].map(n => `<li>${ic('save')}<span class="cut">${n}</span></li>`).join('')}</ul>`}</aside>`;

export const feedItem = (who, text, time, more = '', cls = '') => `<li class="${cls}">${who}<span>${text}</span><time>${time}</time>${more}</li>`;
export const panel = (on, body, n = 0) => `<aside class="panel"><div class="ptabs">${['Activity', 'Approvals', 'Notes'].map(t =>
  `<span class="${t === on ? 'on' : ''}">${t}${t === 'Approvals' && n ? ` (${n})` : ''}</span>`).join('')}</div>${body}</aside>`;

// solo: Phase 1, with nothing about agents or workspaces in the title bar. agent: the same window with the first agent, its state stands at the right. top: a strip below the title bar. cover: a question over the whole window.
export function shell({ solo, agent, doing = 'idle', paused, follow = true, side = sidebar(), main, right = '', status, top = '', cover = '', over = '' }) {
  return `<header class="title"><span class="lights"><i></i><i></i><i></i></span>${solo ? '<b>Tandem</b>' : `<button class="btn bare"><b>Checkout incident</b>${ic('down')}</button>`}
  <span class="field find"><span class="r">${ic('search')}Search tables, tabs and commands</span><kbd>⌘K</kbd></span>
  ${agent ? `<span class="presence">${agent}</span></header>` : solo ? '<span style="width:114px"></span></header>' : `<span class="presence">${paused ? `<b>Agents paused</b>` : doing ? `${A}<span><b>Claude Code</b> <span class="mid">${doing}</span></span>` : '<span class="dim">No agent connected</span>'}</span>
  ${doing || paused ? `<span class="toggle ${follow && !paused ? 'on' : ''}" title="Move to the tab the agent is using"><i></i>Follow</span>${paused ? btn('Resume agents', { c: 'main', k: '⌘⇧.' }) : btn('Pause agents', { i: 'pause', k: '⌘⇧.' })}` : ''}</header>`}${top}
  <div class="body">${side}<div class="centre">${main}</div>${right}${cover}</div><footer class="status">${status}</footer>${over}`;
}
// Status bar: what this tab is doing on the left, what holds for the whole app on the right.
export const stat = (...a) => a.map(x => `<span>${x}</span>`).join('');
// The words are a menu, and look like words until the mouse or the focus is on them.
export const zoneMenu = (z = 'UTC+7', open) => `<button class="s-btn" aria-haspopup="menu" aria-expanded="${!!open}" title="Choose the zone of all times in Tandem">Times in ${z}</button>`;
export const zone = `<span class="grow"></span>${zoneMenu()}`;
// agents: how many of them agents may still use. Left out while agents know nothing of logs.
export const requests = (left, agents, more = zoneMenu()) => `<span class="grow"></span><span title="Requests left this minute for project checkout-prod, counted by Tandem over all its tabs">Log requests left: ${left} of 40${agents === undefined ? '' : `, agents ${agents} of 20`}</span>${more}`;
export const budget = requests(31, 14);
