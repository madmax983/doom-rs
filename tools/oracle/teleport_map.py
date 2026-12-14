#!/usr/bin/env python3
"""Build a teleporter test IWAD and demo for the Chocolate Doom oracle.

Usage: python3 -I teleport_map.py <doom1.wad> <outdir>

Writes <outdir>/telept.wad (a copy of the shareware IWAD whose E1M1 is
replaced by a teleporter test map) and <outdir>/telept.lmp (a v1.9 demo).
Needs `zdbsp` on PATH. Reuses the map and WAD helpers of crusher_map.py.

Sectors (index: area, tag, floor):

- 0: start corridor x 0..512, tag 0. Player 1 starts at (32, 64) facing east.
- 1: room x 0..256, y 256..512, tag 1. Teleport destination D1, FIRST in
  THINGS: the old doom-rs bug sent every teleport here.
- 2: room x 384..640, y 256..512, tag 2, floor 32. Destination D2 (facing
  north) with a zombieman standing on it, to be telefragged.
- 3: room x 1024..1280, y 256..512, tag 2. Destination D3, listed before D2
  in THINGS; vanilla still picks D2 because sector 2 comes before sector 3.
- 4: room x 0..256, y 640..896, tag 4, floor -16. Destination D4 (east).
- 5: monster box x 640..896, y 256..512, behind a blocking two-sided line
  from room 2. A demon in it wakes on the player's shot and walks west over
  a WR 126 (monsters only) line, tag 6.
- 6: room x 1408..1664, y 256..512, tag 6. Destination D6 for the demon.
- 7: room x 1408..1664, y 640..896, tag 9. Destination D9: the corridor's
  first line (WR 97, tag 9) faces east, so the player walking east crosses
  it from the back and must NOT teleport.

Lines: corridor x=64 WR 97 tag 9 (crossed from the back), corridor x=128
WR 97 tag 2, room 2 y=400 W1 39 tag 4, room 4 x=200 WR 97 tag 2.

The demo walks east into the tag 2 teleporter (frozen 18 tics on arrival),
walks north over the W1 line to room 4, east over the WR line back to room
2, then north over the spent W1 line, then fires once to wake the demon and
waits while it teleports.

Compare `CHOCO_CSV` / `CHOCO_ACTORS_CSV` output against doom-app
`--verify-demo telept.lmp --verify-log ... --verify-actors ...` with
`--iwad telept.wad`.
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
ZOMBIEMAN = 3004
DEMON = 3002


def build_map():
    m = crusher.Map()
    corridor = m.sector(0, 128)
    room1 = m.sector(0, 128, tag=1)
    room2 = m.sector(32, 160, tag=2)
    room3 = m.sector(0, 128, tag=2)
    room4 = m.sector(-16, 112, tag=4)
    box = m.sector(32, 160)
    room6 = m.sector(0, 128, tag=6)
    room9 = m.sector(0, 128, tag=9)
    assert (corridor, room1, room2, room3, room4, box, room6, room9) == tuple(range(8))

    m.room(0, 0, 512, 128, corridor)
    m.room(0, 256, 256, 512, room1)
    m.room(1024, 256, 1280, 512, room3)
    m.room(0, 640, 256, 896, room4)
    m.room(1408, 256, 1664, 512, room6)
    m.room(1408, 640, 1664, 896, room9)

    # Room 2 and the monster box share the x=640 wall: two-sided but
    # impassable (flag 1 is added below), so sound and sight pass.
    m.line((384, 256), (384, 512), room2)
    m.line((384, 512), (640, 512), room2)
    m.line((640, 256), (384, 256), room2)
    m.line((640, 512), (640, 256), room2, box)
    m.line((640, 512), (896, 512), box)
    m.line((896, 512), (896, 256), box)
    m.line((896, 256), (640, 256), box)

    # Teleport lines. A vertical line drawn downwards faces west, upwards
    # faces east; a line drawn eastwards faces south.
    m.line((64, 0), (64, 128), corridor, corridor, special=97, tag=9)  # faces east
    m.line((128, 128), (128, 0), corridor, corridor, special=97, tag=2)  # faces west
    m.line((384, 400), (640, 400), room2, room2, special=39, tag=4)  # faces south
    m.line((200, 896), (200, 640), room4, room4, special=97, tag=2)  # faces west
    m.line((704, 256), (704, 512), box, box, special=126, tag=6)  # faces east

    # Things: D1 first so the old "first destination in the map" bug shows.
    m.thing(128, 384, TELEPORT_DEST, angle=90)  # D1, sector 1 (tag 1)
    m.thing(1152, 384, TELEPORT_DEST, angle=0)  # D3, sector 3 (tag 2)
    m.thing(512, 320, TELEPORT_DEST, angle=90)  # D2, sector 2 (tag 2)
    m.thing(128, 700, TELEPORT_DEST, angle=0)  # D4, sector 4
    m.thing(1536, 384, TELEPORT_DEST, angle=180)  # D6, sector 6
    m.thing(1536, 768, TELEPORT_DEST, angle=0)  # D9, sector 7 (tag 9)
    m.thing(512, 330, ZOMBIEMAN, angle=270)  # stands on D2
    m.thing(832, 384, DEMON, angle=180)  # in the box, facing west
    m.thing(32, 64, 1, angle=0)  # player 1 start, facing east
    return m


def lumps_with_blocking_wall(m):
    """`Map.lumps`, with the room 2 / box line made impassable (flag 1)."""
    lumps = m.lumps()
    wall = m.lines.index(
        (m.vertex(640, 512), m.vertex(640, 256), 0, 0, 2, 5)
    )
    name, body = lumps[2]
    assert name == "LINEDEFS"
    off = wall * 14 + 4
    flags = int.from_bytes(body[off : off + 2], "little") | 1
    body = body[:off] + flags.to_bytes(2, "little") + body[off + 2 :]
    lumps[2] = (name, body)
    return lumps


def demo():
    """v1.9 demo: forward, sidemove, angleturn (high byte), buttons per tic."""
    header = bytes([109, 2, 1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0])
    walk, rest, fire = bytes([25, 0, 0, 0]), bytes([0, 0, 0, 0]), bytes([0, 0, 0, 1])
    # The player only fires once it has stopped for good: doom-rs moves the
    # player before the thinkers, so a monster chasing a moving player sees
    # it one tic ahead of vanilla (a known divergence unrelated to teleports).
    plan = [
        (walk, 30),  # over the back-facing line, into the tag 2 teleporter
        (rest, 20),
        (walk, 40),  # north over the W1 39 line to room 4
        (rest, 20),
        (walk, 40),  # east over the WR 97 line back to room 2
        (rest, 20),
        (walk, 40),  # north over the spent W1 line
        (rest, 40),
        (fire, 1),  # wake the demon
        (rest, 400),  # the demon walks into its teleporter
    ]
    body = b"".join(cmd * n for cmd, n in plan)
    return header + body + b"\x80"


def main():
    iwad, outdir = sys.argv[1], sys.argv[2]
    os.makedirs(outdir, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        src, built = os.path.join(tmp, "map.wad"), os.path.join(tmp, "built.wad")
        crusher.write_wad(src, b"PWAD", lumps_with_blocking_wall(build_map()))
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
    crusher.write_wad(os.path.join(outdir, "telept.wad"), kind, lumps)
    with open(os.path.join(outdir, "telept.lmp"), "wb") as f:
        f.write(demo())
    print(f"wrote {outdir}/telept.wad and {outdir}/telept.lmp")


if __name__ == "__main__":
    main()
