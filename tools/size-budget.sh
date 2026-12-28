#!/usr/bin/env bash
# Usage: tools/size-budget.sh [section...]
# Fails when a built module is larger than its budget in tools/size-budget.txt, or isn't there. A line of that file is the check-all.sh section that has the module, the file and the budget in bytes. With no section it checks every line.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
sections=" ${*:-} "
checked=0
failed=0
# The last line counts without a newline too.
while read -r section file budget || [ -n "$section" ]; do
  case "$section" in '' | '#'*) continue ;; esac
  [ "$sections" = "  " ] || [[ "$sections" == *" $section "* ]] || continue
  checked=1
  # [ would only complain about anything else, and the file would pass. More digits than these overflow it.
  if ! [[ "$budget" =~ ^[0-9]{1,15}$ ]]; then
    echo "FAIL size: the budget of $file is not a number of bytes: '$budget'" >&2
    failed=1
  elif [ ! -f "$root/$file" ]; then
    echo "FAIL size: $file is missing" >&2
    failed=1
  elif size=$(($(wc -c <"$root/$file"))) && [ "$size" -gt "$budget" ]; then
    echo "FAIL size: $file is $size bytes, over its budget of $budget" >&2
    failed=1
  else
    echo "size: $file is $size bytes, of $budget"
  fi
done <"$root/tools/size-budget.txt"

if [ "$checked" = 0 ]; then
  echo "FAIL size: no budget for$sections" >&2
  exit 1
fi
exit "$failed"
