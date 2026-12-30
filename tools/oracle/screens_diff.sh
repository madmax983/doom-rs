#!/usr/bin/env bash
# Screen oracle: play a demo in both engines and compare every screen of it,
# with the palette on it: levels, tallies, finales and each step of the melts.
#
# Usage:   bash screens_diff.sh <demo.lmp> <MAP> <iwad> [workdir]
# Example: python3 -I intermission_map.py ../../test-wads/doom1.wad /tmp/inter
#          bash screens_diff.sh /tmp/inter/tally.lmp E1M1 /tmp/inter/inter.wad
#
# Needs build.sh first and a release doom-app. MAP is the map in the demo's
# header. Writes <workdir>/diff.txt.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$HERE/../.." && pwd)"
SRC="${ORACLE_BUILD_DIR:-$HERE/chocolate-doom}"
DEMO="$(realpath "$1")"
MAP="$2"
WAD="$(realpath "$3")"
WORK="${4:-$(mktemp -d)}"
APP="${DOOM_APP:-$REPO_ROOT/target/release/doom-app}"

rm -rf "$WORK/choco" "$WORK/ours"
mkdir -p "$WORK/choco"
CFG="$(mktemp -d)"
touch "$CFG/default.cfg" "$CFG/extra.cfg"

# (-timedemo ends with I_Error("timed ..."), a non-zero exit.)
(cd "$WORK" && SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy \
  CHOCO_SHOT_DIR="$WORK/choco" CHOCO_SHOT_EVERY=1 CHOCO_SCREENS=1 CHOCO_PAL=1 CHOCO_FACE=1 \
  "$SRC/src/chocolate-doom" -iwad "$WAD" -timedemo "$DEMO" -nosound -nomusic \
  -config "$CFG/default.cfg" -extraconfig "$CFG/extra.cfg" \
  >/dev/null 2>"$WORK/choco.log") || true
FRAMES="$(find "$WORK/choco" -name 'shot_*.raw' | wc -l)"

"$APP" --iwad "$WAD" --warp "$MAP" --skill 3 --playdemo "$DEMO" \
  --capture "$WORK/last.raw" --capture-frames "$((FRAMES + 1))" \
  --capture-dir "$WORK/ours" >/dev/null 2>&1

python3 -I "$HERE/cmp_screens.py" "$WORK/ours" "$WORK/choco" "$WORK/choco.log" > "$WORK/diff.txt"
echo "$(basename "$DEMO"): $(tail -1 "$WORK/diff.txt") ($WORK/diff.txt)"
