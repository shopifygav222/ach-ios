#!/usr/bin/env bash
# Puts an older simulated iOS (15.0 to 15.5) on this Mac:   fetch_ios.sh 15.5
# Xcode's own command only knows newer ones. This takes Apple's own list of downloads, and does with
# the package what Xcode did: install it under the name of its version.
set -euo pipefail
version=$1 tmp=$(mktemp -d)
curl -fsSo "$tmp/list" https://devimages-cdn.apple.com/downloads/xcode/simulators/index2.dvtdownloadableindex
url=$(python3 - "$tmp/list" "$version" << 'P'
import plistlib, sys
for it in plistlib.load(open(sys.argv[1], "rb"))["downloadables"]:
    if it["name"] == f"iOS {sys.argv[2]} Simulator" and it["contentType"] == "package":
        print(it["source"])
P
)
echo "$url"
df -h / | tail -1
curl -fsSo "$tmp/image.dmg" "$url"
mkdir "$tmp/image"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$tmp/image" "$tmp/image.dmg"
pkgutil --check-signature "$tmp/image/"*.pkg | head -4
pkgutil --expand "$tmp/image/"*.pkg "$tmp/open"
hdiutil detach -quiet "$tmp/image"
rm "$tmp/image.dmg"
place="/Library/Developer/CoreSimulator/Profiles/Runtimes/iOS $version.simruntime"
sed -i '' "s|<pkg-info |<pkg-info install-location=\"$place\" |" "$tmp/open/PackageInfo"
pkgutil --flatten "$tmp/open" "$tmp/named.pkg"
rm -r "$tmp/open"
sudo installer -pkg "$tmp/named.pkg" -target /
rm -r "$tmp"
sudo pkill -9 com.apple.CoreSimulator.CoreSimulatorService || true
xcrun simctl list runtimes
xcrun simctl list runtimes | grep -q "iOS $version "
