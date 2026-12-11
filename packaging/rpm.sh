#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
output=${1:-"$PWD/dist"}
mkdir -p "$output"
output=$(cd "$output" && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
arch=$(uname -m)
case "$arch" in
    x86_64|aarch64) ;;
    *) echo "Unsupported RPM architecture: $arch" >&2; exit 1 ;;
esac

cargo build --locked --release
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS}
root="$stage/root"
install -Dm755 "${CARGO_TARGET_DIR:-target}/release/snazzamp" "$root/usr/bin/snazzamp"
install -Dm644 assets/skin/icon.png "$root/usr/share/pixmaps/snazzamp.png"
install -Dm644 packaging/snazzamp.desktop "$root/usr/share/applications/snazzamp.desktop"
install -Dm644 LICENSE "$root/usr/share/licenses/snazzamp/LICENSE"
mkdir -p "$root/usr/share/snazzamp"
cp -R skins "$root/usr/share/snazzamp/"

cat > "$stage/SPECS/snazzamp.spec" <<SPEC
Name: snazzamp
Version: $version
Release: 1%{?dist}
Summary: Retro skinned music and internet radio player
License: MIT
URL: https://github.com/epitty1023/snazzamp
Requires: dejavu-sans-fonts, xdg-utils, ca-certificates, libxkbcommon-x11
Requires: (zenity or xdg-desktop-portal-gtk)

%description
SnazzAMP features magnetic player, equalizer, playlist, and radio windows.
It plays local audio files and internet radio streams.

%install
mkdir -p %{buildroot}
cp -a $root/. %{buildroot}/

%files
%license /usr/share/licenses/snazzamp/LICENSE
/usr/bin/snazzamp
/usr/share/pixmaps/snazzamp.png
/usr/share/applications/snazzamp.desktop
/usr/share/snazzamp
SPEC

rpmbuild -bb --define "_topdir $stage" --define "debug_package %{nil}" "$stage/SPECS/snazzamp.spec"
find "$stage/RPMS/$arch" -name '*.rpm' -exec cp {} "$output/" \;
