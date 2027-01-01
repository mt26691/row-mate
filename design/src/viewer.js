{
  // Viewer only: picks a screen from the hash (#screen/state-index), theme and density.
  const root = document.documentElement, $ = s => document.querySelector(s), $$ = s => [...document.querySelectorAll(s)];
  const press = (box, v) => $$(box + ' button').forEach(b => b.setAttribute('aria-pressed', b.dataset.v === v));
  // Names in the sidebar lose their middle, as with text_ellipsis_middle in the app, so that payment_audit_2019 and payment_audit_2020 stay apart.
  // Partitions (d4) lose their front, because the name of their table stands above them. Our own words lose their end.
  const fit = () => $$('.screen.on .tree .cut').forEach(e => {
    e.innerHTML = e.dataset.full ??= e.innerHTML;
    const room = e.getBoundingClientRect().width + .5, all = document.createRange(), wide = () => { all.selectNodeContents(e); return all.getBoundingClientRect().width; };
    if (e.querySelector('.field') || wide() <= room) return;
    const chars = [...e.childNodes].flatMap(n => [...n.textContent].map(c => [c, n.nodeName === 'B']));
    for (let k = chars.length - 1; k > 1; k--) {
      const a = e.closest('.d4') ? 0 : /^(Partitions|Keys and indexes|Functions)$/.test(e.dataset.full) ? k : Math.ceil(k / 2);
      e.replaceChildren(...[...chars.slice(0, a), ['…'], ...chars.slice(chars.length - k + a)].map(([c, hit]) => { if (!hit) return c; const b = document.createElement('b'); b.textContent = c; return b; }));
      e.normalize();
      if (wide() <= room) return;
    }
  });
  addEventListener('resize', fit);
  const show = () => {
    const [id, n = 0] = (location.hash.slice(1) || 'workspace').split('/'), set = $$('.screen').filter(e => e.dataset.s === id);
    if (!set.length) return;
    $$('.screen').forEach(e => e.classList.remove('on', 'play'));
    const el = set[n] || set[0]; el.classList.add('on');
    $('#screen').value = id; fit();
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
  $('#screen').onchange = e => { location.hash = e.target.value; };
  addEventListener('hashchange', show); show();
  const tip = $('#tip');
  document.addEventListener('pointermove', e => {
    const t = e.target.closest?.('[data-tip]'); tip.style.display = t ? 'block' : 'none';
    if (t) { tip.textContent = t.dataset.tip; tip.style.left = Math.min(e.clientX + 12, innerWidth - tip.offsetWidth - 8) + 'px'; tip.style.top = e.clientY + 14 + 'px'; }
  });
}
