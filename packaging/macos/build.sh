#!/bin/sh
# Builds dist/glyphlens-macos.dmg for Apple silicon and Intel Macs.
set -eu
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
export MACOSX_DEPLOYMENT_TARGET=11.0
for t in aarch64-apple-darwin x86_64-apple-darwin; do
    rustup target add "$t"
    cargo build --release --locked --target "$t"
done
app=target/dmg/Glyphlens.app
rm -rf target/dmg && mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/licenses" dist
lipo -create -output "$app/Contents/MacOS/glyphlens" target/aarch64-apple-darwin/release/glyphlens target/x86_64-apple-darwin/release/glyphlens
cp packaging/glyphlens.icns LICENSE "$app/Contents/Resources/"
cp licenses/* "$app/Contents/Resources/licenses/"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Glyphlens</string>
<key>CFBundleDisplayName</key><string>Glyphlens</string>
<key>CFBundleIdentifier</key><string>com.meghbadonia.glyphlens</string>
<key>CFBundleExecutable</key><string>glyphlens</string>
<key>CFBundleIconFile</key><string>glyphlens</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>LSApplicationCategoryType</key><string>public.app-category.education</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSHumanReadableCopyright</key><string>Megh Badonia, MIT licence</string>
</dict></plist>
PLIST
# Signed without an Apple developer account, so macOS asks before the first launch.
codesign --force --sign - "$app"
codesign --verify --strict "$app"
ln -s /Applications target/dmg/Applications
rm -f dist/glyphlens-macos.dmg
hdiutil create -volname Glyphlens -srcfolder target/dmg -format UDZO -ov dist/glyphlens-macos.dmg
