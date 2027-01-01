{
  // Viewer only: picks a screen from the hash (#screen/state-index), theme and density.
  const root = document.documentElement, $ = s => document.querySelector(s), $$ = s => [...document.querySelectorAll(s)];
  const press = (box, v) => $$(box + ' button').forEach(b => b.setAttribute('aria-pressed', b.dataset.v === v));
  const show = () => {
    const [id, n = 0] = (location.hash.slice(1) || 'workspace').split('/'), set = $$('.screen').filter(e => e.dataset.s === id);
    if (!set.length) return;
    $$('.screen').forEach(e => e.classList.remove('on', 'play'));
    const el = set[n] || set[0]; el.classList.add('on');
    $$('.viewer a').forEach(a => a.hash === '#' + id ? a.setAttribute('aria-current', 'page') : a.removeAttribute('aria-current'));
    const box = $('#states'); box.replaceChildren();
    if (set.length > 1) set.forEach((e, i) => { const b = document.createElement('button'); b.textContent = e.dataset.n; b.dataset.v = String(i); b.onclick = () => { location.hash = id + '/' + i; }; box.append(b); });
    press('#states', String(set.indexOf(el)));
    if (el.querySelector('.fresh')) { const b = document.createElement('button'); b.textContent = 'Replay the edit'; b.onclick = () => { el.classList.remove('play'); void el.offsetWidth; el.classList.add('play'); }; box.append(b); }
  };
  const pick = (key, box, start) => {
    const set = v => { root.dataset[key] = v; press(box, v); };
    set(new URLSearchParams(location.search).get(key) || start);
    $$(box + ' button').forEach(b => { b.onclick = () => set(b.dataset.v); });
  };
  pick('theme', '#theme', matchMedia('(prefers-color-scheme:dark)').matches ? 'dark' : 'light');
  pick('density', '#density', 'regular');
  addEventListener('hashchange', show); show();
  const tip = $('#tip');
  document.addEventListener('pointermove', e => {
    const t = e.target.closest?.('[data-tip]'); tip.style.display = t ? 'block' : 'none';
    if (t) { tip.textContent = t.dataset.tip; tip.style.left = Math.min(e.clientX + 12, innerWidth - tip.offsetWidth - 8) + 'px'; tip.style.top = e.clientY + 14 + 'px'; }
  });
}
