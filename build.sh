#!/bin/sh
# Builds build/Masry Dictate.app. Signs with $SIGN_IDENTITY (default: your Apple Development certificate,
# which keeps macOS permissions across rebuilds); releases pass a Developer ID identity.
set -eu
cd "$(dirname "$0")"

./build_tinyasr.sh

# xcodebuild (not `swift build`) compiles MLX's Metal shaders; the flag allows mlx-swift-lm's tokenizer macro.
# Precise Metal math, as mlx-audio-swift requires for Cohere Transcribe 2 (Config/MLX.xcconfig in that repo).
xcodebuild -quiet -scheme MasryDictate -configuration Release -destination 'platform=macOS' \
    -derivedDataPath .build/xcode -skipMacroValidation ARCHS=arm64 \
    MTL_FAST_MATH=NO MTL_MATH_MODE=SAFE MTL_MATH_FP32_FUNCTIONS=PRECISE build
products=".build/xcode/Build/Products/Release"
app="build/Masry Dictate.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$products/MasryDictate" "$app/Contents/MacOS/"
cp -R "$products"/*.bundle "$app/Contents/Resources/"
cp .build/tinyasr/LICENSE "$app/Contents/Resources/tinyasr-LICENSE.txt"
# Swift 6.2 code links libswiftCompatibilitySpan, which macOS only ships from 26 on. Bundle the toolchain's
# back-deployment copy (as Xcode does for app targets) so macOS 14-15 can launch the app; the binary's
# /usr/lib/swift rpath still prefers the system copy where it exists.
span=$(find "$(dirname "$(xcrun --find swiftc)")/../lib" -path "*/macosx/libswiftCompatibilitySpan.dylib" | head -1)
mkdir -p "$app/Contents/Frameworks"
cp "$span" "$app/Contents/Frameworks/"
install_name_tool -add_rpath @executable_path/../Frameworks "$app/Contents/MacOS/MasryDictate" 2>/dev/null
codesign --force --options runtime --timestamp --sign "${SIGN_IDENTITY:-Apple Development}" \
    "$app/Contents/Frameworks/libswiftCompatibilitySpan.dylib"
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
    <key>CFBundleShortVersionString</key><string>0.3.0</string>
    <key>CFBundleVersion</key><string>3</string>
    <key>LSMinimumSystemVersion</key><string>14.0</string>
    <key>LSUIElement</key><true/>
    <key>NSMicrophoneUsageDescription</key><string>Records your voice while you hold the dictation hotkey.</string>
</dict>
</plist>
PLIST
codesign --force --options runtime --timestamp --entitlements MasryDictate.entitlements \
    --sign "${SIGN_IDENTITY:-Apple Development}" "$app"
echo "Built $app"
