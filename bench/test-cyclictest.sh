#!/usr/bin/env bash
# No root, VM, cyclictest or workloads required.
set -euo pipefail
cd "$(dirname "$0")"
parse() { bash suite.sh --parse-cyclictest; }
sample='# Histogram
  000000 002500 002500
000010 002450 002450
000100 000045 000045
000200 000004 000005
000300 000001 000000
# Total: 000005000 000005000
# Max Latencies: 00300 00200
# Histogram Overflows: 00000 00000'
expected='cyc_max_us=300
cyc_p50_us=0
cyc_p99_us=10
cyc_p999_us=100
cyc_p9999_us=200'
diff -u <(echo "$expected") <(parse <<<"$sample")
diff -u <(echo "$expected") <(sed '/Total/d' <<<"$sample" | parse)
for invalid in '' '000000 0' "${sample/000005000/42}" "${sample/002450/bad}" "${sample%0}1" "${sample/00300/00301}"; do
  if parse <<<"$invalid" >/dev/null 2>&1; then
    echo "accepted invalid histogram: $invalid" >&2
    exit 1
  fi
done
echo "cyclictest parser OK"
