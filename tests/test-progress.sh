#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
source installer/eigindos-progress
phase() {
  LC_ALL=C gawk -v ph="$1" "$EIG_AWK" | cut -d' ' -f1
}
# Package hooks create system users long before the interactive account.
test "$(phase 3 <<<"Creating user 'polkitd'")" = 3
test "$(phase 7 <<<"Creating user olibuijr")" = 8
test "$(phase 8 <<<"Installing packages: ['base-devel', 'cosmic-session']")" = 9
test "$(phase 7 <<<"Installing packages: ['networkmanager']")" = 7
# A CR-delimited pacman record may straddle two renderer ticks.
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
EIG_EVENTS=$d/events
: > "$d/log"
eig_progress_run "$d/log" bash -c 'echo "Installing packages: cosmic-session"; printf "( 4/8) inst"; sleep .45; printf "alling app\r"; sleep .55'
grep -q "4 of 8" "$EIG_EVENTS"
echo "progress parser OK"
