// Shared pieces of the mockups: escaping, SQL colouring, the window shell.
export const esc = s => String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));

const P = {
  down: 'M3.5 5.5 7 9l3.5-3.5', right: 'M5.5 3.5 9 7l-3.5 3.5', search: 'M6 10a4 4 0 1 0 0-8 4 4 0 0 0 0 8ZM9 9l3.2 3.2',
  table: 'M2 3h10v8H2zM2 6h10M5.5 6v5', view: 'M2 3h10v8H2zM2 6h10', db: 'M2.5 3.5c0-2 9-2 9 0v7c0 2-9 2-9 0zM2.5 3.5c0 2 9 2 9 0',
  logs: 'M2 3.5h10M2 7h7M2 10.5h9', schema: 'M2 4h4l1 1.5h5V11H2z', run: 'M4 2.5v9L11 7z', stop: 'M3.5 3.5h7v7h-7z',
  pause: 'M4.5 3v8M9.5 3v8', close: 'M4 4l6 6M10 4l-6 6', plus: 'M7 3v8M3 7h8', clock: 'M7 12A5 5 0 1 0 7 2a5 5 0 0 0 0 10ZM7 4.5V7l2 1.5',
  ok: 'M3 7.5 6 10l5-6', warn: 'M7 2.5 12.5 12h-11zM7 6v3M7 10.6v.1', x: 'M4 4l6 6M10 4l-6 6', save: 'M4 2h6v10L7 9.5 4 12z',
};
export const ic = n => `<svg class="ic" viewBox="0 0 14 14" aria-hidden="true"><path d="${P[n]}"/></svg>`;
export const H = '<span class="who h" title="You">L</span>';
export const A = '<span class="who a" title="Claude Code">C</span>';
export const env = (e, label = e) => `<span class="env ${e}">${label.toUpperCase()}</span>`;
export const btn = (t, { k = '', c = '', i = '' } = {}) => `<button class="btn ${c}">${i ? ic(i) : ''}${t}${k ? ` <kbd>${k}</kbd>` : ''}</button>`;

const KW = new Set('select from join left on where and or order by desc asc limit update set delete insert into values create index concurrently interval is not null in as with group having count timestamptz grant usage schema to role login password case when then else end alter default_transaction_read_only'.split(' '));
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
    `<th${o.num ? ' class="num"' : ''}>${n}<small${o.num ? ' style="justify-content:flex-end"' : ''}>${t}${o.masked ? '<span class="agent" title="Claude Code receives [masked:email]">masked for agent</span>' : ''}</small></th>`).join('')}</tr></thead>
  <tbody>${rows.map((r, y) => `<tr><td class="i">${y + first}</td>${r.map((v, x) => {
    const o = cols[x][2] || {};
    return `<td class="${o.num ? 'num ' : ''}${o.fk ? 'fk ' : ''}${cell(y, x)}">${v && v.html ? v.html : val(v)}</td>`;
  }).join('')}</tr>`).join('')}</tbody></table>`;
}

export const tab = (who, name, { on, badge = '', icon = 'table' } = {}) =>
  `<div class="tab ${on ? 'on' : ''}">${who === 'a' ? A : H}${icon ? ic(icon) : ''}${name}${badge ? `<span class="badge">${badge}</span>` : ''}</div>`;
export const tabs = (...t) => `<div class="tabs">${t.join('')}<div class="tab" title="New tab ⌘T">${ic('plus')}</div></div>`;
export const source = (name, e) => `<button class="btn">${ic('db')}${name} ${env(e)} ${ic('down')}</button>`;
export const rtabs = (on, right = '', names = ['Results', 'Chart', 'Plan', 'Raw']) =>
  `<div class="rtabs">${names.map(n => `<span class="t ${n === on ? 'on' : ''}">${n}</span>`).join('')}<span class="grow"></span>${right}</div>`;

const tree = [
  ['', 'down', 'db', 'prod-replica', 'production', 'Read'], ['d1', 'down', 'schema', 'public', '', '41'],
  ['d2', 'right', 'table', 'customers', '', '1.2M'], ['d2', 'right', 'table', 'orders', '', '8.4M'],
  ['d2', 'down', 'table', 'payments', '', '8.6M'], ['d3', '', '', 'id', '', 'int8'], ['d3', '', '', 'order_id', '', 'int8 → orders'],
  ['d3', '', '', 'status', '', 'payment_status'], ['d3', '', '', 'provider_ref', '', 'text'],
  ['d2', 'right', 'table', 'payment_attempts', '', '11.3M'], ['d2', 'right', 'table', 'refunds', '', '212k'], ['d1', 'right', 'schema', 'billing', '', '12'],
  ['', 'right', 'db', 'staging-primary', 'staging', 'Write, ask'], ['', 'right', 'logs', 'checkout-logs', 'production', 'Read'],
];
export const sidebar = (on = 'orders', fresh = 0) => `<aside class="side"><div class="sec">Sources <button class="btn bare" title="Add source">${ic('plus')}</button></div>
  <ul class="tree">${(fresh ? tree.slice(0, 12) : tree).map(([d, ch, i, n, e, end]) => `<li class="${d} ${n === on ? 'on' : ''}">${ch ? ic(ch) : ''}${i ? ic(i) : ''}<span class="cut ${d === 'd3' ? 'mono sm' : ''}">${n}</span>${e === 'production' ? `<span class="env production" title="Production">PROD</span>` : ''}${d === '' ? `<span class="can" title="What the agent can do here">${end}</span>` : `<span class="end">${end}</span>`}</li>`).join('')}</ul>
  ${fresh ? '' : `<div class="sec" style="margin-top:8px">History</div><ul class="tree">
  ${[[A, 'attempts for 8841', '10:32'], [H, 'orders by status', '10:31'], [H, 'refunds today', '09:58'], [A, 'failed captures', '09:41']].map(([w, n, t]) => `<li>${w}<span class="cut">${n}</span><span class="end">${t}</span></li>`).join('')}</ul>
  <div class="sec" style="margin-top:8px">Saved</div><ul class="tree">
  ${['Stuck captures', 'Đối soát hoàn tiền', 'Slow statements'].map(n => `<li>${ic('save')}<span class="cut">${n}</span></li>`).join('')}</ul>`}</aside>`;

export const feedItem = (who, text, time, more = '', cls = '') => `<li class="${cls}">${who}<span>${text}</span><time>${time}</time>${more}</li>`;
export const panel = (on, body, n = 0) => `<aside class="panel"><div class="ptabs">${['Activity', 'Approvals', 'Notes'].map(t =>
  `<span class="${t === on ? 'on' : ''}">${t}${t === 'Approvals' && n ? ` (${n})` : ''}</span>`).join('')}</div>${body}</aside>`;

export function shell({ doing = 'idle', paused, follow = true, side = sidebar(), main, right = '', status, over = '' }) {
  return `<header class="title"><span class="lights"><i></i><i></i><i></i></span><button class="btn bare"><b>Checkout incident</b>${ic('down')}</button>
  <span class="field find"><span class="r">${ic('search')}Search tables, tabs and commands</span><kbd>⌘K</kbd></span>
  <span class="presence">${paused ? `<b>Agents paused</b>` : doing ? `${A}<span><b>Claude Code</b> <span class="mid">${doing}</span></span>` : '<span class="dim">No agent connected</span>'}</span>
  ${doing || paused ? `<span class="toggle ${follow && !paused ? 'on' : ''}" title="Move to the tab the agent is using"><i></i>Follow</span>${paused ? btn('Resume agents', { c: 'main', k: '⌘⇧.' }) : btn('Pause agents', { i: 'pause', k: '⌘⇧.' })}` : ''}</header>
  <div class="body">${side}<div class="centre">${main}</div>${right}</div><footer class="status">${status}</footer>${over}`;
}
export const stat = (...a) => a.map(x => `<span>${x}</span>`).join('');
export const budget = '<span class="grow"></span><span title="Requests left this minute for project checkout-prod">Log requests left: 31 of 40, agents 14 of 20</span>';
