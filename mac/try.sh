#!/usr/bin/env bash
# Opens the app from the disk image as a person would, takes pictures of it, and measures its memory.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
mkdir -p build/shots build/try/home
D="$PWD/build/try"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$D/disk" build/Venus.dmg
rm -rf /Applications/Venus.app; cp -R "$D/disk/Venus.app" /Applications/; hdiutil detach -quiet "$D/disk"
V=/Applications/Venus.app/Contents/MacOS/Venus
"$V" version
# The command, through a link like the one "venus link" makes
ln -sf "$V" "$D/venus"; cp core/tests/part.step "$D/"; "$D/venus" "$D/part.step" --to stl
/usr/bin/time -l "$V" case snake "Hello World" 2>&1 | grep -E "hello_world|maximum resident"
# The Raycast extension, with a stand-in for Raycast: the files should land where it looks for them
mkdir -p "$D/home/Applications/Raycast.app"
HOME="$D/home" "$V" raycast sync || true
ls "$D/home/.config/raycast/extensions/venus" && cat "$D/home/.config/raycast/extensions/venus/venus.json"
cat > "$D/look.svg" <<< '<svg xmlns="http://www.w3.org/2000/svg" width="300" height="200"><rect width="300" height="200" fill="#c33"/></svg>'
shot() { screencapture -x "build/shots/$1.png" || true; }
open -a /Applications/Venus.app; sleep 6; shot 1-empty
P=$(pgrep -f "Venus.app/Contents/MacOS/Venus" | head -1); [[ -n "$P" ]] || { echo "The app didn't stay open."; ls ~/Library/Logs/DiagnosticReports 2>/dev/null; exit 1; }
open -a /Applications/Venus.app "$D/look.svg" "$D/part.step"; sleep 4; shot 2-files
kill -0 "$P" || { echo "The app closed when given files."; exit 1; }
echo "memory: $(footprint "$P" 2>/dev/null | grep -m1 -iE 'footprint' || ps -o rss= -p "$P")"
# The other tabs, by clicking them, and at night
click() { osascript -e "tell application \"System Events\" to tell process \"Venus\" to click button \"$1\" of group 1 of window 1" 2>&1 || osascript -e "tell application \"System Events\" to tell process \"Venus\" to click button \"$1\" of window 1" 2>&1 || true; sleep 1; }
type_in() { osascript -e "tell application \"System Events\" to keystroke \"$1\"" || true; sleep 1; }
osascript -e 'tell application "Venus" to activate' || true; sleep 1
click Text; type_in "venus orbits closest to the sun"; shot 3-text
click Time; type_in "3pm Friday Sydney"; shot 4-time
osascript -e 'tell application "System Events" to tell appearance preferences to set dark mode to true' || true; sleep 2; shot 5-dark-time
click Files; shot 6-dark-files
# The PDF and DNA tools, run by the app itself, and offered in its list
"$V" combine "$D/look.svg" "$D/look.svg" >/dev/null; "$V" combine "$D/look.pdf" "$D/look.svg"; "$V" split "$D/look combined.pdf"
printf '>x\nATGGCGTGA\n' > "$D/gene.fasta"; "$V" protein "$D/gene.fasta"
osascript -e 'tell application "System Events" to tell appearance preferences to set dark mode to false' || true
open -a /Applications/Venus.app "$D/look combined.pdf"; sleep 3; shot 7-pdf
osascript -e 'tell application "System Events" to tell process "Venus" to click pop up button 1 of window 1' 2>&1 || true; sleep 1; shot 8-pdf-list
osascript -e 'tell application "System Events" to key code 53' || true
kill -0 "$P" || { echo "The app closed while its tabs were used."; exit 1; }
echo "memory after all that: $(footprint "$P" 2>/dev/null | grep -m1 -iE 'footprint' || true)"
kill "$P"
# How long real work takes, and the memory it needs
sysctl -n hw.ncpu machdep.cpu.brand_string
timed() { echo "== $*"; /usr/bin/time -l "$V" "$@" 2>&1 >/dev/null | grep -E " real|maximum resident" || true; }
awk 'BEGIN { srand(1); for (i = 0; i < 300000; i++) { s = ""; for (j = 0; j < 15; j++) s = s substr("ACGTTGCAACGGTCATTGCA", int(rand() * 11) + 1, 10); print "@r" i "\n" s "\n+\n" s } }' > "$D/reads.fastq"
screencapture -x "$D/photo.png"; "$V" "$D/photo.png" --to jpg --size 3000 >/dev/null
for i in 1 2 3 4 5 6 7 8; do cp "$D/photo 3000x"*.jpg "$D/p$i.jpg"; done; "$V" combine "$D"/p?.jpg >/dev/null
timed "$D/photo.png" --to jpg; timed "$D/photo.png" --to webp; timed compress "$D/p1.pdf"; timed split "$D/p1.pdf"; timed "$D/reads.fastq" --to fa; timed "$D/part.step" --to stl
# The pictures again, small, in the log, for anyone who can only read that
for f in build/shots/*.png; do sips -Z 1000 -s format jpeg -s formatOptions 60 "$f" --out "$D/s.jpg" >/dev/null && echo "SHOT $(basename "$f" .png) $(base64 -i "$D/s.jpg" | tr -d '\n')"; done || true
