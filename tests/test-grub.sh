#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
for file in grub.cfg loopback.cfg; do
    config="$dir/$file"
    cp "${1:-/usr/share/archiso/configs/releng/grub}/$file" "$config"
    bin/installer-grub "$config"
    cp "$config" "$config.once"
    bin/installer-grub "$config"
    cmp "$config.once" "$config"
    ! grep -q 'serial --unit' "$config" || exit 1
    grep -qx 'timeout_style=menu' "$config"
    grep -qx 'timeout=4' "$config"
    grep -q "id 'archlinux-accessibility'" "$config"
    [[ $(grep -c 'vmui=safe' "$config") == 1 ]]
    diff <(grep -m1 -E '^[[:space:]]+linux ' "$config") <(sed -n '/vmui=safe/{s/ vmui=safe//;p;}' "$config")
    grub-script-check "$config"
done
