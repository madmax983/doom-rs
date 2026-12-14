#!/usr/bin/env python3
"""Build a crusher test IWAD and demo for the Chocolate Doom oracle.

Usage: python3 -I crusher_map.py <doom1.wad> <outdir>

Writes <outdir>/crush.wad (a copy of the shareware IWAD whose E1M1 is
replaced by a crusher test map; Chocolate refuses `-file` with the shareware
IWAD) and <outdir>/crush.lmp (a v1.9 demo that walks the player down the
corridor). Needs `zdbsp` on PATH to build the nodes.

The map is one east-west corridor (sector 0) with walk-over trigger lines,
four sealed rooms of monsters above it, and a crusher at the east end that
the player stands under until it kills them:

- x=96   W1 25  tag 1: crushAndRaise over room A (imp, zombieman, corpse)
- x=160  W1 6   tag 2: fastCrushAndRaise over room B (imp, demon)
- x=224  W1 44  tag 3: lowerAndCrush over room C (imp: it stalls)
- x=288  W1 141 tag 4: silentCrushAndRaise over room D (imp, sergeant)
- x=448  W1 57  tag 1: stop A          x=512  WR 74 tag 2: stop B
- x=640  WR 73  tag 1: restart A       x=704  WR 77 tag 2: restart B
- x=992  W1 25  tag 5: crushAndRaise over the corridor end (the player)

Compare `run.sh`-style CHOCO_CSV / CHOCO_ACTORS_CSV output against doom-app
`--verify-demo crush.lmp --verify-log ... --verify-actors ...` with
`--iwad crush.wad`.
"""

import os
import struct
import subprocess
import sys
import tempfile

FLOOR = b"FLOOR4_8"
CEIL = b"CEIL3_5\0"
WALL = b"STARTAN3"
NONE = b"-\0\0\0\0\0\0\0"


class Map:
    def __init__(self):
        self.vertexes = []
        self.lines = []  # (v1, v2, special, tag, front_sector, back_sector)
        self.sectors = []
        self.things = []

    def vertex(self, x, y):
        if (x, y) not in self.vertexes:
            self.vertexes.append((x, y))
        return self.vertexes.index((x, y))

    def sector(self, floor, ceil, tag=0, light=192):
        self.sectors.append((floor, ceil, tag, light))
        return len(self.sectors) - 1

    def line(self, a, b, front, back=None, special=0, tag=0):
        self.lines.append((self.vertex(*a), self.vertex(*b), special, tag, front, back))

    def room(self, x0, y0, x1, y1, sector):
        """A sealed rectangle; the right side of each line faces inside."""
        self.line((x0, y0), (x0, y1), sector)
        self.line((x0, y1), (x1, y1), sector)
        self.line((x1, y1), (x1, y0), sector)
        self.line((x1, y0), (x0, y0), sector)

    def thing(self, x, y, kind, angle=0, flags=7):
        self.things.append((x, y, angle, kind, flags))

    def lumps(self):
        sides = []
        lines = b""
        for v1, v2, special, tag, front, back in self.lines:
            flags = 1 if back is None else 4  # blocking / two-sided
            right = len(sides)
            mid = WALL if back is None else NONE
            sides.append((NONE, NONE, mid, front))
            left = 0xFFFF
            if back is not None:
                left = len(sides)
                sides.append((NONE, NONE, NONE, back))
            lines += struct.pack("<HHHHHHH", v1, v2, flags, special, tag, right, left)
        sidedefs = b"".join(
            struct.pack("<hh8s8s8sH", 0, 0, up, lo, mid, sec) for up, lo, mid, sec in sides
        )
        vertexes = b"".join(struct.pack("<hh", x, y) for x, y in self.vertexes)
        sectors = b"".join(
            struct.pack("<hh8s8shhh", f, c, FLOOR, CEIL, light, 0, tag)
            for f, c, tag, light in self.sectors
        )
        things = b"".join(struct.pack("<hhhhh", *t) for t in self.things)
        return [
            ("E1M1", b""),
            ("THINGS", things),
            ("LINEDEFS", lines),
            ("SIDEDEFS", sidedefs),
            ("VERTEXES", vertexes),
        ] + [("SECTORS", sectors)]


def build_map():
    m = Map()
    corridor = m.sector(0, 128)
    end = m.sector(0, 128, tag=5)
    # Corridor outline (x 0..1024), shared edge with the end crusher at 1024.
    m.line((0, 0), (0, 128), corridor)
    m.line((0, 128), (1024, 128), corridor)
    m.line((1024, 0), (0, 0), corridor)
    m.line((1024, 128), (1024, 0), corridor, end)
    m.line((1024, 128), (1152, 128), end)
    m.line((1152, 128), (1152, 0), end)
    m.line((1152, 0), (1024, 0), end)
    # Walk-over trigger lines across the corridor.
    triggers = [
        (96, 25, 1),
        (160, 6, 2),
        (224, 44, 3),
        (288, 141, 4),
        (448, 57, 1),
        (512, 74, 2),
        (640, 73, 1),
        (704, 77, 2),
        (992, 25, 5),
    ]
    for x, special, tag in triggers:
        m.line((x, 128), (x, 0), corridor, corridor, special, tag)
    # Sealed monster rooms, ceiling just above an imp (height 56).
    rooms = [
        (1, [(3001, 32), (3004, 96), (18, 64)]),  # imp, zombieman, dead former human
        (2, [(3001, 32), (3002, 96)]),  # imp, demon
        (3, [(3001, 64)]),  # imp
        (4, [(3001, 32), (3002, 96)]),  # imp, demon
    ]
    for i, (tag, monsters) in enumerate(rooms):
        x0 = 128 + i * 192
        sec = m.sector(0, 72, tag=tag)
        m.room(x0, 256, x0 + 128, 384, sec)
        for kind, dx in monsters:
            m.thing(x0 + dx, 320, kind, angle=270)
    m.thing(32, 64, 1, angle=0)  # player 1 start, facing east
    return m


def write_wad(path, kind, lumps):
    data = b""
    directory = b""
    offset = 12
    for name, body in lumps:
        directory += struct.pack("<ii8s", offset + len(data), len(body), name.encode())
        data += body
    header = struct.pack("<4sii", kind, len(lumps), 12 + len(data))
    with open(path, "wb") as f:
        f.write(header + data + directory)


def read_wad(path):
    with open(path, "rb") as f:
        raw = f.read()
    kind, count, diroff = struct.unpack("<4sii", raw[:12])
    lumps = []
    for i in range(count):
        off, size, name = struct.unpack("<ii8s", raw[diroff + 16 * i : diroff + 16 * i + 16])
        lumps.append((name.rstrip(b"\0").decode(), raw[off : off + size]))
    return kind, lumps


def demo():
    """v1.9 demo: walk east in stages, pausing so the crushers can work."""
    header = bytes([109, 2, 1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0])
    walk, rest = bytes([25, 0, 0, 0]), bytes([0, 0, 0, 0])
    plan = [
        (walk, 40),  # over the four start lines
        (rest, 90),
        (walk, 25),  # over 57 and 74: stop A and B
        (rest, 70),
        (walk, 25),  # over 73 and 77: restart A and B
        (rest, 70),
        (walk, 45),  # over the tag 5 line, into the end crusher
        (rest, 400),
    ]
    body = b"".join(cmd * n for cmd, n in plan)
    return header + body + b"\x80"


def main():
    iwad, outdir = sys.argv[1], sys.argv[2]
    os.makedirs(outdir, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        src, built = os.path.join(tmp, "map.wad"), os.path.join(tmp, "built.wad")
        write_wad(src, b"PWAD", build_map().lumps())
        subprocess.run(["zdbsp", "-R", "-o", built, src], check=True, stdout=subprocess.DEVNULL)
        _, map_lumps = read_wad(built)
    kind, lumps = read_wad(iwad)
    start = next(i for i, (n, _) in enumerate(lumps) if n == "E1M1")
    end = start + 1
    while end < len(lumps) and lumps[end][0] in (
        "THINGS", "LINEDEFS", "SIDEDEFS", "VERTEXES", "SEGS",
        "SSECTORS", "NODES", "SECTORS", "REJECT", "BLOCKMAP",
    ):
        end += 1
    lumps[start:end] = map_lumps
    write_wad(os.path.join(outdir, "crush.wad"), kind, lumps)
    with open(os.path.join(outdir, "crush.lmp"), "wb") as f:
        f.write(demo())
    print(f"wrote {outdir}/crush.wad and {outdir}/crush.lmp")


if __name__ == "__main__":
    main()
