#!/bin/bash
set -eu
cd "$(dirname "$0")/../.."
app="${1:?Provide a destination ending in .app}"
mac="$app/Contents/MacOS"
mkdir -p "$mac"
cat > "$app/Contents/Info.plist" <<'XML'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>Crystal</string>
<key>CFBundleIdentifier</key><string>local.vana.crystal.world</string>
<key>CFBundleName</key><string>Vana Crystal World</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>0.2.0</string>
<key>CFBundleVersion</key><string>1</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
</dict></plist>
XML
swiftc -target arm64-apple-macos13 -parse-as-library -O -module-cache-path target/swift-cache release/crystal/Crystal.swift -o "$mac/Crystal"
cp target/release/vana-client "$mac/"
codesign --force -s - "$mac/vana-client"
codesign --force -s - "$app"
codesign --verify --deep --strict "$app"
