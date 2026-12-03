#!/bin/bash
# Usage: .github/annotate.sh <log of a failed cargo step>
#
# Prints a GitHub error annotation for each failed test in the log, with the test's name, the
# place of the panic and its message. With no failed test (a compile error or a lint), it prints
# one annotation with the log's last 30 lines. GitHub serves a job's log only to a signed-in
# user, while the annotations are public, so an agent can read why a run failed from
# api.github.com/repos/<repo>/check-runs/<job id>/annotations.
set -u
log=$1

# A message escapes %, carriage returns and newlines. A property also escapes : and , (the test
# names hold ::).
escape() { local s=${1//%/%25}; s=${s//$'\r'/}; printf '%s' "${s//$'\n'/%0A}"; }
property() { local s; s=$(escape "$1"); s=${s//:/%3A}; printf '%s' "${s//,/%2C}"; }

found=0
test='' place='' message='' collecting=0
flush() {
    [ -n "$test" ] && [ -n "$place" ] || return
    local file=${place%%:*} rest=${place#*:}
    printf '::error file=%s,line=%s,title=%s::%s\n' "$(property "$file")" "${rest%%:*}" \
        "$(property "$test")" "$(escape "$message")"
    found=$((found + 1))
}
while IFS= read -r line; do
    line=${line%$'\r'}
    if [[ $line =~ ^----\ (.+)\ stdout\ ----$ ]]; then
        flush
        test=${BASH_REMATCH[1]} place='' message='' collecting=0
    elif [ -n "$test" ] && [ -z "$place" ] && [[ $line =~ panicked\ at\ (.+):$ ]]; then
        place=${BASH_REMATCH[1]} collecting=1
    elif [ "$collecting" = 1 ]; then
        if [ -z "$line" ] || [[ $line == note:* ]] || [[ $line == failures:* ]]; then
            collecting=0
        elif [ "$(printf '%s' "$message" | grep -c '')" -lt 8 ]; then
            message+="${message:+$'\n'}$line"
        fi
    fi
done <"$log"
flush

if [ "$found" = 0 ]; then
    printf '::error title=Last lines of the log::%s\n' "$(escape "$(tail -n 30 "$log")")"
fi
