#!/usr/bin/env python3
"""Build a test IWAD whose levels are quick to leave, for the screen effects.

Usage: python3 -I intermission_map.py <doom1.wad> <outdir>

Writes <outdir>/inter.wad (a copy of the shareware IWAD with E1M1, E1M8 and
E1M9 replaced by one short test map) and four v1.9 demos. Needs `zdbsp` on
PATH. Reuses the map and WAD helpers of mover_map.py.

The map is one east-west corridor. East of the player lie health and armor
bonuses, a berserk pack, a radiation suit, a barrel, two monsters, a secret
sector and a pool of nukage, then the exit (W1 52). The secret exit (W1 124) is
behind the player. E1M9 has no suit.

- tally.lmp (E1M1): palette flashes of every color, the exit, the whole tally
  at its own pace, the map screen, then E1M2.
- secret.lmp (E1M1): the secret exit, the tally cut short, E1M9 and its exit,
  then E1M4.
- death.lmp (E1M9): dies in the nukage, then starts over with the use key.
- finale.lmp (E1M8): the exit into the finale text, then the art screen.

`screens_diff.sh` runs both engines on one of them and compares every screen.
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

HEALTH_BONUS, ARMOR_BONUS, BERSERK, SUIT = 2014, 2015, 2023, 2025
MAP_LUMPS = (
    "THINGS", "LINEDEFS", "SIDEDEFS", "VERTEXES", "SEGS",
    "SSECTORS", "NODES", "SECTORS", "REJECT", "BLOCKMAP",
)


def build_map(suit):
    m = mover.Map()
    start = m.sector(0, 128)
    pool = m.sector(-8, 128, flat=mover.NUKAGE, special=16)  # 20% damage
    secret = m.sector(0, 128, special=9)
    end = m.sector(0, 128)
    sectors = [(-256, 512, start), (512, 768, pool), (768, 896, secret), (896, 1280, end)]
    for i, (x0, x1, sector) in enumerate(sectors):
        m.line((x0, 128), (x1, 128), sector)
        m.line((x1, 0), (x0, 0), sector)
        behind = sectors[i + 1][2] if i + 1 < len(sectors) else None
        m.line((x1, 128), (x1, 0), sector, behind)
    m.line((-256, 0), (-256, 128), start)
    m.line((-128, 0), (-128, 128), start, start, special=124)
    m.line((1024, 128), (1024, 0), end, end, special=52)
    for i in range(4):
        m.thing(128 + i * 32, 64, HEALTH_BONUS)
    m.thing(272, 64, ARMOR_BONUS)
    m.thing(320, 64, BERSERK)
    if suit:
        m.thing(448, 64, SUIT)
    m.thing(480, 112, mover.BARREL)
    # Looking away: they wake at the first shot (doom-app leaves out `lastlook`,
    # which delays a monster that could see the player from the start).
    m.thing(440, 64, mover.ZOMBIEMAN)
    m.thing(1200, 32, mover.ZOMBIEMAN)
    m.thing(0, 64, 1, angle=0)  # player 1 start, facing east
    return m


REST, WALK, BACK = bytes([0, 0, 0, 0]), bytes([50, 0, 0, 0]), bytes([206, 0, 0, 0])
FIRE, USE = bytes([0, 0, 0, 1]), bytes([0, 0, 0, 2])
TURN = bytes([25, 0, 2, 0])
# Something to see in the level after: walk, turn and shoot.
PLAY = [(WALK, 40), (TURN, 60), (FIRE, 30), (WALK, 60), (REST, 60)]


def demo(level, plan):
    """v1.9 demo: forward, sidemove, angleturn (high byte), buttons per tic."""
    header = bytes([109, 2, 1, level, 0, 0, 0, 0, 0, 1, 0, 0, 0])
    return header + b"".join(cmd * n for cmd, n in plan) + b"\x80"


CROSS = [(WALK, 14), (REST, 40), (FIRE, 90), (WALK, 40), (REST, 50), (WALK, 90)]
DEMOS = {
    # The exit is crossed during the last walk; the rest falls to the tally.
    "tally": demo(1, [*CROSS, (REST, 900), (USE, 1), (REST, 500), *PLAY]),
    "secret": demo(1, [
        (REST, 20), (BACK, 40), (REST, 30), (FIRE, 5), (REST, 5), (FIRE, 5), (REST, 200),
        *CROSS, (REST, 40), (USE, 1), (REST, 20), (USE, 1), (REST, 30), (USE, 1), (REST, 200),
        *PLAY,
    ]),
    "death": demo(9, [*CROSS[:3], (WALK, 25), (REST, 400), (USE, 1), (REST, 60), *PLAY]),
    "finale": demo(8, [*CROSS, (REST, 2400)]),
}


def built_map(suit):
    with tempfile.TemporaryDirectory() as tmp:
        src, built = os.path.join(tmp, "map.wad"), os.path.join(tmp, "built.wad")
        crusher.write_wad(src, b"PWAD", build_map(suit).lumps())
        subprocess.run(["zdbsp", "-R", "-o", built, src], check=True,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return crusher.read_wad(built)[1]


def main():
    iwad, outdir = sys.argv[1], sys.argv[2]
    os.makedirs(outdir, exist_ok=True)
    kind, lumps = crusher.read_wad(iwad)
    for name in ("E1M1", "E1M8", "E1M9"):
        start = next(i for i, (n, _) in enumerate(lumps) if n == name)
        end = start + 1
        while end < len(lumps) and lumps[end][0] in MAP_LUMPS:
            end += 1
        lumps[start:end] = [(name, b""), *built_map(name != "E1M9")[1:]]
    # The shareware IWAD has no berserk pack: lend it the light goggles' sprite.
    goggles = next(i for i, (n, _) in enumerate(lumps) if n == "PVISA0")
    lumps.insert(goggles, ("PSTRA0", lumps[goggles][1]))
    crusher.write_wad(os.path.join(outdir, "inter.wad"), kind, lumps)
    for name, data in DEMOS.items():
        with open(os.path.join(outdir, f"{name}.lmp"), "wb") as f:
            f.write(data)
    print(f"wrote {outdir}/inter.wad and {', '.join(DEMOS)}.lmp")


if __name__ == "__main__":
    main()
