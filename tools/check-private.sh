#!/usr/bin/env bash
# This repository is public. This check refuses a commit or a push that carries a private word or
# the wrong name. The hooks in .githooks call it (git config core.hooksPath .githooks).
#
#   check-private.sh staged            what is about to be committed: file names, contents, identity
#   check-private.sh message <file>    a commit message
#   check-private.sh push              every commit and tag that would go out (git's pre-push lines on stdin)
#   check-private.sh range <revs...>   the same for any commits, by hand: range main
#
# The private words are in a list OUTSIDE this repository, one on each line, # for a comment; capitals
# do not matter. A finding names the line of the list, never the word. No list: everything is refused.
set -uo pipefail
export LC_ALL=C

NAME=shopifygav222
EMAIL=shopifygav222@users.noreply.github.com

root=$(git rev-parse --show-toplevel) || exit 2
list=$(git config --get check.list || echo "$root/../ios-notes/forbidden.txt")
if [ ! -s "$list" ]; then
  echo "REFUSED: the list of private words is not there, so nothing can be checked." >&2
  exit 1
fi
tmp=$(mktemp -d) || exit 2
trap 'rm -rf "$tmp"' EXIT
# "N<tab>word" for the findings, and the bare words for one quick look at everything
tr -d '\r' < "$list" | awk '!/^[ \t]*(#|$)/ { sub(/^[ \t]+/, ""); sub(/[ \t]+$/, ""); print NR "\t" $0 }' > "$tmp/numbered"
cut -f2- "$tmp/numbered" > "$tmp/words"
if [ ! -s "$tmp/words" ]; then
  echo "REFUSED: the list of private words is empty." >&2
  exit 1
fi
# A finding is kept in a file: a variable set inside a pipe would be forgotten.
refuse() { echo "REFUSED: $1" >&2; : > "$tmp/bad"; }

hit() { grep -aiqFf "$tmp/words" "$1"; } # a private word in this file?
look() { # look <file> <where>: names each line of the list that is in it
  hit "$1" || return 0
  while IFS=$'\t' read -r n word; do
    if grep -aiqF -e "$word" "$1"; then refuse "line $n of the list matched in $2"; fi
  done < "$tmp/numbered"
}
shown() { # a file's name as it may be shown: a name that itself holds a private word is not repeated
  printf '%s' "$1" > "$tmp/name"
  if hit "$tmp/name"; then echo "a file whose name is private too"; else printf '%s' "$1"; fi
}
person() { # person <whose> <name> <email>
  [ "$2" = "$NAME" ] || refuse "$1: the name is not $NAME"
  [ "$3" = "$EMAIL" ] || refuse "$1: the email is not $EMAIL"
}

commits() { # every commit named by the revisions given, and every version of every file in them
  git log --format='%h%x09%an%x09%ae%x09%cn%x09%ce' "$@" > "$tmp/people" || { refuse "git could not list the commits"; return; }
  while IFS=$'\t' read -r c an ae cn ce; do
    person "author of commit $c" "$an" "$ae"
    person "committer of commit $c" "$cn" "$ce"
  done < "$tmp/people"
  # commits (messages, names), folders (file names) and files, all in one look; a file that a later
  # commit changed or removed is among them
  git -c core.quotepath=off rev-list --objects "$@" > "$tmp/objects"
  cut -d' ' -f1 "$tmp/objects" | git cat-file --batch > "$tmp/all" || { refuse "git could not read the commits"; return; }
  git -c core.quotepath=off log -m --name-only --format= "$@" > "$tmp/names"
  look "$tmp/names" "a file's name"
  hit "$tmp/all" || return 0
  # something is there: say where
  while read -r id path; do
    git cat-file -p "$id" > "$tmp/one"
    case "$(git cat-file -t "$id")" in
      commit) look "$tmp/one" "the message or the names of commit ${id:0:10}" ;;
      tree) look "$tmp/one" "a file's name" ;;
      *) look "$tmp/one" "$(shown "$path") (version ${id:0:10})" ;;
    esac
  done < "$tmp/objects"
}

case "${1:-}" in
  staged)
    for who in AUTHOR COMMITTER; do
      ident=$(git var "GIT_${who}_IDENT") || { refuse "no identity is set"; continue; }
      email=${ident#*<}
      person "this commit's $who" "${ident%% <*}" "${email%%>*}"
    done
    git -c core.quotepath=off diff --cached --name-only --diff-filter=d > "$tmp/names"
    look "$tmp/names" "a file's name"
    while IFS= read -r path; do
      git show ":$path" > "$tmp/one"
      look "$tmp/one" "$(shown "$path")"
    done < "$tmp/names"
    ;;
  message)
    look "$2" "the commit message"
    ;;
  push)
    cat > "$tmp/refs"
    look "$tmp/refs" "the name of a branch or a tag"
    while read -r _ id _ _; do
      case "$id" in *[!0]*) ;; *) continue ;; esac # a deletion sends nothing
      if [ "$(git cat-file -t "$id")" = tag ]; then
        git cat-file tag "$id" > "$tmp/tag"
        look "$tmp/tag" "a tag's message or names"
        tagger=$(sed -n '/^$/q;s/^tagger //p' "$tmp/tag")
        email=${tagger#*<}
        person "a tag's author" "${tagger%% <*}" "${email%%>*}"
      fi
      commits "$id" --not --remotes
    done < "$tmp/refs"
    ;;
  range)
    shift
    commits "$@"
    ;;
  *)
    echo "usage: check-private.sh staged | message <file> | push | range <revs...>" >&2
    exit 2
    ;;
esac
if [ -e "$tmp/bad" ]; then
  echo "Nothing went out. Mend it, then try again." >&2
  exit 1
fi
