// node design/shoot.cjs — retakes design/shots: the first state of every screen in light, those of MORE, the main screens in dark too. Then run shrink.py.
// node design/shoot.cjs outDir [scale] [ids] [themes] — other screens, every state. ids: comma separated, or "first". themes: light,dark.
// MOCKUPS=/path/to/other.html shoots another build.
const { chromium } = require('playwright'), path = require('path'), fs = require('fs');
const MAIN = ['solo', 'agent-edit', 'approval', 'logs', 'first-logs'], MORE = ['bigquery/1', 'bigquery/2', 'first-logs/1'], kept = !process.argv[2];
(async () => {
  const out = path.resolve(process.argv[2] || path.join(__dirname, 'shots')), scale = +(process.argv[3] || (kept ? 1.5 : 2));
  fs.mkdirSync(out, { recursive: true });
  const b = await chromium.launch(), url = 'file://' + path.resolve(process.env.MOCKUPS || path.join(__dirname, 'mockups.html'));
  await Promise.all((process.argv[5] || 'light,dark').split(',').map(async theme => {
    const p = await b.newPage({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: scale });
    p.on('pageerror', e => { console.error('page error:', e.message); process.exitCode = 1; });
    await p.goto(`${url}?theme=${theme}`);
    await p.addStyleTag({ content: '.viewer{display:none!important}' });
    const first = kept || process.argv[4] === 'first', only = kept && theme === 'dark' ? MAIN : first ? null : process.argv[4]?.split(',').filter(Boolean);
    const list = (await p.$$eval('.screen', es => es.map(e => [e.dataset.s, e.dataset.n, e.classList.contains('sheet')]))).filter(([s]) => !only || only.includes(s));
    const n = {};
    for (const [s, name, sheet] of list) {
      const i = n[s] = (n[s] ?? -1) + 1;
      if (first && i && !(kept && theme === 'light' && MORE.includes(`${s}/${i}`))) continue;
      await p.evaluate(h => { location.hash = h; }, `${s}/${i}`);
      await p.waitForFunction(([s, i]) => document.querySelectorAll(`.screen[data-s="${s}"]`)[i].classList.contains('on'), [s, i]);
      const file = path.join(out, `${s}${name === 'Default' ? '' : '-' + name.toLowerCase().replace(/[^a-z0-9]+/g, '-')}.${theme}.png`);
      if (sheet) { const h = await p.$eval('.screen.on', e => e.scrollHeight); await p.setViewportSize({ width: 1440, height: h }); await p.screenshot({ path: file }); await p.setViewportSize({ width: 1440, height: 900 }); }
      else await p.screenshot({ path: file });
    }
  }));
  await b.close();
})();
