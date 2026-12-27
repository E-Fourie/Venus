#!/usr/bin/env bash
# Builds Venus on this Mac and adds it to Raycast. Safe to re-run, for example after a git pull.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"

ok() { printf '  \033[32m✓\033[0m %s\n' "$*"; }
warn() { printf '  \033[33m!\033[0m %s\n' "$*"; }
die() { printf '  \033[31m✗\033[0m %s\n' "$*" >&2; exit 1; }

[[ "$(uname)" == "Darwin" ]] || die "macOS only."
[[ -d /Applications/Raycast.app ]] || warn "Raycast.app not found in /Applications; install it from raycast.com first."
xcode-select -p >/dev/null 2>&1 || die "Apple's command line tools are needed. Run xcode-select --install, then this again."

# The Raycast CLI needs Node 22+. Use the first one we can find (PATH, nvm, Homebrew).
node_ok() { [[ -x "$1" ]] && "$1" -e 'process.exit(parseInt(process.versions.node) >= 22 ? 0 : 1)' 2>/dev/null; }
NODE=""
for c in "$(command -v node || true)" \
         $(ls -d "$HOME"/.nvm/versions/node/v*/bin/node 2>/dev/null | sort -rV) \
         /opt/homebrew/bin/node /opt/homebrew/opt/node@22/bin/node /usr/local/bin/node /usr/local/opt/node@22/bin/node; do
  if node_ok "$c"; then NODE="$c"; break; fi
done
[[ -n "$NODE" ]] || die "Node.js 22 or newer is needed. Install it with: brew install node"
export PATH="$(dirname "$NODE"):$PATH"

npm install --no-audit --no-fund --loglevel=error
npm run -s helper || die "Couldn't build the converter. Update Apple's tools with: xcode-select --install"
ok "converter built for this Mac"
LOG="$(mktemp)"
if npm run -s selftest > "$LOG" 2>&1; then ok "test conversions all worked"
else warn "some test conversions failed (the rest still work):"; grep '^✗' "$LOG" | sed 's/^/     /' || tail -5 "$LOG"; fi
rm -f "$LOG"

echo
echo "     Adding it to Raycast. When it says it's ready, press Ctrl-C here; it stays installed."
echo
trap ':' INT # Ctrl-C stops ray develop, not this script
npx --no-install ray develop || true
trap - INT
echo
echo "  Done. Click files in Finder, then open Raycast and choose Convert File."
echo "  Give it a hotkey in Raycast → Settings → Extensions → Convert Files."
