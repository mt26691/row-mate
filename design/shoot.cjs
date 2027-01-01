// node design/shoot.cjs [outDir] [scale] [ids] — screenshots of every screen and state in both themes, or only of the given screen ids (comma separated).
// MOCKUPS=/path/to/other.html shoots another build.
const { chromium } = require('playwright'), path = require('path'), fs = require('fs');
(async () => {
  const out = path.resolve(process.argv[2] || path.join(__dirname, 'shots')), scale = +(process.argv[3] || 2);
  fs.mkdirSync(out, { recursive: true });
  const b = await chromium.launch(), url = 'file://' + path.resolve(process.env.MOCKUPS || path.join(__dirname, 'mockups.html'));
  await Promise.all(['light', 'dark'].map(async theme => {
    const p = await b.newPage({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: scale });
    p.on('pageerror', e => { console.error('page error:', e.message); process.exitCode = 1; });
    await p.goto(`${url}?theme=${theme}`);
    await p.addStyleTag({ content: '.viewer{display:none!important}' });
    const only = process.argv[4]?.split(',');
    const list = (await p.$$eval('.screen', es => es.map(e => [e.dataset.s, e.dataset.n, e.classList.contains('sheet')]))).filter(([s]) => !only || only.includes(s));
    const n = {};
    for (const [s, name, sheet] of list) {
      const i = n[s] = (n[s] ?? -1) + 1;
      await p.evaluate(h => { location.hash = h; }, `${s}/${i}`);
      await p.waitForFunction(([s, i]) => document.querySelectorAll(`.screen[data-s="${s}"]`)[i].classList.contains('on'), [s, i]);
      const file = path.join(out, `${s}${name === 'Default' ? '' : '-' + name.toLowerCase().replace(/ /g, '-')}.${theme}.png`);
      if (sheet) { const h = await p.$eval('.screen.on', e => e.scrollHeight); await p.setViewportSize({ width: 1440, height: h }); await p.screenshot({ path: file }); await p.setViewportSize({ width: 1440, height: 900 }); }
      else await p.screenshot({ path: file });
    }
  }));
  await b.close();
})();
