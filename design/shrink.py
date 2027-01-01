# python3 design/shrink.py — reduces design/shots to 256 colours, in place. Needs Pillow and numpy.
# Token colours always stay exact: an ordinary reduction turns a rare red into the magenta of production.
import glob, json, os
import numpy as np
from PIL import Image
here = os.path.dirname(os.path.abspath(__file__))
tokens = json.load(open(f'{here}/tokens.json'))['color'].values()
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
