#!/usr/bin/env python3
"""Build a movement edge-case test IWAD and demo for the Chocolate Doom oracle.

Usage: python3 -I edge_map.py <doom1.wad> <outdir>

Writes <outdir>/edge.wad (a copy of the shareware IWAD whose E1M1 is replaced
by the test map) and <outdir>/edge.lmp (a v1.9 demo). Needs `zdbsp` on PATH.
Reuses the map and WAD helpers of crusher_map.py. See ADR 0021.

The player walks east through three cases:

1. Start (floor 40), a 24-unit step up to a ledge (floor 64), then a 64-unit
   drop. A WR 97 line in mid-air teleports the player to the corridor, still
   squatted from the step: `reactiontime` skips `P_MovePlayer`, so `onground`
   stays false and the view must stay low for the whole freeze.
2. The corridor's east end opens onto two sectors side by side: a 20-unit step
   (south) and a 72-unit ceiling (north), 16 units apart. The player walks into both at once:
   72 - 20 is too low, so it must be blocked although each half alone lets it
   through. It then strafes north and walks under the low ceiling.
3. In the hall beyond, an imp stands on a platform 36 units up, with one
   8-unit-deep tread at 18. Over both risers its box spans a 36-unit drop, so
   it must refuse to walk down.
"""

import importlib.util
import os
import subprocess
import sys
import tempfile

_spec = importlib.util.spec_from_file_location(
    "crusher_map", os.path.join(os.path.dirname(os.path.abspath(__file__)), "crusher_map.py")
)
crusher = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(crusher)

TELEPORT_DEST = 14
IMP = 3001


def build_map():
    m = crusher.Map()

    def strip(cells, y0, y1):
        """Side-by-side cells `(x0, x1, sector)`, open to each other."""
        for i, (x0, x1, sec) in enumerate(cells):
            m.line((x0, y1), (x1, y1), sec)
            m.line((x1, y0), (x0, y0), sec)
            if i == 0:
                m.line((x0, y0), (x0, y1), sec)
            if i + 1 < len(cells):
                m.line((x1, y1), (x1, y0), sec, cells[i + 1][2])
            else:
                m.line((x1, y1), (x1, y0), sec)

    start = m.sector(40, 200)
    ledge = m.sector(64, 200)
    pit = m.sector(0, 200)
    strip([(0, 96, start), (96, 104, ledge), (104, 400, pit)], 0, 128)
    m.line((150, 128), (150, 0), pit, pit, special=97, tag=2)  # faces west

    corridor = m.sector(0, 128, tag=2)
    step = m.sector(20, 128)
    low = m.sector(0, 72)
    hall = m.sector(0, 200)
    middle = m.sector(0, 128)
    tread = m.sector(18, 200)
    platform = m.sector(36, 200)
    # Corridor, open at x = 812 onto the step, a 16-unit strip and the low
    # ceiling. The strip keeps the step and the ceiling from sharing a line,
    # whose own opening would already be too low.
    m.line((512, 0), (512, 128), corridor)
    m.line((512, 128), (812, 128), corridor)
    m.line((812, 0), (512, 0), corridor)
    for y0, y1, sec in [(0, 56, step), (56, 72, middle), (72, 128, low)]:
        m.line((812, y1), (812, y0), corridor, sec)
        m.line((876, y1), (876, y0), sec, hall)
    m.line((812, 56), (876, 56), step, middle)  # faces south
    m.line((812, 72), (876, 72), middle, low)
    m.line((876, 0), (812, 0), step)
    m.line((812, 128), (876, 128), low)
    # Hall, tread, platform.
    m.line((876, 128), (1200, 128), hall)
    m.line((1200, 0), (876, 0), hall)
    m.line((1200, 128), (1200, 0), hall, tread)
    m.line((1200, 128), (1208, 128), tread)
    m.line((1208, 0), (1200, 0), tread)
    m.line((1208, 128), (1208, 0), tread, platform)
    m.line((1208, 128), (1400, 128), platform)
    m.line((1400, 128), (1400, 0), platform)
    m.line((1400, 0), (1208, 0), platform)

    m.thing(560, 64, TELEPORT_DEST, angle=0)
    m.thing(1300, 64, IMP, angle=180)
    m.thing(32, 64, 1, angle=0)  # player 1 start, facing east
    return m


def demo():
    """v1.9 demo: forward, sidemove, angleturn (high byte), buttons per tic."""
    header = bytes([109, 2, 1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0])
    walk, rest, fire = bytes([25, 0, 0, 0]), bytes([0, 0, 0, 0]), bytes([0, 0, 0, 1])
    left = bytes([0, 256 - 24, 0, 0])
    plan = [
        (walk, 32),  # up the step, off the ledge, into the teleporter
        (rest, 20),
        (walk, 50),  # into both openings at once: blocked
        (rest, 10),
        (left, 14),  # north, clear of the step
        (rest, 10),
        (walk, 30),  # under the low ceiling into the hall
        (rest, 20),
        (fire, 1),  # wake the imp
        (rest, 500),
    ]
    return header + b"".join(cmd * n for cmd, n in plan) + b"\x80"


def main():
    iwad, outdir = sys.argv[1], sys.argv[2]
    os.makedirs(outdir, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        src, built = os.path.join(tmp, "map.wad"), os.path.join(tmp, "built.wad")
        crusher.write_wad(src, b"PWAD", build_map().lumps())
        subprocess.run(["zdbsp", "-R", "-o", built, src], check=True, stdout=subprocess.DEVNULL)
        _, map_lumps = crusher.read_wad(built)
    kind, lumps = crusher.read_wad(iwad)
    start = next(i for i, (n, _) in enumerate(lumps) if n == "E1M1")
    end = start + 1
    while end < len(lumps) and lumps[end][0] in (
        "THINGS", "LINEDEFS", "SIDEDEFS", "VERTEXES", "SEGS",
        "SSECTORS", "NODES", "SECTORS", "REJECT", "BLOCKMAP",
    ):
        end += 1
    lumps[start:end] = map_lumps
    crusher.write_wad(os.path.join(outdir, "edge.wad"), kind, lumps)
    with open(os.path.join(outdir, "edge.lmp"), "wb") as f:
        f.write(demo())
    print(f"wrote {outdir}/edge.wad and {outdir}/edge.lmp")


if __name__ == "__main__":
    main()
