#!/usr/bin/env bash
# Builds the two helper programs into build/helpers. On Linux, only the CAD one.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
mkdir -p build/helpers
O=build/occt/lib
if [[ "$(uname)" == Darwin ]]; then
  swiftc -O -swift-version 5 -target arm64-apple-macos12.0 helpers/image.swift -o build/helpers/venus-image
  clang++ -std=c++17 -O2 -w -mmacosx-version-min=12.0 -Ibuild/occt/include helpers/cad.cpp $O/*.a -Wl,-dead_strip -framework CoreFoundation -framework IOKit -framework AppKit -lobjc -o build/helpers/venus-cad
else
  g++ -std=c++17 -O2 -w -Ibuild/occt/include helpers/cad.cpp -Wl,--start-group $O/*.a -Wl,--end-group -Wl,--gc-sections -lpthread -ldl -o build/helpers/venus-cad
fi
strip -x build/helpers/* 2>/dev/null || true
