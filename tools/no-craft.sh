#!/usr/bin/env bash
# Fails if the old brand letters appear anywhere outside the licence files (LICENSE*, NOTICE*).
#
#   bash tools/no-craft.sh              check the tracked files and file names of this git repository
#   bash tools/no-craft.sh --bin FILE…  check built binaries (ASCII and UTF-16 text); text that is also
#                                       in a LICENSE*/NOTICE* file here is allowed
#
# App repositories can copy this file unchanged to tools/no-craft.sh.
set -euo pipefail
export LC_ALL=C
word='cr''aft'
self="no-$word"   # allowed: this script's own name
# Also allowed: the full word "air…", which sits in Brotli's built-in RFC 7932 dictionary (JPEG XL pulls
# it into binaries, where dictionary words are run together). Any other hit fails.
allowed="air$word"

if [ "${1:-}" = "--bin" ]; then
  shift
  [ $# -gt 0 ] || { echo "no files given"; exit 2; }
  allow=$(mktemp)
  git ls-files -z -- ':(glob)**/LICENSE*' ':(glob)**/NOTICE*' 2>/dev/null | xargs -0 cat 2>/dev/null | tr -d '\r' >"$allow" || true
  bad=0
  for f in "$@"; do
    [ -r "$f" ] || { echo "cannot read $f"; exit 2; }
    # Dropping NUL bytes turns UTF-16 text into plain text, so one search covers both.
    hits=$(tr -d '\000' <"$f" | sed "s/$allowed//Ig" | { grep -a -i -o "[ -~]\{0,60\}$word[ -~]\{0,60\}" || true; } | sort -u)
    left=""
    while IFS= read -r line; do
      [ -z "$line" ] && continue
      grep -qF -- "$line" "$allow" || left+="$line"$'\n'
    done <<<"$hits"
    n=$(printf '%s' "$left" | grep -c . || true)
    echo "$f: $n distinct hits for '$word' outside the licence texts"
    if [ "$n" != 0 ]; then printf '%s' "$left" | head -n 200; bad=1; fi
  done
  rm -f "$allow"
  exit $bad
fi

cd "$(git rev-parse --show-toplevel)"
bad=0
names=$(git ls-files | grep -vx "tools/$self.sh" | grep -i "$word" || true)
if [ -n "$names" ]; then echo "File names with '$word':"; echo "$names"; bad=1; fi
body=$({ git grep -n -i "$word" -- . ':(exclude,glob)**/LICENSE*' ':(exclude,glob)**/NOTICE*' ":(exclude)tools/$self.sh" || true; } \
  | sed -e "s/$self\(\.sh\)\{0,1\}//g" -e "s/\b$allowed\b//Ig" \
  | { grep -i "^[^:]*:[0-9]*:.*$word\|^Binary file" || true; })
if [ -n "$body" ]; then
  echo "Text with '$word' ($(printf '%s\n' "$body" | wc -l) lines):"
  printf '%s\n' "$body" | head -n 200 | cut -c1-300
  bad=1
fi
# UTF-16 text inside binary assets (ICC profiles, fonts, ...), which the text search above cannot see.
# "c\0r\0a\0f\0t" occurs in both byte orders.
wide="(?<!a\x00i\x00r\x00)$(printf '%s' "$word" | sed 's/./&\\x00/g; s/\\x00$//')"
# Refuse to pass silently with a grep that cannot do this search.
printf 'c\0r\0a\0f\0t' | grep -q -a -i -P "$wide" || { echo "this grep cannot search UTF-16 text"; exit 2; }
packed=$(git ls-files -z -- . ':(exclude,glob)**/LICENSE*' ':(exclude,glob)**/NOTICE*' ":(exclude)tools/$self.sh" \
  | { xargs -0 -r grep -a -l -i -P "$wide" -- || true; })
if [ -n "$packed" ]; then echo "Files with '$word' as UTF-16 text:"; echo "$packed"; bad=1; fi
[ $bad = 0 ] && echo "OK: nothing outside the licence files."
exit $bad
