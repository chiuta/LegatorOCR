#!/bin/sh
# Self-test of the simple mode under a virtual display. No mouse driver is needed: the window
# walks through its screens by itself (LEGATOROCR_GUI_SIMPLE_SHOTS), saves a picture of each
# one and checks that a typed correction reaches the text file without any button.
#   scripts/gui-simple-probe.sh target/release/legatorocr-gui PAGE.png [PAGE.png ...] [OUTDIR]
# Needs xvfb-run, Mesa software GL and python3 with Pillow (for the picture check). The pages are
# copied first, so the documents are written into OUTDIR/pages and the originals stay as they are.
# Exit status 0 only when the walk finished with no failure and every picture shows something.
set -e
GUI=$(realpath "$1"); shift
OUT=/tmp/gui-simple-probe
for last; do :; done
if [ ! -f "$last" ]; then mkdir -p "$last"; OUT=$(realpath "$last"); fi
rm -rf "$OUT/shots" "$OUT/pages" "$OUT/home"; mkdir -p "$OUT/shots" "$OUT/pages" "$OUT/home"
for p in "$@"; do [ -f "$p" ] && cp "$p" "$OUT/pages/"; done
export LIBGL_ALWAYS_SOFTWARE=1 HOME="$OUT/home" XDG_CONFIG_HOME="$OUT/home/.config"
export LEGATOROCR_GUI_SIMPLE=1 LEGATOROCR_GUI_SIMPLE_SHOTS="$OUT/shots"
xvfb-run -a -s "-screen 0 1400x1600x24" timeout 900 "$GUI" "$OUT"/pages/* > "$OUT/probe.log" 2>&1 || true
grep '^SIMPLE-PROBE:' "$OUT/probe.log" || { echo "no probe output; see $OUT/probe.log"; exit 1; }
grep -q '^SIMPLE-PROBE: finished, 0 failure' "$OUT/probe.log" || { echo "the walk did not finish cleanly"; exit 1; }
python3 -I - "$OUT/shots" <<'PY'
import sys, glob
from PIL import Image
bad = 0
files = sorted(glob.glob(sys.argv[1] + "/*.png"))
for f in files:
    im = Image.open(f).convert("RGB")
    colours = len(im.getcolors(maxcolors=1 << 24) or range(1 << 24))
    if im.width < 400 or colours < 8:
        print("empty-looking picture:", f); bad += 1
print(len(files), "pictures,", "all show something" if not bad else f"{bad} look empty")
sys.exit(1 if bad or len(files) < 12 else 0)
PY
