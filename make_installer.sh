#!/bin/sh
# Builds build/Masry Dictate.dmg: drag the app onto Applications to install.
# The app still needs ~/venvs/mlx-audio and the models in ~/models on the Mac it runs on.
set -eu
cd "$(dirname "$0")"

./build.sh
app="build/Masry Dictate.app"
dmg="build/Masry Dictate.dmg"
staging=".build/dmg"
rw=".build/installer-rw.dmg"
rm -rf "$staging" "$rw" "$dmg"
mkdir -p "$staging"
cp -R "$app" "$staging/"
ln -s /Applications "$staging/Applications"
cp "$app/Contents/Resources/AppIcon.icns" "$staging/.VolumeIcon.icns"

hdiutil create -quiet -volname "Masry Dictate" -srcfolder "$staging" -fs HFS+ -format UDRW "$rw"
mount=$(hdiutil attach -nobrowse -noverify "$rw" | awk -F'\t' '/\/Volumes\// {print $NF}')
xcrun SetFile -a C "$mount"
hdiutil detach -quiet "$mount"
hdiutil convert -quiet "$rw" -format UDZO -o "$dmg"
rm -rf "$staging" "$rw"
codesign --force --timestamp --sign "${SIGN_IDENTITY:-Apple Development}" "$dmg"
echo "Built $dmg"
