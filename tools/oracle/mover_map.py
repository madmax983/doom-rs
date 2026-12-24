#!/usr/bin/env python3
"""Build a door, floor and platform test IWAD for the Chocolate Doom oracle.

Usage: python3 -I mover_map.py <doom1.wad> <outdir>

Writes <outdir>/movers.wad (a copy of the shareware IWAD whose E1M1 is
replaced by a mover test map) and <outdir>/movers.lmp (a v1.9 demo of a little
over five minutes). Needs `zdbsp` on PATH. Reuses the map and WAD helpers of
crusher_map.py.

The map is one east-west corridor with walk-over lines, a manual door near its
east end, and sealed rooms to the north whose sectors those lines move:

- x=64   W1 37  tag 1: lowerAndChange, takes nukage and special 7 on arrival
- x=96   W1 8   tag 3: 8-unit stairs, one step blocked by an imp
- x=128  W1 100 tag 9: turbo stairs
- x=160  W1 53  tag 4: two perpetual platforms (one P_Random each)
- x=192  W1 4   tag 5: a door that keeps closing on an imp
- x=224  W1 10  tag 6: a lift; x=256 W1 36 tag 6: turboLower, which must do
  nothing while the lift owns the sector
- x=288  W1 5   tag 7: raiseFloor under a barrel
- x=320  W1 56  tag 8: raiseFloorCrush under an imp
- x=352  W1 22  tag 10: raiseToNearestAndChange
- x=384  W1 59  tag 11: raiseFloor24AndChange
- x=416  W1 16  tag 12: close30ThenOpen
- x=448  WR 91  tag 12: raiseFloor on the sector that door owns
- x=576  W1 54  tag 4: platforms into stasis; x=704 WR 87 tag 4: restart them
- wall x=768..1024 S1 9 tag 2: a donut
- x=1088 line 1, a DR door: opened, closed by a second use, opened again, with
  a demon behind it that opens doors too

Two more rooms hold a sector special 10 door (closes after 30 seconds) and a
sector special 14 door (opens after 5 minutes).

Compare `CHOCO_CSV`, `CHOCO_ACTORS_CSV` and `CHOCO_SECTORS_CSV` output with
doom-app `--verify-demo movers.lmp --verify-log ... --verify-actors ...
--verify-sectors ...` and `--iwad movers.wad`.
"""

import importlib.util
import os
import struct
import subprocess
import sys
import tempfile

_spec = importlib.util.spec_from_file_location(
    "crusher_map", os.path.join(os.path.dirname(os.path.abspath(__file__)), "crusher_map.py")
)
crusher = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(crusher)

IMP, DEMON, ZOMBIEMAN, BARREL = 3001, 3002, 3004, 2035
NUKAGE = b"NUKAGE1\0"


class Map(crusher.Map):
    """`crusher.Map` with floor flats and sector specials."""

    def __init__(self):
        super().__init__()
        self.flats = {}
        self.specials = {}

    def sector(self, floor, ceil, tag=0, light=192, flat=None, special=0):
        index = super().sector(floor, ceil, tag, light)
        if flat:
            self.flats[index] = flat
        self.specials[index] = special
        return index

    def rect(self, x0, y0, x1, y1, inside, outside):
        """An island: `inside` in front of its lines, `outside` behind."""
        self.line((x0, y0), (x0, y1), inside, outside)
        self.line((x0, y1), (x1, y1), inside, outside)
        self.line((x1, y1), (x1, y0), inside, outside)
        self.line((x1, y0), (x0, y0), inside, outside)

    def strip(self, x0, y0, sectors, width=96, height=128):
        """Sectors side by side; each joining line faces the western one."""
        y1 = y0 + height
        self.line((x0, y0), (x0, y1), sectors[0])
        for i, sector in enumerate(sectors):
            a, b = x0 + i * width, x0 + (i + 1) * width
            self.line((a, y1), (b, y1), sector)
            self.line((b, y0), (a, y0), sector)
            behind = sectors[i + 1] if i + 1 < len(sectors) else None
            self.line((b, y1), (b, y0), sector, behind)

    def lumps(self):
        lumps = super().lumps()
        name, body = lumps[-1]
        assert name == "SECTORS"
        body = bytearray(body)
        for index, flat in self.flats.items():
            body[index * 26 + 4 : index * 26 + 12] = flat
        for index, special in self.specials.items():
            struct.pack_into("<h", body, index * 26 + 22, special)
        lumps[-1] = (name, bytes(body))
        return lumps


def build_map():
    m = Map()
    corridor = m.sector(0, 128)
    door = m.sector(0, 0)
    end = m.sector(0, 128)
    m.line((0, 0), (0, 128), corridor)
    m.line((0, 128), (768, 128), corridor)
    m.line((768, 128), (1024, 128), corridor, special=9, tag=2)
    m.line((1024, 128), (1088, 128), corridor)
    m.line((1088, 0), (0, 0), corridor)
    m.line((1088, 128), (1088, 0), corridor, door, special=1)
    m.line((1088, 128), (1120, 128), door)
    m.line((1120, 0), (1088, 0), door)
    m.line((1120, 0), (1120, 128), end, door, special=1)
    m.line((1120, 128), (1408, 128), end)
    m.line((1408, 128), (1408, 0), end)
    m.line((1408, 0), (1120, 0), end)
    for x, special, tag in [
        (64, 37, 1),
        (96, 8, 3),
        (128, 100, 9),
        (160, 53, 4),
        (192, 4, 5),
        (224, 10, 6),
        (256, 36, 6),
        (288, 5, 7),
        (320, 56, 8),
        (352, 22, 10),
        (384, 59, 11),
        (416, 16, 12),
        (448, 91, 12),
        (576, 54, 4),
        (704, 87, 4),
    ]:
        m.line((x, 128), (x, 0), corridor, corridor, special, tag)

    # lowerAndChange: an island in nukage.
    pool = m.sector(0, 160, flat=NUKAGE, special=7)
    island = m.sector(32, 160, tag=1)
    m.room(0, 256, 256, 512, pool)
    m.rect(64, 320, 192, 448, island, pool)
    m.thing(128, 384, IMP)

    # Donut: pillar 32, nukage ring -24, model 0.
    model = m.sector(0, 160)
    ring = m.sector(-24, 160, flat=NUKAGE, special=7)
    pillar = m.sector(32, 160, tag=2)
    m.room(320, 256, 640, 512, model)
    m.rect(368, 288, 592, 480, ring, model)
    m.rect(480, 384, 416, 320, ring, pillar)
    m.thing(448, 352, BARREL)
    m.thing(544, 384, IMP)

    def strip(x0, y0, specs, things):
        """`specs`: (floor, ceil, tag[, flat, special]); `things`: (column, kind)."""
        sectors = [
            m.sector(s[0], s[1], tag=s[2], flat=s[3] if len(s) > 3 else None,
                     special=s[4] if len(s) > 4 else 0)
            for s in specs
        ]
        m.strip(x0, y0, sectors)
        for column, kind in things:
            m.thing(x0 + column * 96 + 48, y0 + 64, kind, angle=90)

    # Stairs; the third step has room for the imp and 12 units.
    strip(704, 256, [(0, 192, 3), (0, 192, 0), (0, 68, 0), (0, 192, 0)],
          [(0, BARREL), (2, IMP), (3, ZOMBIEMAN)])
    strip(1152, 256, [(0, 192, 9), (0, 192, 0), (0, 192, 0), (0, 192, 0)],
          [(1, IMP), (3, BARREL)])
    # Perpetual platforms.
    strip(0, 576, [(0, 192, 0), (32, 192, 4), (64, 192, 0), (16, 192, 4)],
          [(1, IMP), (3, BARREL)])
    # A door sector with an imp in it, 4 units over its head.
    strip(448, 576, [(0, 128, 0), (0, 60, 5), (0, 128, 0)], [(1, IMP)])
    # The lift.
    strip(800, 576, [(0, 192, 0), (64, 192, 6), (64, 192, 0)], [(1, IMP)])
    # raiseFloor and raiseFloorCrush.
    strip(1152, 576, [(0, 100, 0), (0, 160, 7), (0, 128, 0)], [(1, BARREL)])
    strip(0, 768, [(0, 100, 0), (0, 96, 8), (0, 128, 0)], [(1, IMP)])
    # raiseToNearestAndChange and raiseFloor24AndChange.
    strip(352, 768, [(0, 128, 0), (8, 128, 10, NUKAGE, 7), (40, 128, 0)], [(1, IMP)])
    strip(704, 768, [(0, 128, 0), (8, 128, 11, NUKAGE, 7), (40, 128, 0)], [(1, BARREL)])
    # close30ThenOpen, then sector specials 10 and 14.
    strip(1056, 768, [(0, 128, 0), (0, 100, 12), (0, 128, 0)], [])
    # Nothing stands under the special 10 door: vanilla never sets its
    # `topheight`, so where it goes when blocked depends on old memory.
    strip(0, 960, [(0, 128, 0), (0, 96, 0, None, 10), (0, 128, 0)], [])
    strip(352, 960, [(0, 128, 0), (0, 0, 0, None, 14), (0, 128, 0)], [])

    m.thing(1340, 64, DEMON, angle=180)  # behind the manual door
    m.thing(32, 80, 1, angle=0)  # player 1 start, facing east
    return m


def demo():
    """v1.9 demo: forward, sidemove, angleturn (high byte), buttons per tic."""
    header = bytes([109, 2, 1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0])
    walk, rest, use = bytes([25, 0, 0, 0]), bytes([0, 0, 0, 0]), bytes([0, 0, 0, 2])
    left, right = bytes([0, 0, 64, 0]), bytes([0, 0, 192, 0])
    plan = [
        (walk, 52),  # over every start line
        (rest, 200),
        (walk, 20),  # over 54: stasis
        (rest, 60),
        (walk, 20),  # over 87: restart
        (rest, 30),
        (left, 1),
        (use, 1),  # the donut switch
        (right, 1),
        (rest, 20),
        (walk, 45),  # to the manual door
        (rest, 10),
        (use, 1),  # open it
        (rest, 30),
        (use, 1),  # close it while it opens
        (rest, 20),
        (use, 1),  # and open it again
        (rest, 90),
        (use, 1),  # close it from the top
        (rest, 10400),  # past the five-minute door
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
    crusher.write_wad(os.path.join(outdir, "movers.wad"), kind, lumps)
    with open(os.path.join(outdir, "movers.lmp"), "wb") as f:
        f.write(demo())
    print(f"wrote {outdir}/movers.wad and {outdir}/movers.lmp")


if __name__ == "__main__":
    main()
