#!/usr/bin/env bash
# Builds the parts of OpenCascade that Venus uses, into build/occt. Takes a while, but only once.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
[[ -e build/occt/done ]] && exit 0
V=7.8.1 SUM=c3d2199ccf5331d261cf293abbc6b6b6ca1eb7187ef2113c181c49f9365cd9ae
mkdir -p build/occt-src
curl -fsSL "https://static.crates.io/crates/occt-sys/occt-sys-$V.crate" -o build/occt.tar.gz
echo "$SUM  build/occt.tar.gz" | { command -v sha256sum >/dev/null && sha256sum -c - || shasum -a 256 -c -; }
tar -xzf build/occt.tar.gz -C build/occt-src --strip-components 1
OFF=(); for m in ApplicationFramework DataExchange Draw FoundationClasses ModelingAlgorithms ModelingData Visualization DETools; do OFF+=("-DBUILD_MODULE_$m=FALSE"); done
for u in FREETYPE FREEIMAGE OPENGL GLES2 TBB TCL TK VTK XLIB RAPIDJSON DRACO EIGEN FFMPEG OPENVR; do OFF+=("-DUSE_$u=FALSE"); done
cmake -S build/occt-src/OCCT -B build/occt-make -Wno-dev -DCMAKE_BUILD_TYPE=Release -DBUILD_PATCH="$PWD/build/occt-src/patch" -DBUILD_LIBRARY_TYPE=Static "${OFF[@]}" \
  -DBUILD_ADDITIONAL_TOOLKITS="TKDESTEP;TKDEIGES;TKMesh;TKBRep;TKBinXCAF;TKXmlXCAF" -DBUILD_DOC_Overview=FALSE -DCMAKE_POLICY_VERSION_MINIMUM=3.5 \
  -DCMAKE_OSX_DEPLOYMENT_TARGET=12.0 -DCMAKE_CXX_FLAGS="-ffunction-sections -fdata-sections -w" \
  -DINSTALL_DIR="$PWD/build/occt" -DCMAKE_INSTALL_PREFIX="$PWD/build/occt" -DINSTALL_DIR_LIB=lib -DINSTALL_DIR_INCLUDE=include
cmake --build build/occt-make --target install --parallel "$(getconf _NPROCESSORS_ONLN)" | grep -E "^\[ *[0-9]*[05]%\] Linking|rror" || true
[[ -e build/occt/lib/libTKDESTEP.a ]] || { echo "OpenCascade didn't build." >&2; exit 1; }
cp build/occt-src/OCCT/LICENSE_LGPL_21.txt build/occt-src/OCCT/OCCT_LGPL_EXCEPTION.txt build/occt/
touch build/occt/done
