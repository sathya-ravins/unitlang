#!/usr/bin/env bash
# Fails if docs, comments or code contain filler phrases from STANDARDS.md.
set -uo pipefail
pattern='\b(delve|delving|tapestry|testament to|pivotal|seamless(ly)?|robust|leverag(e|ing)|multifaceted|cutting-edge|game-?changer|unlock the power)\b|in today.s fast-paced|it.s important to note|let.s dive in|navigate the (complex )?landscape|in conclusion|comprehensive solution'
files=("$@")
[ ${#files[@]} -eq 0 ] && files=($(git ls-files '*.md' '*.py' '*.ts' '*.tsx' '*.js' '*.rs' 2>/dev/null))
files=($(printf '%s\n' "${files[@]}" | grep -v 'STANDARDS.md$'))
[ ${#files[@]} -eq 0 ] && exit 0
if grep -nEi "$pattern" "${files[@]}"; then
  echo "style-check: replace the phrases above with plain, specific wording." >&2
  exit 1
fi
