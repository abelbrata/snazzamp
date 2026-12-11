#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
output=${1:-"$PWD/dist"}
mkdir -p "$output"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
arch=$(dpkg --print-architecture)
case "$arch" in
    amd64|arm64) ;;
    *) echo "Unsupported Debian architecture: $arch" >&2; exit 1 ;;
esac

cargo build --locked --release
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/DEBIAN" "$stage/usr/share/snazzamp" "$stage/usr/share/doc/snazzamp"
install -Dm755 "${CARGO_TARGET_DIR:-target}/release/snazzamp" "$stage/usr/bin/snazzamp"
install -Dm644 assets/skin/icon.png "$stage/usr/share/pixmaps/snazzamp.png"
install -Dm644 packaging/snazzamp.desktop "$stage/usr/share/applications/snazzamp.desktop"
cp -R skins "$stage/usr/share/snazzamp/"
cp LICENSE "$stage/usr/share/doc/snazzamp/copyright"
cat > "$stage/DEBIAN/control" <<CONTROL
Package: snazzamp
Version: $version
Architecture: $arch
Maintainer: SnazzAMP contributors <https://github.com/epitty1023/snazzamp/issues>
Section: sound
Priority: optional
Depends: libc6 (>= 2.36), libgcc-s1, libasound2 | libasound2t64, libgtk-3-0 | libgtk-3-0t64, libx11-xcb1, libxkbcommon-x11-0, ca-certificates, fonts-dejavu-core, xdg-utils, zenity | xdg-desktop-portal-gtk | xdg-desktop-portal-kde
Recommends: libasound2-plugins
Homepage: https://github.com/epitty1023/snazzamp
Description: Retro skinned music and internet radio player
 SnazzAMP features magnetic player, equalizer, playlist, and radio windows.
 It plays local audio files and internet radio streams.
CONTROL
dpkg-deb --root-owner-group --build "$stage" "$output/snazzamp_${version}_${arch}.deb"
