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
open -a /Applications/Venus.app "$D/look.svg" "$D/part.step"; sleep 4; shot 2-different-types
cp "$D/look.svg" "$D/look two.svg"; open -a /Applications/Venus.app "$D/look.svg" "$D/look two.svg"; sleep 4; shot 2-same-type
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
osascript -e 'tell application "System Events" to tell process "Venus" to click menu item "About Venus" of menu 1 of menu bar item 2 of menu bar 1' 2>&1 || true; sleep 2; shot 9-about
osascript -e 'tell application "System Events" to keystroke "w" using command down' || true
kill -0 "$P" || { echo "The app closed while its tabs were used."; exit 1; }
echo "memory after all that: $(footprint "$P" 2>/dev/null | grep -m1 -iE 'footprint' || true)"
kill "$P"
# Updating itself, from a pretend GitHub on this Mac: a damaged download is refused, then a good one goes in
mkdir -p "$D/up/dmg"; cp -R /Applications/Venus.app "$D/up/dmg/"
plutil -replace CFBundleShortVersionString -string 99.0.0 "$D/up/dmg/Venus.app/Contents/Info.plist"
codesign --force --options runtime --entitlements mac/entitlements.plist -s - "$D/up/dmg/Venus.app"
hdiutil create -quiet -volname Venus -srcfolder "$D/up/dmg" -ov "$D/up/Venus.dmg"
cat > "$D/up/hub.py" <<'PY'
import http.server, os, sys
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(s):
        if s.path == '/latest': s.send_response(302); s.send_header('Location', 'http://127.0.0.1:8099/tag/v99.0.0'); s.end_headers(); return
        b = open(os.path.join(sys.argv[1], os.path.basename(s.path)), 'rb').read()
        s.send_response(200); s.send_header('Content-Length', str(len(b))); s.end_headers(); s.wfile.write(b)
http.server.HTTPServer(('127.0.0.1', 8099), H).serve_forever()
PY
python3 "$D/up/hub.py" "$D/up" 2>/dev/null & HUB=$!; sleep 2
at() { plutil -extract CFBundleShortVersionString raw -o - /Applications/Venus.app/Contents/Info.plist; }
export VENUS_RELEASES=http://127.0.0.1:8099
"$V" update --check
WAS=$(at); printf '%064d  Venus.dmg\n' 0 > "$D/up/Venus.dmg.sha256"
if "$V" update; then echo "It installed a damaged download."; exit 1; fi
[[ "$(at)" == "$WAS" ]] || { echo "A refused update changed the app."; exit 1; }
(cd "$D/up" && shasum -a 256 Venus.dmg > Venus.dmg.sha256)
# In the window: the button is there, and pressing it swaps the app and opens it again
open --env VENUS_RELEASES="$VENUS_RELEASES" -a /Applications/Venus.app; sleep 5; shot 10-update; click "Update to 99.0.0"
for _ in $(seq 40); do [[ "$(at 2>/dev/null)" == 99.0.0 ]] && break; sleep 1; done; sleep 4
if [[ "$(at)" != 99.0.0 ]]; then echo "The button didn't update it; trying the command."; "$V" update; fi
[[ "$(at)" == 99.0.0 ]] || { echo "The update didn't go in."; exit 1; }
pgrep -f "Venus.app/Contents/MacOS/Venus" >/dev/null && echo "It reopened by itself."
"$V" case snake "Still Works"; ls -a /Applications | grep -i venus
unset VENUS_RELEASES; kill $HUB; pkill -f "Venus.app/Contents/MacOS/Venus" || true
# How long real work takes, and the memory it needs
sysctl -n hw.ncpu machdep.cpu.brand_string
timed() { echo "== $*"; /usr/bin/time -l "$V" "$@" 2>&1 >/dev/null | grep -E " real|maximum resident" || true; }
awk 'BEGIN { srand(1); for (i = 0; i < 300000; i++) { s = ""; for (j = 0; j < 15; j++) s = s substr("ACGTTGCAACGGTCATTGCA", int(rand() * 11) + 1, 10); print "@r" i "\n" s "\n+\n" s } }' > "$D/reads.fastq"
screencapture -x "$D/photo.png"; "$V" "$D/photo.png" --to jpg --size 3000 >/dev/null
for i in 1 2 3 4 5 6 7 8; do cp "$D/photo 3000x"*.jpg "$D/p$i.jpg"; done; "$V" combine "$D"/p?.jpg >/dev/null
timed "$D/photo.png" --to jpg; timed "$D/photo.png" --to webp; timed compress "$D/p1.pdf"; timed split "$D/p1.pdf"; timed "$D/reads.fastq" --to fa; timed "$D/part.step" --to stl
# The pictures again, small, in the log, for anyone who can only read that
for f in build/shots/*.png; do sips -Z 1000 -s format jpeg -s formatOptions 60 "$f" --out "$D/s.jpg" >/dev/null && echo "SHOT $(basename "$f" .png) $(base64 -i "$D/s.jpg" | tr -d '\n')"; done || true
