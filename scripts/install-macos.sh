#!/usr/bin/env sh
# Build and install ez-calc for the current user on macOS:
#   ez-calc.app -> ~/Applications   (override with APP_DIR)
#   ez-calc-cli -> ~/.local/bin     (override with PREFIX)
set -eu
cd "$(dirname "$0")/.."

APP_DIR="${APP_DIR:-$HOME/Applications}"
PREFIX="${PREFIX:-$HOME/.local}"
BUNDLE_ID="${BUNDLE_ID:-com.ez-calc.app}"

[ "$(uname -s)" = Darwin ] || { echo "install-macos.sh: this script is for macOS" >&2; exit 1; }

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)"
VERSION="${VERSION:-0.1.0}"

cargo build --release -p ez-calc -p ez-calc-cli

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

# --- Assemble the .app bundle in a temp dir, then swap it into place. ---
APP="$WORK/ez-calc.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/ez-calc "$APP/Contents/MacOS/ez-calc"
chmod 755 "$APP/Contents/MacOS/ez-calc"

# Icon: render the SVG to a 1024px PNG (rsvg-convert if present, else Quick Look),
# then build an .icns with sips + iconutil. Skipped gracefully if anything fails.
ICON_KEY=""
PNG="$WORK/icon.png"
if command -v rsvg-convert >/dev/null 2>&1; then
  rsvg-convert -w 1024 -h 1024 assets/ez-calc.svg -o "$PNG" 2>/dev/null || true
fi
if [ ! -s "$PNG" ]; then
  qlmanage -t -s 1024 -o "$WORK" assets/ez-calc.svg >/dev/null 2>&1 \
    && mv "$WORK/ez-calc.svg.png" "$PNG" 2>/dev/null || true
fi
if [ -s "$PNG" ]; then
  SET="$WORK/ez-calc.iconset"
  mkdir -p "$SET"
  for s in 16 32 128 256 512; do
    sips -z "$s" "$s" "$PNG" --out "$SET/icon_${s}x${s}.png" >/dev/null
    d=$((s * 2))
    sips -z "$d" "$d" "$PNG" --out "$SET/icon_${s}x${s}@2x.png" >/dev/null
  done
  if iconutil -c icns "$SET" -o "$APP/Contents/Resources/ez-calc.icns" 2>/dev/null; then
    ICON_KEY="<key>CFBundleIconFile</key><string>ez-calc</string>"
  fi
fi
[ -n "$ICON_KEY" ] || echo "warning: could not generate app icon; continuing without it" >&2

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>ez-calc</string>
  <key>CFBundleDisplayName</key><string>ez-calc</string>
  <key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
  <key>CFBundleExecutable</key><string>ez-calc</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
  $ICON_KEY
</dict>
</plist>
EOF

# Ad-hoc sign so Gatekeeper / Apple Silicon accept the modified bundle locally.
codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || echo "warning: ad-hoc codesign failed" >&2

mkdir -p "$APP_DIR"
rm -rf "$APP_DIR/ez-calc.app"
mv "$APP" "$APP_DIR/ez-calc.app"
# Nudge Launch Services so Spotlight/Launchpad pick up the new bundle and icon.
LSREG=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
[ -x "$LSREG" ] && "$LSREG" -f "$APP_DIR/ez-calc.app" >/dev/null 2>&1 || true

# --- CLI ---
mkdir -p "$PREFIX/bin"
install -m755 target/release/ez-calc-cli "$PREFIX/bin/ez-calc-cli"

echo "installed ez-calc.app to $APP_DIR"
echo "installed ez-calc-cli to $PREFIX/bin"
case ":$PATH:" in
  *":$PREFIX/bin:"*) ;;
  *) echo "note: $PREFIX/bin is not on your PATH" ;;
esac
