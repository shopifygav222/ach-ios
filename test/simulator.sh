#!/usr/bin/env bash
# Runs the app on a simulated iPhone against the made-up server, and takes pictures.
#   simulator.sh <shell.app> <phone> <iOS> <folder for pictures>
# for example: simulator.sh out/shell.app "iPhone 16 Pro Max" 26.2 pictures
set -euo pipefail
app=$1 phone=$2 ios=$3 out=$4
here=$(cd "$(dirname "$0")" && pwd)
id=$(python3 -c "import json; print(json.load(open('$here/../app/app.json'))['id'])")
tmp=$(mktemp -d)
mkdir -p "$out"

# A certificate made for this run only, for "localhost", which the simulated phone is told to trust.
cat > "$tmp/openssl.cnf" << 'C'
[req]
distinguished_name = name
[name]
[authority]
basicConstraints = critical, CA:TRUE
[server]
subjectAltName = DNS:localhost
extendedKeyUsage = serverAuth
C
export OPENSSL_CONF="$tmp/openssl.cnf"
openssl req -x509 -extensions authority -newkey rsa:2048 -nodes -days 7 -subj "/CN=Test CA" \
  -keyout "$tmp/ca.key" -out "$tmp/ca.pem" 2> /dev/null
openssl req -new -newkey rsa:2048 -nodes -subj "/CN=localhost" -keyout "$tmp/key.pem" -out "$tmp/request.pem" 2> /dev/null
openssl x509 -req -in "$tmp/request.pem" -CA "$tmp/ca.pem" -CAkey "$tmp/ca.key" -set_serial 1 -days 7 \
  -extfile "$tmp/openssl.cnf" -extensions server -out "$tmp/cert.pem" 2> /dev/null

python3 "$here/server.py" 8443 "$tmp/cert.pem" "$tmp/key.pem" "$out/server.log" &
server=$!
udid=$(xcrun simctl create "check" "$phone" "com.apple.CoreSimulator.SimRuntime.iOS-${ios//./-}")
trap 'kill $server || true; xcrun simctl delete "$udid" || true' EXIT
echo "starting a simulated $phone with iOS $ios"
xcrun simctl boot "$udid"
xcrun simctl bootstatus "$udid" -b > /dev/null
xcrun simctl keychain "$udid" add-root-cert "$tmp/ca.pem"
xcrun simctl install "$udid" "$app"

picture() { xcrun simctl io "$udid" screenshot "$out/$1.png" 2> /dev/null && echo "picture: $1.png"; }
start() { xcrun simctl launch --terminate-running-process "$udid" "$id" "$@"; }
running() { xcrun simctl spawn "$udid" launchctl list | grep -F "UIKitApplication:$id"; }
until_true() { for _ in $(seq 60); do if "$@"; then return 0; fi; sleep 1; done; echo "BAD: gave up waiting for: $*"; return 1; }

seen() { [ "$(grep -cs '"/seen"' "$out/server.log")" = "$1" ]; }

echo "--- The page opens"
start -server https://localhost:8443/ # the very first start after the installation is slow
until_true seen 1 || { picture 0-failed; exit 1; }
xcrun simctl terminate "$udid" "$id"
sleep 2
xcrun simctl io "$udid" recordVideo --codec h264 --force "$out/start.mp4" 2> "$tmp/video" &
video=$!
until_true grep -q "Recording started" "$tmp/video"
sleep 1
start -server https://localhost:8443/
until_true seen 2
sleep 2
kill -INT $video && wait $video || true
picture 1-page
python3 - "$out/server.log" "$out/1-page.png" << 'P'
import json, struct, sys
facts = [json.loads(line) for line in open(sys.argv[1]) if '"/seen"' in line][-1]["facts"]
print(json.dumps(facts, indent=1))
screen = struct.unpack(">2I", open(sys.argv[2], "rb").read(24)[16:])
page = tuple(facts[side] * facts["pixels"] for side in ("width", "height"))
assert page == screen, f"the page is {page}, the screen {screen}: it is not full screen"
assert facts["top"] >= 20, "the page does not know where the clock is"
assert facts["dark"] and facts["secure"]
P

echo "--- A panic is kept, and the next start shows it"
start -server https://localhost:8443/ -panic
gone() { ! running > /dev/null; }
until_true gone
start -server https://localhost:8443/
sleep 3
running
picture 2-after-a-panic
data=$(xcrun simctl get_app_container "$udid" "$id" data)
tee "$out/crash.txt" < "$data/Library/crash.txt"
grep -q "asked to" "$out/crash.txt"

echo "--- The icon"
xcrun simctl terminate "$udid" "$id"
sleep 3
picture 3-home-screen
