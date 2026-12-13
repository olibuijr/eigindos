#!/bin/bash
# EigindOS benchmark suite, one iteration, run as root inside the VM. Prints key=value lines.
set -u
export LC_ALL=C TIMEFORMAT=%R
# cyclictest pads bin labels with zeroes. Use numeric bins and count samples
# directly rather than depending on the spelling of the optional totals line.
parse_cyclictest() {
  awk '
    function fail(reason) {
      print "invalid cyclictest histogram: " reason > "/dev/stderr"
      bad = 1
      exit 1
    }
    $1 ~ /^[0-9]+$/ {
      bin = $1 + 0
      if (!threads) threads = NF - 1
      if (!threads || NF != threads + 1 || (rows && bin <= last)) fail("unexpected row")
      for (i = 2; i <= NF; i++) {
        if ($i !~ /^[0-9]+$/) fail("invalid count")
        counts[i-1] += $i
        total += $i
      }
      if (total > previous) {
        bins[++rows] = bin
        cumulative[rows] = total
        previous = total
      }
      last = bin
      next
    }
    /^#[[:space:]]*Total[[:space:]]*:/ {
      sub(/^#[[:space:]]*Total[[:space:]]*:/, "")
      if (NF != threads) fail("wrong number of totals")
      for (i = 1; i <= NF; i++)
        if ($i !~ /^[0-9]+$/ || $i + 0 != counts[i]) fail("inconsistent total")
    }
    /^#[[:space:]]*Max Latencies[[:space:]]*:/ {
      sub(/^#[[:space:]]*Max Latencies[[:space:]]*:/, "")
      if (NF != threads) fail("wrong number of maxima")
      maximum = 0
      for (i = 1; i <= NF; i++) {
        if ($i !~ /^[0-9]+$/) fail("invalid maximum")
        if ($i + 0 > maximum) maximum = $i + 0
      }
      has_max = 1
    }
    /^#[[:space:]]*Histogram Overflows[[:space:]]*:/ {
      sub(/^#[[:space:]]*Histogram Overflows[[:space:]]*:/, "")
      for (i = 1; i <= NF; i++)
        if ($i !~ /^0+$/) fail("overflow, increase -h")
    }
    END {
      if (bad) exit 1
      if (!total) fail("no samples")
      if (!has_max || maximum != bins[rows]) fail("missing or inconsistent maximum")
      print "cyc_max_us=" maximum
      split("50 99 999 9999", pct)
      r = 1
      for (i = 1; i <= 4; i++) {
        while (cumulative[r] * 10^length(pct[i]) < total * pct[i]) r++
        print "cyc_p" pct[i] "_us=" bins[r]
      }
    }'
}
if [[ ${1:-} == --parse-cyclictest ]]; then
  parse_cyclictest
  exit $?
fi

sync; echo 3 >/proc/sys/vm/drop_caches; sleep 2
read -r _ k _ <<<"$(systemd-analyze 2>/dev/null | grep -o 'in .*' )"
systemd-analyze | sed -n 's/.*+ \([0-9.]*\)s (kernel) + \([0-9.]*\)s (userspace).*/boot_kernel_s=\1\nboot_user_s=\2/p'
echo "kernel=$(uname -r)"
echo "sched_ext=$(cat /sys/kernel/sched_ext/root/ops 2>/dev/null || echo none)"
# CPU throughput
echo "sysbench_eps=$(sysbench cpu --threads=4 --time=10 run | awk '/events per second/{print $4}')"
echo "7z_mips=$(7z b 1 -mmt4 -md22 | awk '/^Tot:/{print $4}')"
# scheduler throughput
echo "hackbench_s=$(hackbench -g 10 -l 5000 2>&1 | awk '/^Time/{print $2}')"
# wakeup latency of a normal-priority task while the CPUs are oversubscribed 2x
stress-ng --cpu 8 --timeout 24s >/dev/null 2>&1 &
sleep 2
# Keep the original histogram for bench/run, including when parsing fails.
hist=/run/eigindos-cyclictest.txt
cyclictest -m -q --policy=other -t4 -a -i 1000 -D 20 -h 50000 >"$hist" || exit 1
wait
parse_cyclictest <"$hist" || exit 1
# memory pressure: 120% of RAM in 4 workers, with a scheduler job alongside
oom0=$(grep -c 'Out of memory' <(dmesg) || true); sin0=$(awk '/^pswpin/{print $2}' /proc/vmstat)
stress-ng --vm 4 --vm-bytes 120% --vm-keep --timeout 25s --metrics-brief >/tmp/vm.txt 2>&1 &
sleep 5
echo "hackbench_pressure_s=$( { time hackbench -g 4 -l 2000 >/dev/null; } 2>&1 | tail -1)"
wait
echo "vm_bogo_s=$(awk '/stress-ng: metrc.*vm /{print $9}' /tmp/vm.txt | head -1)"
echo "swapin_pages=$(( $(awk '/^pswpin/{print $2}' /proc/vmstat) - sin0 ))"
echo "oom_kills=$(( $(grep -c 'Out of memory' <(dmesg) || true) - oom0 ))"
# I/O (virtio; host-dominated)
cd /var/tmp
fio --name=rr --filename=fio.dat --size=1G --rw=randread --bs=4k --iodepth=32 --ioengine=io_uring --direct=1 --runtime=10 --time_based --output-format=terse --terse-version=3 2>/dev/null | awk -F';' '{print "fio_randread_iops="$8}'
fio --name=rw --filename=fio.dat --size=1G --rw=randwrite --bs=4k --iodepth=32 --ioengine=io_uring --direct=1 --runtime=10 --time_based --output-format=terse --terse-version=3 2>/dev/null | awk -F';' '{print "fio_randwrite_iops="$49}'
# writeback stall: a 2 GB buffered write, while reading uncached metadata
sync; echo 3 >/proc/sys/vm/drop_caches
dd if=/dev/zero of=big.dat bs=1M count=2048 status=none &
sleep 1
echo "stall_ls_s=$( { time ls -R /usr >/dev/null; } 2>&1 | tail -1)"
wait
echo "sync_s=$( { time sync; } 2>&1 | tail -1)"
rm -f big.dat fio.dat
