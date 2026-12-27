#!/usr/bin/env bash
# Builds Venus.app and Venus.dmg into build/. Needs a Mac with Rust, Node 22+, CMake and Apple's command line tools.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' core/Cargo.toml | head -1)"
export MACOSX_DEPLOYMENT_TARGET=12.0
mac/occt.sh
mac/helpers.sh
(cd core && cargo build --release --locked --target aarch64-apple-darwin)
(cd raycast && npm ci --no-audit --no-fund --loglevel=error && npm run -s build)

A=build/Venus.app/Contents
rm -rf build/Venus.app build/dmg build/Venus.dmg
mkdir -p "$A/MacOS" "$A/Helpers" "$A/Resources/licences" build/dmg
cp core/target/aarch64-apple-darwin/release/venus "$A/MacOS/Venus"
cp build/helpers/venus-image build/helpers/venus-cad "$A/Helpers/"
cp -R build/raycast "$A/Resources/raycast"
cp LICENSE "$A/Resources/licences/Venus.txt"
cp build/occt/*.txt "$A/Resources/licences/"
python3 mac/licences.py core/Cargo.toml > "$A/Resources/licences/Rust libraries.txt"
sed "s/VERSION/$VERSION/g" mac/Info.plist > "$A/Info.plist"
I=build/Venus.iconset; rm -rf $I; mkdir -p $I
for s in 16 32 128 256 512; do
  sips -z $s $s mac/icon.png --out "$I/icon_${s}x$s.png" >/dev/null
  sips -z $((s*2)) $((s*2)) mac/icon.png --out "$I/icon_${s}x$s@2x.png" >/dev/null
done
iconutil -c icns $I -o "$A/Resources/Venus.icns"
# Signed for this build only ("ad hoc"): Apple silicon won't run it otherwise. It isn't a paid developer signature.
for f in "$A/Helpers/venus-image" "$A/Helpers/venus-cad" build/Venus.app; do codesign --force --options runtime --entitlements mac/entitlements.plist -s - "$f"; done
codesign --verify --deep --strict build/Venus.app
cp -R build/Venus.app build/dmg/
ln -s /Applications build/dmg/Applications
hdiutil create -quiet -volname Venus -srcfolder build/dmg -format ULFO -ov build/Venus.dmg
echo "Venus $VERSION: $(du -sh build/Venus.app | cut -f1) app, $(du -h build/Venus.dmg | cut -f1) disk image"
