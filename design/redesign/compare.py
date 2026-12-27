"""Usage: python design/redesign/compare.py [filter] [--theme light|dark|both] [--software] [--zoom large|huge] [--out folder]
Runs the preview for every row of states.tsv whose board name contains `filter`, four at a time, and writes
<out, shots/compare by default>/<board>-<theme>.png: the board on the left, the app on the right. Needs `cargo build` and Pillow.
Dates and names differ from the boards (demo data): compare layout, size, colour, type and states."""
import argparse, os, shlex, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from PIL import Image
here = Path(__file__).resolve().parent; root = here.parents[1]
exe = root / 'target/debug/outatime-desktop.exe'
ap = argparse.ArgumentParser(); ap.add_argument('filter', nargs='?', default=''); ap.add_argument('--theme', default='both'); ap.add_argument('--software', action='store_true'); ap.add_argument('--zoom'); ap.add_argument('--out', default='shots/compare'); a = ap.parse_args()
rows = [l.split('\t') for l in (here / 'states.tsv').read_text(encoding='utf8').splitlines() if l and l[0] != '#']
themes = ['light', 'dark'] if a.theme == 'both' else [a.theme]
out = root / a.out; out.mkdir(parents=True, exist_ok=True)
def run(job):
    board, args, theme = job; words = shlex.split(args); i = words.index('--tag') + 1
    if a.zoom and 'popup' in words: words[i] += '-' + a.zoom
    if '--lang' not in words: words += ['--lang', 'en']
    d = out / 'raw' / f'{board.replace("/", "_")}-{theme}'; d.mkdir(parents=True, exist_ok=True)
    for f in d.glob('*.png'): f.unlink()
    env = dict(os.environ, SLINT_SCALE_FACTOR='1', **({'SLINT_BACKEND': 'winit-software'} if a.software else {}))
    r = subprocess.run([str(exe), *words, '--theme', theme, '--freeze', '--shot', str(d)], env=env, capture_output=True, text=True, timeout=40)
    shot = next(iter(d.glob('*.png')), None)
    if not shot: return f'FAILED {board} {theme}: {r.stderr[-300:]}'
    x, y = Image.open(here / 'screens' / f'{board}-{theme}.png').convert('RGB'), Image.open(shot).convert('RGBA')
    if a.zoom and '--view popup' in args: y = y.resize((x.width, round(y.height * x.width / y.width)))
    s = Image.new('RGB', (x.width + y.width + 24, max(x.height, y.height)), '#808692'); s.paste(x, (0, 0)); s.paste(y, (x.width + 24, 0), y)
    p = out / f'{board.replace("/", "_")}-{theme}{"-soft" if a.software else ""}{"-" + a.zoom if a.zoom else ""}.png'; s.save(p); return f'ok {p.name}'
jobs = [(b, args, t) for b, args, *_ in rows if a.filter in b for t in themes]
with ThreadPoolExecutor(4) as ex: res = list(ex.map(run, jobs))
bad = [r for r in res if not r.startswith('ok')]; print(f'{len(res) - len(bad)} of {len(res)} drawn, in {out}'); print('\n'.join(bad)); sys.exit(bool(bad))
