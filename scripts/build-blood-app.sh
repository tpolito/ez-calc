#!/usr/bin/env bash
# Build the Blood version of the desktop app into blood/dist/ (Linux x86-64).
#
#   scripts/build-blood-app.sh          build blood/dist/ez-calc
#   scripts/build-blood-app.sh test     run the app's tests instead
#
# Why not just `blood build app.main`: Blood 0.0.19 compiles the C code of packages it fetches
# without inline assembly and only against system headers. Its own `ui` package needs inline
# assembly on Linux, and wgpu-native's headers would have to be in /usr/local. Both rules are for
# fetched packages only, so this puts Blood's sources and wgpu-native into blood/.deps and builds
# in a workspace there that has `ui` as a member.
#
# Needs git, curl, unzip, Clang 19+, a Vulkan driver and the development packages of Wayland, XCB,
# xkbcommon, FreeType, HarfBuzz and Fontconfig.
set -euo pipefail
cd "$(dirname "$0")/../blood"

BLOOD_TAG=v0.0.19
WGPU=v29.0.1.1
WGPU_SHA256=95a4d90c071005a98d03eab348beaa6b07e16eb00d1dcdb9f8348f75eb97ec5a

deps=$PWD/.deps
ws=$deps/workspace
out=$PWD/dist
mkdir -p "$deps" "$out"

if [ ! -d "$deps/blood" ]; then
  git clone -q --depth 1 --branch "$BLOOD_TAG" https://github.com/anomalyco/blood "$deps/blood"
fi
if [ ! -f "$deps/wgpu/lib/libwgpu_native.so" ]; then
  zip=$deps/wgpu.zip
  curl -fsSL -o "$zip" "https://github.com/gfx-rs/wgpu-native/releases/download/$WGPU/wgpu-linux-x86_64-release.zip"
  echo "$WGPU_SHA256  $zip" | sha256sum -c --quiet
  unzip -qo "$zip" -d "$deps/wgpu"
  rm "$zip"
fi

mode=${1:-build}
# clang plus wgpu-native. The app finds the library next to itself, tests in .deps.
if [ "$mode" = test ]; then rpath=$deps/wgpu/lib; else rpath="\$ORIGIN"; fi
cat > "$deps/cc" <<SCRIPT
#!/bin/sh
exec clang -isystem "$deps/wgpu/include" -L"$deps/wgpu/lib" -Wl,-rpath,'$rpath' "\$@"
SCRIPT
chmod +x "$deps/cc"

mkdir -p "$ws/pkg"
for p in abi regex ui verify; do
  [ -d "$ws/pkg/$p" ] || cp -r "$deps/blood/pkg/$p" "$ws/pkg/$p"
done
for p in fend engine pad app; do
  rm -rf "${ws:?}/$p"
  cp -r "$p" "$ws/$p"
  sed -i 's/, source: \.Blood//' "$ws/$p/package.blood"
done
cat > "$ws/workspace.blood" <<WORKSPACE
Workspace {
    members: [
        "fend", "engine", "pad", "app", "pkg/abi", "pkg/regex", "pkg/verify", "pkg/ui", "pkg/ui/app"
        "pkg/ui/tokens", "pkg/ui/authority", "pkg/ui/doc", "pkg/ui/handoff", "pkg/ui/render_plan"
    ]
}
WORKSPACE

cd "$ws"
if [ "$mode" = test ]; then
  BLOOD_CC="$deps/cc" blood test app
else
  BLOOD_CC="$deps/cc" blood build app.main -o "$out/ez-calc"
  cp "$deps/wgpu/lib/libwgpu_native.so" "$out/"
fi
