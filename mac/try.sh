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
kill "$P"
