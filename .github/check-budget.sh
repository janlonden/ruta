#!/bin/bash
# Usage: BUDGETS=<lines> .github/check-budget.sh <archive>...
#
# Checks each archive against its line in $BUDGETS, "<archive name> <archive MB> <unpacked MB>",
# and exits 1 when an archive or what it unpacks to is over its budget or has no line. The
# archive counts in bytes, and what it unpacks to counts with `du -sk`, as docs/performance.md
# measures the installed size. A MB is 1,024 KB of 1,024 bytes, the unit of `du -sk`. Every
# archive is checked before the script fails, so the log has the sizes of all of them.
set -u

failed=''
for archive in "$@"; do
    name=${archive##*/}
    budget=$(awk -v a="$name" '$1 == a { print $2, $3 }' <<<"$BUDGETS")
    if [ -z "$budget" ]; then
        echo "BUDGETS has no line for $name."
        failed="$failed $name"
        continue
    fi
    read -r archive_mb unpacked_mb <<<"$budget"
    unpacked=$(mktemp -d)
    tar -xf "$archive" -C "$unpacked" || exit 1
    bytes=$(wc -c <"$archive" | tr -d ' ')
    kb=$(du -sk "$unpacked"/* | awk '{ kb += $1 } END { print kb }')
    contents=$(cd "$unpacked" && echo *)
    rm -rf "$unpacked"
    echo "$name: $bytes bytes, budget $archive_mb MB ($((archive_mb * 1048576)) bytes)." \
        "$contents in it: $kb KB, budget $unpacked_mb MB ($((unpacked_mb * 1024)) KB)."
    [ "$bytes" -le $((archive_mb * 1048576)) ] && [ "$kb" -le $((unpacked_mb * 1024)) ] ||
        failed="$failed $name"
done
[ -z "$failed" ] || { echo "Over the budget or without one:$failed"; exit 1; }
