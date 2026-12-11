#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
output=${1:-"$PWD/dist"}
mkdir -p "$output"
output=$(cd "$output" && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
target_dir=${CARGO_TARGET_DIR:-target}
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT

export MACOSX_DEPLOYMENT_TARGET=12.0
cargo build --locked --release --target aarch64-apple-darwin --target x86_64-apple-darwin

app="$stage/SnazzAMP.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$stage/SnazzAMP.iconset"
lipo -create "$target_dir/aarch64-apple-darwin/release/snazzamp" \
    "$target_dir/x86_64-apple-darwin/release/snazzamp" -output "$app/Contents/MacOS/snazzamp"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" assets/skin/icon.png --out "$stage/SnazzAMP.iconset/icon_${size}x${size}.png" >/dev/null
    sips -z "$((2*size))" "$((2*size))" assets/skin/icon.png \
        --out "$stage/SnazzAMP.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$stage/SnazzAMP.iconset" -o "$app/Contents/Resources/SnazzAMP.icns"
rm -r "$stage/SnazzAMP.iconset"
cp -R skins "$app/Contents/Resources/"
cp LICENSE "$app/Contents/Resources/LICENSE"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "https://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleExecutable</key><string>snazzamp</string>
  <key>CFBundleIdentifier</key><string>com.snazzysoft.snazzamp</string>
  <key>CFBundleName</key><string>SnazzAMP</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleIconFile</key><string>SnazzAMP</string>
  <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
slices=" $(lipo -archs "$app/Contents/MacOS/snazzamp") "
[[ "$slices" == *" x86_64 "* && "$slices" == *" arm64 "* ]]
codesign --force --sign - "$app"
codesign --verify --strict "$app"
ln -s /Applications "$stage/Applications"
hdiutil create -ov -format UDZO -volname SnazzAMP -srcfolder "$stage" "$output/SnazzAMP-$version-macos-universal.dmg"
