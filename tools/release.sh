#!/usr/bin/env bash
# Publishes the .ipa and offers it to the phone:   release.sh <app.ipa>
#
# The list (source.json) goes out last, so no phone ever sees a version that it cannot fetch. If a step
# fails, what is left is at most a release that no list names. It is safe to start again: the next run
# makes the same version and clears that leftover away first.
set -euo pipefail
ipa=$1
top() { python3 -c "import json, sys; print(json.load(open('source.json'))['apps'][0]['versions'][0][sys.argv[1]])" "$1"; }

# With an old list, a version that is already out could be made again, and then cleared away.
if [ "$(git ls-remote origin refs/heads/main | cut -f1)" != "$(git rev-parse HEAD)" ]; then
  echo "REFUSED: main has changed since this run began. Start the release again." >&2
  exit 1
fi
tools/source.py add "$ipa" app/whats-new.txt # refuses a version that is not higher than all in the list
tools/source.py check "$ipa"
version=$(top version)

if gh release delete "v$version" --cleanup-tag --yes 2> /dev/null; then
  echo "cleared away what a failed run left of $version"
fi
gh release create "v$version" "$ipa" --target "$(git rev-parse HEAD)" --title "$version" --notes-file app/whats-new.txt

# The file as a phone gets it must be the one in the list.
again=$(mktemp -d)
curl --fail --silent --show-error --location --retry 5 --retry-all-errors --output "$again/app.ipa" "$(top downloadURL)"
tools/source.py check "$again/app.ipa"

git add source.json
git -c user.name=shopifygav222 -c user.email=shopifygav222@users.noreply.github.com \
  commit --quiet --message "Offer $version to the phone"
git push --quiet origin HEAD:main
echo "$version is out"
