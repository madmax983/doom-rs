#!/usr/bin/env bash
# Renderer oracle: play a shareware demo in the instrumented Chocolate Doom and
# in doom-app, dump every frame from both, and count the frames whose 3D view
# and whose status bar are pixel-identical.
#
# Usage:   bash render_diff.sh <N> <MAP> [workdir]
# Example: bash render_diff.sh 3 E1M7 /tmp/render3
#
# Shareware demos: 1 = E1M5, 2 = E1M3, 3 = E1M7. Both engines run at their
# default view size (screenblocks 9, high detail). Needs build.sh first (for
# renderer-dump.patch) and a release doom-app. Writes <workdir>/diff.txt with
# one "tic view_pixels bar_pixels" line per frame (how many pixels differ).
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$HERE/../.." && pwd)"
SRC="${ORACLE_BUILD_DIR:-$HERE/chocolate-doom}"
N="$1"
MAP="$2"
WORK="${3:-$(mktemp -d)}"
WAD="${WAD:-$REPO_ROOT/test-wads/doom1.wad}"
APP="${DOOM_APP:-$REPO_ROOT/target/release/doom-app}"

rm -rf "$WORK/choco" "$WORK/ours"
mkdir -p "$WORK/choco" "$WORK/demo"
CFG="$(mktemp -d)"
touch "$CFG/default.cfg" "$CFG/extra.cfg"

# Chocolate: CHOCO_SHOT_EVERY=1 dumps the frame after every R_RenderPlayerView.
(cd "$WORK" && SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy \
  CHOCO_SHOT_DIR="$WORK/choco" CHOCO_SHOT_EVERY=1 \
  "$SRC/src/chocolate-doom" -iwad "$WAD" -timedemo "demo$N" -nosound -nomusic \
  -config "$CFG/default.cfg" -extraconfig "$CFG/extra.cfg" >/dev/null 2>&1) || true
# (-timedemo ends with I_Error("timed ..."), a non-zero exit.)
FRAMES="$(find "$WORK/choco" -name 'shot_*.raw' | wc -l)"

# doom-app needs the demo as a file: pull DEMO<N> out of the IWAD.
python3 -I - "$WAD" "DEMO$N" "$WORK/demo/DEMO$N.lmp" <<'PY'
import struct, sys
wad, name, out = sys.argv[1], sys.argv[2].encode(), sys.argv[3]
data = open(wad, "rb").read()
count, table = struct.unpack_from("<ii", data, 4)
for i in range(count):
    pos, size, raw = struct.unpack_from("<ii8s", data, table + 16 * i)
    if raw.rstrip(b"\0") == name:
        open(out, "wb").write(data[pos:pos + size])
        break
else:
    sys.exit(f"{name.decode()} not in {wad}")
PY

"$APP" --iwad "$WAD" --warp "$MAP" --skill 3 --playdemo "$WORK/demo/DEMO$N.lmp" \
  --capture "$WORK/last.raw" --capture-frames "$((FRAMES + 1))" \
  --capture-dir "$WORK/ours" >/dev/null 2>&1

python3 -I "$HERE/cmp_frames.py" "$WORK/ours" "$WORK/choco" 9 > "$WORK/diff.txt"
echo "DEMO$N: of $(wc -l < "$WORK/diff.txt") frames, $(awk '$2 == 0' "$WORK/diff.txt" | wc -l) have an identical view and $(awk '$3 == 0' "$WORK/diff.txt" | wc -l) an identical status bar ($WORK/diff.txt)"
