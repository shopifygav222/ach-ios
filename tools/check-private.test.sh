#!/usr/bin/env bash
# Tries check-private.sh and the hooks in a throwaway repository, with a made-up list.
here=$(cd "$(dirname "$0")/.." && pwd)
s=$(mktemp -d); trap 'rm -rf "$s"' EXIT
mkdir -p "$s/repo/tools" "$s/ios-notes"; cd "$s/repo" || exit 2
git init -q -b main; git init -q --bare "$s/remote.git"; git remote add origin "$s/remote.git"
git config user.name shopifygav222; git config user.email shopifygav222@users.noreply.github.com
git config core.autocrlf false; git config core.hooksPath .githooks
cp -r "$here/.githooks" .; cp "$here/tools/check-private.sh" tools/
printf '# made up\nZebraCorp\nplum.example\r\nblue lagoon\n' > "$s/ios-notes/forbidden.txt"
wrong=0
t() { # t <0 goes|1 refused> <what> <command...>
  local want=$1 what=$2 out r; shift 2
  out=$("$@" 2>&1); r=$?; [ $r -ne 0 ] && r=1
  if [ "$r" = "$want" ]; then echo "ok     $what"; else echo "WRONG  $what"; wrong=1; fi
  if [ "$want" = 1 ] && ! grep -q REFUSED <<< "$out"; then echo "WRONG  ... refused by something else: $out"; wrong=1; fi
  if grep -iqE 'zebracorp|plum\.example|blue lagoon' <<< "$out"; then echo "WRONG  ... and a private word was printed"; wrong=1; fi
}
git add -A;                                   t 0 "a clean commit" git commit -qm first
echo "hello zebraCORP" > a.txt; git add .;    t 1 "a word in a file, other capitals" git commit -qm x; git reset -q --hard
echo ok > "blue lagoon.txt"; git add .;       t 1 "a word in a file's name" git commit -qm x; git reset -q --hard
echo ok > b.txt; git add .;                   t 1 "a word in the message" git commit -qm "see PLUM.example"
                                              t 1 "another email" git -c user.email=me@home.example commit -qm ok
                                              t 1 "another author" git commit -qm ok --author="Some One <s@o.example>"
                                              t 0 "clean again" git commit -qm ok
printf '\0\1zebracorp\2' > c.bin; git add .;  t 1 "a word in a binary file" git commit -qm x
git commit -q --no-verify -m sneaked; git rm -q c.bin; git commit -qm removed
                                              t 1 "push: an older commit still carries a word" git push -q origin main
git reset -q --hard HEAD~2; git -c user.name=Old -c user.email=o@n.example commit -q --no-verify --allow-empty -m other
                                              t 1 "push: a commit by another name" git push -q origin main
git reset -q --hard HEAD~1; git commit -q --no-verify --allow-empty -m "for ZEBRAcorp"
                                              t 1 "push: a word in an older message" git push -q origin main
git reset -q --hard HEAD~1;                   t 0 "push: clean" git push -q origin main
git tag -a v1 -m "for zebracorp";             t 1 "push: a word in a tag's message" git push -q origin v1
git -c user.email=o@n.example tag -fa v1 -m one > /dev/null; t 1 "push: a tag with another email" git push -q origin v1
git tag -fa v1 -m one > /dev/null;            t 0 "push: a clean tag" git push -q origin v1
git branch zebracorp-fix;                     t 1 "push: a word in a branch's name" git push -q origin zebracorp-fix
echo c > c.txt; git add .
printf '# nothing\n' > "$s/ios-notes/forbidden.txt"; t 1 "an empty list" git commit -qm c
rm "$s/ios-notes/forbidden.txt";              t 1 "no list" git commit -qm c
[ $wrong = 0 ] && echo "the check works"
exit $wrong
