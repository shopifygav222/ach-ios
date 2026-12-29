#!/usr/bin/env bash
# Tries release.sh in a throwaway copy, with a pretended GitHub that fails when told to.
set -uo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
s=$(mktemp -d); trap 'rm -rf "$s"' EXIT
export FAKE="$s/github"; mkdir -p "$FAKE" "$s/bin"
git init -q --bare -b main "$s/remote.git"
git clone -q "$s/remote.git" "$s/repo" 2> /dev/null; cd "$s/repo" || exit 2
git config user.name x; git config user.email x@y.example; git config core.autocrlf false; git config core.hooksPath none
cp -r "$here/app" "$here/tools" .; git add -A; git commit -qm first; git push -q origin HEAD:main

cat > "$s/bin/gh" << 'G'
#!/usr/bin/env bash
at="$FAKE/$3"
case "$2" in
  delete) [ -d "$at" ] || { echo "release not found" >&2; exit 1; }; rm -r "$at" ;;
  create) [ ! -d "$at" ] || { echo "$3 already exists" >&2; exit 1; }; mkdir "$at"; cp "$4" "$at/app.ipa" ;;
esac
G
cat > "$s/bin/curl" << 'C'
#!/usr/bin/env bash
[ ! -e "$FAKE/no-download" ] || { echo "curl: 503" >&2; exit 22; }
while [ $# -gt 1 ]; do [ "$1" = --output ] && to=$2; shift; done
tag=${1%/*}; cp "$FAKE/${tag##*/}/app.ipa" "$to"
C
cat > "$s/remote.git/hooks/pre-receive" << 'P'
#!/usr/bin/env bash
[ ! -e "$FAKE/no-push" ]
P
chmod +x "$s/bin/"* "$s/remote.git/hooks/pre-receive"
export PATH="$s/bin:$PATH"

build() { # an .ipa with the next version in it, different every time, as a real build is
  python3 - $(tools/source.py next) << 'B'
import json, plistlib, sys, time, zipfile
app, info = json.load(open("app/app.json")), plistlib.load(open("app/Info.plist", "rb"))
info |= {"CFBundleDisplayName": app["name"], "CFBundleIdentifier": app["id"], "MinimumOSVersion": app["lowest_ios"],
         "CFBundleShortVersionString": sys.argv[1], "CFBundleVersion": sys.argv[2]}
with zipfile.ZipFile("../app.ipa", "w") as ipa:
    ipa.writestr("Payload/shell.app/Info.plist", plistlib.dumps(info))
    ipa.writestr("Payload/shell.app/shell", str(time.time_ns()))
B
}
fresh() { git fetch -q; git reset -q --hard origin/main; git clean -fdq; build; } # what a new run starts with
listed() { git fetch -q; git show origin/main:source.json 2> /dev/null | grep -c '"version"'; }
wrong=0
t() { # t <0 goes|1 stops> <versions in the public list after it> <what>
  local out r; out=$(tools/release.sh ../app.ipa 2>&1); r=$?; [ $r -ne 0 ] && r=1
  if [ "$r" = "$1" ] && [ "$(listed)" = "$2" ]; then echo "ok     $3"; else echo "WRONG  $3: $out"; wrong=1; fi
}
fresh; touch "$FAKE/no-download";  t 1 0 "the download fails: the list does not change"
rm "$FAKE/no-download"; fresh;     t 0 1 "started again: the same version goes out"
fresh; touch "$FAKE/no-push";      t 1 1 "the list cannot be pushed: it does not change"
rm "$FAKE/no-push"; fresh;         t 0 2 "started again: the same version goes out"
git reset -q --hard HEAD~2; build; t 1 2 "a run that began before the last release: stopped"
for v in 1 2; do # what is out is still what the list says
  git show origin/main:source.json > source.json
  python3 -c "
import hashlib, json, sys
listed = {v['version']: v['sha256'] for v in json.load(open('source.json'))['apps'][0]['versions']}
sys.exit(listed['0.1.$v'] != hashlib.sha256(open(sys.argv[1], 'rb').read()).hexdigest())" "$FAKE/v0.1.$v/app.ipa" \
    && echo "ok     0.1.$v is out, and it is the file in the list" || { echo "WRONG  0.1.$v"; wrong=1; }
done
[ $wrong = 0 ] && echo "a release can be started again after a failure"
exit $wrong
