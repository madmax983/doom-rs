#!/usr/bin/env python3
"""Compare every screen of two dumps: levels, tallies, finales and melts.

Usage: cmp_screens.py OURS_DIR CHOCO_DIR CHOCO_STDERR

OURS_DIR is doom-app's `--capture-dir`; CHOCO_DIR and CHOCO_STDERR come from
the oracle run with CHOCO_SCREENS=1, CHOCO_SHOT_DIR and CHOCO_PAL=1. Level
frames are compared at the default view size without the border and the message
line, which the oracle dumps too early; everything else is compared whole.
The first melt is left out: a timedemo runs two tics before it draws, so its
end screen and random numbers are one tic later than in doom-app.
Prints one line per differing frame, then a summary.
"""
import collections
import os
import re
import sys

import numpy as np

ours, choco, log = sys.argv[1:4]
palettes = {}
with open(log, errors="replace") as f:
    for match in re.finditer(r"^pal (\d+) (-?\d+)$", f.read(), re.M):
        palettes[int(match[1])] = int(match[2])
our_palettes = {}
with open(f"{ours}/palettes.csv") as f:
    next(f)
    for row in f:
        tic, palette = map(int, row.split(","))
        our_palettes[tic] = palette


def load(path):
    return np.fromfile(path, np.uint8).reshape(200, 320)


total, same = collections.Counter(), collections.Counter()


def count(kind, name, pixels):
    total[kind] += 1
    same[kind] += pixels == 0
    if pixels:
        print(kind, name, pixels)


names = sorted(os.listdir(choco))
melt_steps = collections.Counter(n[:10] for n in names if n.startswith("melt"))
first_melt = min(melt_steps, default="")
for name in names:
    if first_melt and name.startswith(first_melt):
        continue
    path = f"{ours}/{name}"
    kind = name[:4]
    if kind == "melt" and int(name[11:13]) == melt_steps[name[:10]]:
        # The last step shows the new screen whole; doom-app has it as a shot.
        path = f"{ours}/shot_{name[5:10]}.raw"
    if not os.path.exists(path):
        print("missing", name)
        total[kind] += 1
        continue
    diff = load(path) != load(f"{choco}/{name}")
    if kind == "melt":
        count("melt", name, int(diff.sum()))
        continue
    tic = int(name[5:10])
    if tic in palettes:
        count("view", name, int(diff[12:156, 16:304].sum()))
        count("bar", name, int(diff[168:].sum()))
    else:
        count("screen", name, int(diff.sum()))
    want = palettes.get(tic, 0)
    total["palette"] += 1
    same["palette"] += our_palettes.get(tic) == want
    if our_palettes.get(tic) != want:
        print("palette", tic, our_palettes.get(tic), want)
our_melts = sum(n.startswith("melt") for n in os.listdir(ours))
print("summary:", ", ".join(f"{k} {same[k]}/{total[k]}" for k in total),
      f"({our_melts} melt frames of ours)")
