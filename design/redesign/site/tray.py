# python tray.py <assets/tray> <out>: tray icons at 32 px with their numbers, as the app draws them.
import sys, os
from PIL import Image
src, out = sys.argv[1:3]
L = open(os.path.join(src, 'countdown.txt'), encoding='utf8').read().split('\n')
for state, text, col in [('base-normal', '2h', '#FBFAF7'), ('base-soon', '9m', '#0F1B2D'), ('base-urgent', '2m', '#FBFAF7'), ('joined', '', ''), ('quiet', '', '')]:
    im = Image.open(os.path.join(src, f'{state}_32.png')).convert('RGBA')
    if text:
        i = L.index(f'32 {text}') + 1; c = tuple(int(col[k:k + 2], 16) for k in (1, 3, 5)) + (255,)
        for y, row in enumerate(L[i:i + 32]):
            for x, ch in enumerate(row):
                if ch == '#': im.putpixel((x, y), c)
    im.save(os.path.join(out, f'tray-{state}.png'))
