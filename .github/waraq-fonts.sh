#!/usr/bin/env bash
# Adds IBM Plex Sans Arabic (assets/waraq-fonts) to a fonts checkout used as WARAQ_FONTS_DIR.
set -euo pipefail
dest="$1/fonts/ibm-plex-sans-arabic"
src="assets/waraq-fonts/ibm-plex-sans-arabic"
mkdir -p "$dest"
cp "$src"/*.ttf "$src/OFL.txt" "$dest/"
source="https://github.com/google/fonts/tree/main/ofl/ibmplexsansarabic"
for row in "Regular IBMPlexSansArabic-400.ttf" "Bold IBMPlexSansArabic-700.ttf"; do
  read -r style file <<<"$row"
  sha="$(sha256sum "$dest/$file" | cut -d' ' -f1)"
  echo "IBM Plex Sans Arabic | $style | fonts/ibm-plex-sans-arabic/$file | Arab | OFL-1.1 | fonts/ibm-plex-sans-arabic/OFL.txt | $sha | $source" >>"$1/fonts/manifest.txt"
done
