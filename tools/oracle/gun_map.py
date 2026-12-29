#!/usr/bin/env python3
"""Build a gun-line and switch test IWAD for the Chocolate Doom oracle.

Usage: python3 -I gun_map.py <doom1.wad> <outdir>

Writes <outdir>/guns.wad (a copy of the shareware IWAD whose E1M1 is replaced
by a switch test map) and <outdir>/guns.lmp (a v1.9 demo). Needs `zdbsp` on
PATH. Reuses the map and WAD helpers of mover_map.py.

The map is one long room. The player walks east along its south wall and stops
at stations 125 units apart; the sectors the lines move are sealed rooms to
the north. South wall switches are in reach of the use key, north wall ones
only of a gun:

- x=96   south SR 62 (lift), used again while the lift is busy and after;
         north G1 24 (raiseFloor), shot twice
- x=221  south SR 63 (door); north GR 46 (door), hit by all seven shotgun
         pellets while the first switch is still pressed in
- x=346  south SR 60 on a floor that is already down, so a quick second use
         flips the switch out; north G1 47, with a two-sided G1 24 line in
         front of it that the shot passes through
- x=471  south GR 46, punched; the wall is 48 units away
- x=596  north: a barrel 71 units away, just out of a fist's reach but in the
         last blockmap cell of the swing
- x=721  south S1 11, the exit switch

A zombieman in an alcove north of the last station shoots at the player there
through a GR 46 line, which he may work, and a G1 24 line, which he may not.

The switches show only in the frames, so compare those too
(`CHOCO_SHOT_DIR`, `doom-app --capture-dir`), and the `snd` lines of
`CHOCO_FACE=1`.
"""

import importlib.util
import os
import subprocess
import sys
import tempfile

_spec = importlib.util.spec_from_file_location(
    "mover_map", os.path.join(os.path.dirname(os.path.abspath(__file__)), "mover_map.py")
)
mover = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(mover)
crusher = mover.crusher

SHOTGUN = 2001


class Map(mover.Map):
    """`mover.Map` with a texture per line."""

    def __init__(self):
        super().__init__()
        self.textures = {}
        self.steps = []

    def switch(self, a, b, front, special, tag, texture):
        self.textures[len(self.lines)] = texture
        self.line(a, b, front, special=special, tag=tag)

    def lumps(self):
        lumps = super().lumps()
        out = []
        for name, body in lumps:
            if name == "SIDEDEFS":
                body = bytearray(body)
                for line, texture in self.textures.items():
                    right = sum(1 if back is None else 2 for *_, back in self.lines[:line])
                    body[right * 30 + 20 : right * 30 + 28] = texture
                for line in self.steps:
                    right = sum(1 if back is None else 2 for *_, back in self.lines[:line])
                    body[right * 30 + 12 : right * 30 + 20] = crusher.WALL
                body = bytes(body)
            out.append((name, body))
        return out


def build_map():
    m = Map()
    room = m.sector(0, 128)
    # (x0, x1, special, tag, texture), west to east. The textures are 128 high:
    # a shorter one repeats into memory that no two engines agree on.
    south = [
        (56, 136, 62, 1, b"SW1BRN1\0"),
        (181, 261, 63, 3, b"SW1STRTN"),
        (306, 386, 60, 5, b"SW1COMP\0"),
        (431, 511, 46, 8, b"SW1METAL"),
        (681, 761, 11, 0, b"SW1DIRT\0"),
    ]
    north = [
        (32, 160, 24, 2, b"SW1GRAY\0"),
        (170, 280, 46, 4, b"SW1BRCOM"),
        (290, 402, 47, 7, b"SW1STON1"),
    ]
    x = 1024
    for x0, x1, special, tag, texture in reversed(south):
        m.line((x, 0), (x1, 0), room)
        m.switch((x1, 0), (x0, 0), room, special, tag, texture)
        x = x0
    m.line((x, 0), (0, 0), room)
    m.line((0, 0), (0, 256), room)
    x = 0
    for x0, x1, special, tag, texture in north:
        m.line((x, 256), (x0, 256), room)
        m.switch((x0, 256), (x1, 256), room, special, tag, texture)
        x = x1
    alcove = m.sector(48, 128)
    m.line((x, 256), (680, 256), room)
    m.steps.append(len(m.lines))
    m.line((680, 256), (760, 256), room, alcove)
    m.line((760, 256), (1024, 256), room)
    m.line((680, 256), (680, 400), alcove)
    m.line((680, 400), (760, 400), alcove)
    m.line((760, 400), (760, 256), alcove)
    m.line((1024, 256), (1024, 0), room)
    # Two-sided gun lines: one before the 47 switch, two before the zombieman.
    # His alcove is too high for him to leave.
    m.line((300, 192), (392, 192), room, room, 24, 6)
    m.line((680, 288), (760, 288), alcove, alcove, 46, 9)
    m.line((680, 272), (760, 272), alcove, alcove, 24, 10)

    def strip(x0, y0, specs):
        m.strip(x0, y0, [m.sector(floor, ceil, tag=tag) for floor, ceil, tag in specs])

    strip(0, 512, [(0, 192, 0), (64, 192, 1), (64, 192, 0)])  # lift
    strip(352, 512, [(0, 100, 0), (0, 160, 2), (0, 128, 0)])  # raiseFloor
    strip(704, 512, [(0, 128, 0), (0, 0, 3), (0, 128, 0)])  # doors
    strip(0, 704, [(0, 128, 0), (0, 0, 4), (0, 128, 0)])
    strip(352, 704, [(0, 128, 0), (0, 128, 5), (0, 128, 0)])  # a floor at rest
    strip(704, 704, [(0, 100, 0), (0, 160, 6), (0, 128, 0)])  # raiseFloor
    strip(0, 896, [(0, 128, 0), (8, 128, 7), (40, 128, 0)])  # raiseToNearest
    strip(352, 896, [(0, 128, 0), (0, 0, 8), (0, 128, 0)])  # doors
    strip(704, 896, [(0, 128, 0), (0, 0, 9), (0, 128, 0)])
    strip(0, 1088, [(0, 100, 0), (0, 160, 10), (0, 128, 0)])  # raiseFloor

    m.thing(155, 48, SHOTGUN)
    m.thing(596, 119, mover.BARREL)
    m.thing(720, 360, mover.ZOMBIEMAN, angle=270)
    m.thing(96, 48, 1, angle=0)  # player 1 start, facing east
    return m


def demo():
    """v1.9 demo: forward, sidemove, angleturn (high byte), buttons per tic."""
    header = bytes([109, 2, 1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0])
    rest, walk = bytes([0, 0, 0, 0]), bytes([25, 0, 0, 0])
    fire, use = bytes([0, 0, 0, 1]), bytes([0, 0, 0, 2])
    left, right = bytes([0, 0, 64, 0]), bytes([0, 0, 192, 0])
    fist = bytes([0, 0, 0, 4])
    step = [(walk, 15), (rest, 40)]
    plan = [
        (rest, 30),
        (right, 1),  # south
        (use, 1),
        (rest, 20),
        (use, 1),  # the lift is busy
        (rest, 170),
        (use, 1),
        (left, 2),  # north
        (fire, 1),
        (rest, 40),
        (fire, 1),  # the line is spent
        (rest, 20),
        (right, 1),
        *step,  # over the shotgun
        (rest, 20),
        (right, 1),
        (use, 1),
        (left, 2),
        (fire, 1),
        (rest, 70),
        (fire, 1),
        (rest, 60),
        (right, 1),
        *step,
        (right, 1),
        (use, 1),
        (rest, 8),
        (use, 1),  # flips out
        (rest, 40),
        (left, 2),
        (fire, 1),
        (rest, 60),
        (right, 1),
        *step,
        (fist, 1),
        (rest, 40),
        (right, 1),
        (fire, 1),
        (rest, 60),
        (left, 1),
        *step,
        (left, 1),
        (fire, 60),  # at the barrel out of reach
        (rest, 40),
        (right, 1),
        *step,
        (rest, 250),  # under the zombieman's fire
        (right, 1),
        (use, 1),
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
    crusher.write_wad(os.path.join(outdir, "guns.wad"), kind, lumps)
    with open(os.path.join(outdir, "guns.lmp"), "wb") as f:
        f.write(demo())
    print(f"wrote {outdir}/guns.wad and {outdir}/guns.lmp")


if __name__ == "__main__":
    main()
