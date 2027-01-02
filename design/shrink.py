# python3 design/shrink.py — reduces design/shots to 256 colours, in place. Needs Pillow, numpy and zopfli, all from PyPI.
# Token colours always stay exact: an ordinary reduction turns a rare red into the magenta of production.
# zopfli packs the bigger ones up to a tenth smaller and changes no pixel. Up to half a minute each, so not the small ones.
import glob, json, os
from concurrent.futures import ProcessPoolExecutor
import numpy as np
import zopfli.png
from PIL import Image
BIG, LIMIT = 170_000, 13_000_000

def pack(f):
    with open(f, 'rb') as file: old = file.read()
    new = zopfli.png.optimize(old, num_iterations=1, num_iterations_large=1, filter_strategies='0')
    if len(new) < len(old):
        with open(f, 'wb') as file: file.write(new)

here = os.path.dirname(os.path.abspath(__file__))
tokens = json.load(open(f'{here}/tokens.json'))['color'].values()
new = []
for f in sorted(glob.glob(f'{here}/shots/*.png')):
    im = Image.open(f)
    if im.mode == 'P': continue
    im, theme = im.convert('RGB'), 'dark' if '.dark.' in f else 'light'
    top = [tuple(bytes.fromhex(t[theme][1:])) for t in tokens] + [c for _, c in sorted(im.getcolors(1 << 24), reverse=True)[:120]]
    top = list(dict.fromkeys(top))[:170]
    rest = im.quantize(256 - len(top), method=Image.Quantize.MEDIANCUT, dither=0).getpalette()
    pal = np.array(sum(map(list, top), []) + rest)[:768].reshape(-1, 3).astype(int)
    a = np.asarray(im).astype(int)
    key = (a[..., 0] << 16) | (a[..., 1] << 8) | a[..., 2]
    u, inv = np.unique(key, return_inverse=True)
    near = ((np.stack([u >> 16, (u >> 8) & 255, u & 255], 1)[:, None] - pal[None]) ** 2).sum(2).argmin(1).astype(np.uint8)
    out = Image.fromarray(near[inv].reshape(key.shape))
    out.putpalette(pal.astype(np.uint8).tobytes())
    out.save(f, optimize=True)
    new.append(f)
if __name__ == '__main__':
    with ProcessPoolExecutor() as pool: list(pool.map(pack, [f for f in new if os.path.getsize(f) > BIG]))
    size = sum(map(os.path.getsize, glob.glob(f'{here}/shots/*')))
    print(f'design/shots has {size:,} bytes')
    if size >= LIMIT: raise SystemExit(f'That is over the limit of {LIMIT:,}.')
