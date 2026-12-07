#!/usr/bin/env sh
# Build and install ez-calc for the current user (~/.local).
set -eu
cd "$(dirname "$0")/.."

PREFIX="${PREFIX:-$HOME/.local}"

cargo build --release -p ez-calc -p ez-calc-cli

install -Dm755 target/release/ez-calc     "$PREFIX/bin/ez-calc"
install -Dm755 target/release/ez-calc-cli "$PREFIX/bin/ez-calc-cli"
install -Dm644 assets/ez-calc.svg         "$PREFIX/share/icons/hicolor/scalable/apps/ez-calc.svg"
# Absolute Exec path: compositors/launchers often don't have ~/.local/bin on PATH.
mkdir -p "$PREFIX/share/applications"
sed "s|^Exec=.*|Exec=$PREFIX/bin/ez-calc|" assets/ez-calc.desktop > "$PREFIX/share/applications/ez-calc.desktop"

command -v update-desktop-database >/dev/null && update-desktop-database -q "$PREFIX/share/applications" || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$PREFIX/share/icons/hicolor" || true

echo "installed ez-calc to $PREFIX/bin"
