#!/usr/bin/env bash
# Exercise live-start against stub executables, without a real VT, compositor or disk.
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export XDG_RUNTIME_DIR="$tmp/runtime"
mkdir -p "$tmp/bin" "$tmp/run"
export PATH="$tmp/bin:$PATH" FIXTURE="$tmp"
unset EIG_LIVE_GRAPHICS WLR_RENDERER WLR_DRM_NO_ATOMIC

sed -e 's|^GUI=.*|GUI="$FIXTURE/bin/gui"|' \
    -e 's|^RUN=.*|RUN="$FIXTURE/run"|' \
    -e 's|/proc/cmdline|"$FIXTURE/cmdline"|g' \
    overlay/airootfs/usr/local/bin/eigindos-live-start >"$tmp/entry"
printf '#!/bin/sh\necho /dev/tty1\n' >"$tmp/bin/tty"
printf '#!/bin/sh\necho 24 80\n' >"$tmp/bin/stty"
printf '#!/bin/sh\nexit 0\n' >"$tmp/bin/setfont"
printf '#!/bin/sh\necho tui >>"$FIXTURE/log"\n' >"$tmp/bin/eigindos-install"
printf '#!/bin/sh\nexit 1\n' >"$tmp/bin/gui"
cat >"$tmp/bin/sway" <<'STUB'
#!/usr/bin/env bash
set -eu
echo "$EIG_LIVE_GRAPHICS ${WLR_RENDERER:-default} ${WLR_DRM_NO_ATOMIC:-default}" >>"$FIXTURE/log"
grep -q "touch $FIXTURE/run/gui-started" "$2" || exit 1
if [[ $FAIL == compositor && ${WLR_RENDERER:-} == pixman ]]; then exit 1; fi
touch "$FIXTURE/run/gui-started"
if [[ $FAIL == gui ]]; then exit 1; fi
echo '{"type":"done"}' >"$FIXTURE/run/events.jsonl"
STUB
chmod +x "$tmp/bin/"*

check() {
    rm -f "$tmp/run/events.jsonl"
    : >"$tmp/log"
    echo "$1" >"$tmp/cmdline"
    FAIL=$2 bash "$tmp/entry" >"$tmp/console"
    diff -u <(echo "$3") "$tmp/log"
}
check quiet ok "auto default default"
check vmui=tui ok "tui"
check vmui=safe ok "safe pixman 1"
check vmui=safe compositor $'safe pixman 1\nsafe default default'
# Never launch the account workflow again after a GUI failure.
check vmui=safe gui $'safe pixman 1\ntui'
echo "Live installer kiosk tests passed"
