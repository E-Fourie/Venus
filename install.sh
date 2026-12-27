#!/usr/bin/env bash
# Installs or updates Venus: downloads the latest release, puts it in Applications and opens it.
#   curl -fsSL https://raw.githubusercontent.com/E-Fourie/Venus/main/install.sh | bash
set -euo pipefail
die() { printf '  \033[31m✗\033[0m %s\n' "$*" >&2; exit 1; }
main() {
  [[ "$(uname)" == Darwin ]] || die "Venus is a Mac app."
  # Not uname -m, which says x86_64 in a terminal running under Rosetta
  [[ "$(sysctl -n hw.optional.arm64 2>/dev/null)" == 1 ]] || die "Venus needs a Mac with Apple silicon (M1 or newer)."
  local tmp; tmp="$(mktemp -d)"
  trap 'hdiutil detach -quiet "'"$tmp"'/disk" 2>/dev/null; rm -rf "'"$tmp"'"' EXIT
  local from=https://github.com/E-Fourie/Venus/releases/latest/download
  curl -fL --progress-bar "$from/Venus.dmg" -o "$tmp/Venus.dmg" || die "Couldn't download Venus."
  curl -fsSL "$from/Venus.dmg.sha256" -o "$tmp/sum" || die "Couldn't download Venus."
  [[ "$(shasum -a 256 "$tmp/Venus.dmg" | cut -d' ' -f1)" == "$(cut -d' ' -f1 "$tmp/sum")" ]] || die "The download was damaged. Try again."
  hdiutil attach -quiet -nobrowse -readonly -mountpoint "$tmp/disk" "$tmp/Venus.dmg" || die "Couldn't open the download."
  local to=/Applications; [[ -w $to ]] || { to="$HOME/Applications"; mkdir -p "$to"; }
  osascript -e 'if application id "io.github.e-fourie.venus" is running then tell application id "io.github.e-fourie.venus" to quit' >/dev/null 2>&1 || true
  # Copied beside the old one first, so a failed copy never leaves you with neither
  rm -rf "$to/.Venus-new.app"; cp -R "$tmp/disk/Venus.app" "$to/.Venus-new.app"
  rm -rf "$to/Venus.app"; mv "$to/.Venus-new.app" "$to/Venus.app"
  printf '  \033[32m✓\033[0m Venus %s is in %s\n' "$("$to/Venus.app/Contents/MacOS/Venus" version)" "$to"
  "$to/Venus.app/Contents/MacOS/Venus" raycast sync || true
  open "$to/Venus.app"
}
main
