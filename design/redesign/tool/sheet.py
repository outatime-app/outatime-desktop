# python sheet.py out.png cols pattern... : contact sheet of screens, to look at many boards at once.
import sys, glob, os
from PIL import Image
out, cols, pats = sys.argv[1], int(sys.argv[2]), sys.argv[3:]
fs = [f for p in pats for f in sorted(glob.glob(os.path.join(os.path.dirname(__file__), '..', 'screens', p)))]
ims = [Image.open(f).convert('RGBA') for f in fs]
w = max(i.width for i in ims) + 16; rows = [ims[i:i + cols] for i in range(0, len(ims), cols)]
H = [max(i.height for i in r) + 16 for r in rows]; S = Image.new('RGB', (w * cols, sum(H)), (128, 134, 148)); y = 0
for r, h in zip(rows, H):
    for x, i in enumerate(r): S.paste(i, (x * w + 8, y + 8), i)
    y += h
S.save(out); print(len(ims), S.size)
