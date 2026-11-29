#!/bin/sh
# Builds build/Masry Dictate.app. Signs with $SIGN_IDENTITY (default: your Apple Development certificate,
# which keeps macOS permissions across rebuilds); releases pass a Developer ID identity.
set -eu
cd "$(dirname "$0")"

# xcodebuild (not `swift build`) compiles MLX's Metal shaders; the flag allows mlx-swift-lm's tokenizer macro.
xcodebuild -quiet -scheme MasryDictate -configuration Release -destination 'platform=macOS' \
    -derivedDataPath .build/xcode -skipMacroValidation build
products=".build/xcode/Build/Products/Release"
app="build/Masry Dictate.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$products/MasryDictate" "$app/Contents/MacOS/"
cp -R "$products"/*.bundle "$app/Contents/Resources/"
iconset=".build/AppIcon.iconset"
rm -rf "$iconset"
swift assets/make_icon.swift "$iconset"
iconutil -c icns "$iconset" -o "$app/Contents/Resources/AppIcon.icns"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key><string>MasryDictate</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>CFBundleIdentifier</key><string>com.michaelnagy.masry-dictate</string>
    <key>CFBundleName</key><string>Masry Dictate</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>0.1.0</string>
    <key>CFBundleVersion</key><string>1</string>
    <key>LSMinimumSystemVersion</key><string>14.0</string>
    <key>LSUIElement</key><true/>
    <key>NSMicrophoneUsageDescription</key><string>Records your voice while you hold the dictation hotkey.</string>
</dict>
</plist>
PLIST
codesign --force --options runtime --timestamp --entitlements MasryDictate.entitlements \
    --sign "${SIGN_IDENTITY:-Apple Development}" "$app"
echo "Built $app"
