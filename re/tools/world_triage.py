"""Sort the pictures `sl_world.py` wrote by the kind of difference.

    re/work/venv/bin/python3 -I re/tools/world_triage.py [SHEET.png...] [--over PERCENT]

Without SHEETs it takes every re/work/worldcmp/<world>/<level>.png. For
each sheet whose game areas differ in PERCENT or more (default 3) it
prints:

- the shift of the port's game area against the original's that matches
  best (normalised correlation of the brightness, up to 40 px): a view
  that was still moving when the picture was taken, or a start path that
  differs;
- the share of pixels that still differ after that shift: animated
  tiles, ditherCopy, background white (NOTES.md "Custom worlds against
  the original");
- the port's brightness against the original's: below about 0.75 the
  port shows the start balloon over the dimmed game area, which
  systemless does not draw.

Needs numpy (in re/work/venv).
"""
import pathlib
import sys

import numpy as np
from PIL import Image

ROOT = pathlib.Path(__file__).resolve().parents[2]
# the game area in each half of a sheet (original left, port in the middle)
AREA = 448
ORIGINAL_AT, PORT_AT = (16, 16), (656, 16)
# the largest shift searched; the margin left out of the comparison
SEARCH = 40


def game_area(sheet, at):
    x, y = at
    return sheet[y:y + AREA, x:x + AREA]


def best_shift(original, port):
    """(dx, dy, correlation) of the port's area against the original's."""
    def normalised(area):
        return (area - area.mean()) / (area.std() + 1e-9)
    core = normalised(original[SEARCH:-SEARCH, SEARCH:-SEARCH])
    best = None
    for dy in range(-SEARCH, SEARCH + 1):
        for dx in range(-SEARCH, SEARCH + 1):
            part = port[SEARCH + dy:AREA - SEARCH + dy, SEARCH + dx:AREA - SEARCH + dx]
            score = float((core * normalised(part)).mean())
            if best is None or score > best[2]:
                best = (dx, dy, score)
    return best


def main():
    args = sys.argv[1:]
    over = 3.0
    if '--over' in args:
        i = args.index('--over')
        over = float(args[i + 1])
        del args[i:i + 2]
    sheets = [pathlib.Path(a) for a in args] or sorted((ROOT / 're/work/worldcmp').glob('*/[0-9]*.png'))
    for path in sheets:
        if not path.stem.isdigit():
            continue
        sheet = np.asarray(Image.open(path).convert('RGB')).astype(int)
        original, port = game_area(sheet, ORIGINAL_AT), game_area(sheet, PORT_AT)
        differing = float((np.abs(original - port).sum(axis=2) > 0).mean()) * 100
        if differing < over:
            continue
        brightness_original, brightness_port = original.mean(axis=2), port.mean(axis=2)
        dx, dy, score = best_shift(brightness_original, brightness_port)
        core = original[SEARCH:-SEARCH, SEARCH:-SEARCH]
        shifted = port[SEARCH + dy:AREA - SEARCH + dy, SEARCH + dx:AREA - SEARCH + dx]
        after = float((np.abs(shifted - core).sum(axis=2) > 0).mean()) * 100
        brightness = brightness_port.mean() / max(brightness_original.mean(), 1)
        print(f'{path.parent.name[:34]:34} {path.stem:>2} {differing:5.1f}%  shift {dx:+3},{dy:+3} '
              f'(correlation {score:.2f})  after it {after:5.1f}%  brightness {brightness:.2f}')


if __name__ == '__main__':
    main()
