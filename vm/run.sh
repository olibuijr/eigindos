#!/bin/bash
# EigindOS dev VM on titan. The repository is shared read-only into the guest at /host (9p, tag "host"),
# so installer changes need no ISO build. VNC 192.168.1.12:5902 (password set by bin/vm-up), QMP at
# $D/qmp.sock, guest ssh at 127.0.0.1:2223 (bin/vm-ssh).
# Mode ($D/mode, set by bin/vm-up): "install" boots the stock Arch live system's kernel directly (no ISO boot
# menu) with a bootstrap script passed through fw_cfg (mounts /host, authorizes titan's key for ssh);
# "iso" boots the release ISO ($D/iso-path if present, else $D/eigindos.iso) from a virtual CD, like real hardware, without
# the 9p shares; "disk" boots the installed EigindOS from the virtual disk (Limine menu).
D=${VMDIR:-/mnt/akurai/home/olibuijr/vms/eigindos}
REPO=$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)
MODE=$(cat "$D/mode" 2>/dev/null || echo install)
args=(); boot=",bootindex=0"
shares=(-fsdev local,id=fs0,path=$REPO,security_model=none,readonly=on -device virtio-9p-pci,fsdev=fs0,mount_tag=host
  -fsdev local,id=fs1,path=$D/repo,security_model=none,readonly=on -device virtio-9p-pci,fsdev=fs1,mount_tag=repo)
if [[ $MODE == iso || $MODE == usb ]]; then
  ISO=$D/eigindos.iso; [[ -r $D/iso-path ]] && ISO=$(cat "$D/iso-path")
  [[ -r $ISO ]] || { echo "no ISO at $ISO (bin/build-iso, then bin/vm-up iso PATH)" >&2; exit 1; }
  boot=",bootindex=1"; shares=()  # the CD boots first; no host shares: the image must stand on its own
  if [[ $MODE == usb ]]; then
    # Disposable writes, as on a writable flash drive. Never attach a host device.
    [[ -f $ISO ]] || exit 1
    args+=(-drive "id=stick,if=none,format=raw,snapshot=on,file=$ISO" -device usb-storage,drive=stick,removable=on,bootindex=0)
  else
    args+=(-drive id=cd0,if=none,media=cdrom,readonly=on,file=$ISO -device ide-cd,drive=cd0,bootindex=0)
  fi
elif [[ $MODE == install ]]; then
  boot=""  # the fw_cfg kernel boots first
  L=$D/live/arch/boot/x86_64
  uuid=$(sed -n 's/.*archisosearchuuid=\([^ ]*\).*/\1/p' "$D"/live/loader/entries/01-archiso-linux.conf)
  args+=(-kernel "$L/vmlinuz-linux" -initrd "$L/initramfs-linux.img"
    -append "archisobasedir=arch archisosearchuuid=$uuid script=/sys/firmware/qemu_fw_cfg/by_name/opt/eigindos/bootstrap/raw quiet loglevel=3 systemd.show_status=false rd.systemd.show_status=false udev.log_level=3 rd.udev.log_level=3 vt.global_cursor_default=0 console=tty2 cow_spacesize=4G $(cat "$D/vmui" 2>/dev/null)"
    -fw_cfg name=opt/eigindos/bootstrap,file=$D/bootstrap.sh
    -drive id=cd0,if=none,media=cdrom,readonly=on,file=$D/archlinux-x86_64.iso -device ide-cd,drive=cd0)
fi
# 3D for the guest (virgl) rendered on titan's Intel iGPU, so COSMIC does not fall back to llvmpipe (that left
# damage artifacts). The preferred mode matches the mac laptop's logical screen; the VNC viewer may resize it.
# VMGL=0 falls back to the plain 2D adapter.
# guest screen mode: the mac viewer window's size (written by bin/vm-viewer), else 1920x1200
if [[ -z ${VMXRES:-} && -r $D/resolution ]]; then IFS=x read -r VMXRES VMYRES < "$D/resolution"; fi
RENDER=${VMRENDER:-$(for r in /sys/class/drm/renderD*; do [[ $(cat $r/device/vendor) == 0x8086 ]] && echo /dev/dri/${r##*/}; done | head -1)}
if [[ ${VMGL:-1} == 1 && -n $RENDER ]]; then
  GPU=(-device virtio-vga-gl,xres=${VMXRES:-1920},yres=${VMYRES:-1200})
  DISPLAYOPT=(-display egl-headless,rendernode=$RENDER)
else
  GPU=(-device virtio-vga,xres=${VMXRES:-1920},yres=${VMYRES:-1200}); DISPLAYOPT=(-display none)
fi
# no ACPI S3/S4: COSMIC suspends after 30 min idle, and the virgl display does not come back from S3 in QEMU
# (the guest resumes but the screen stays on the firmware image / "Display output is not active")
qemu=(qemu-system-x86_64 -name eigindos -machine q35,accel=kvm -enable-kvm -cpu host -smp 4 -m 4G \
  -global ICH9-LPC.disable_s3=1 -global ICH9-LPC.disable_s4=1 \
  -drive if=pflash,format=raw,readonly=on,file=/usr/share/edk2/x64/OVMF_CODE.4m.fd \
  -drive if=pflash,format=raw,file=$D/OVMF_VARS.fd \
  "${GPU[@]}" -device qemu-xhci -device usb-tablet -device usb-kbd \
  -drive id=disk0,if=none,file=$D/eigindos.qcow2,format=qcow2,discard=unmap,cache=writeback -device virtio-blk-pci,drive=disk0$boot \
  "${args[@]}" \
  "${shares[@]}" \
  -netdev user,id=net0,hostfwd=tcp:127.0.0.1:2223-:22 -device virtio-net-pci,netdev=net0 \
  "${DISPLAYOPT[@]}" -vnc 192.168.1.12:2,password=on -vnc 127.0.0.1:12,id=auto -qmp unix:$D/qmp.sock,server=on,wait=off)
if [[ $MODE == install || $MODE == iso || $MODE == usb ]]; then
  # the installer restarts the machine when it is done: QEMU exits (-no-reboot) and the VM comes back up
  # from the installed disk, as a real computer would once the install medium is removed
  "${qemu[@]}" -no-reboot || exit
  echo disk >"$D/mode"
  # the new QEMU forgets the VNC password and the viewer disconnects: set it again and reopen the viewer
  ( sleep 3
    printf '{"execute":"qmp_capabilities"}\n{"execute":"change-vnc-password","arguments":{"password":"eigindos"}}\n' |
      timeout 3 socat - UNIX-CONNECT:"$D/qmp.sock" >/dev/null
    "$REPO/bin/vm-viewer" >/dev/null 2>&1 ) &
  exec "$0"
fi
# Keep the installed guest awake: COSMIC suspends after 30 min idle, disable_s3 only removes S3 so the guest
# uses s2idle instead, and the display does not come back from that either. Nudge the pointer by one pixel every
# 10 minutes (left, then right) so the guest never counts as idle. VMAWAKE=0 turns it off, to test idle and suspend.
if [[ ${VMAWAKE:-1} == 1 ]]; then
  ( d=1; while sleep 600; do
      printf '{"execute":"qmp_capabilities"}\n{"execute":"input-send-event","arguments":{"events":[{"type":"rel","data":{"axis":"x","value":%d}}]}}\n' "$d" |
        timeout 3 socat - UNIX-CONNECT:"$D/qmp.sock" >/dev/null 2>&1
      d=$(( -d ))
    done ) &
fi
exec "${qemu[@]}"
