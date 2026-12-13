# EigindOS

Eigind's Arch Linux based distro. The distro is called EigindOS; the Arch package repositories are not rebranded.

## Layout

- `installer/eigindos-install`: shared backend and fallback text installer. The graphical installer lives in `installer/gui`. UEFI/GPT, 2 GiB ESP at /boot, Btrfs root, Limine, COSMIC and NetworkManager.
- `installer/packages.txt`: packages pacstrap installs.
- `branding/`: logo, os-release, issue, motd (applied to the live ISO and installed systems).
- `overlay/`: files laid over the stock archiso `releng` profile (autostart in `.zlogin`, extra live packages).
- `bin/prepare-profile`, `bin/build-iso`: build the ISO into `out/` (needs archiso and sudo; heavy, one heavy job at a time on titan).

## Installation

The installer erases the entire selected drive. It requires a writable, unmounted drive of at least 16 GiB. Back up the drive before installing. Disk encryption and dual boot are unsupported.

The GUI selects the timezone from language and keyboard. The text interface offers an explicit timezone picker. Atlantic/Reykjavik selects a 24-hour COSMIC clock by default. Eigind Launcher is installed offline and pinned immediately left of COSMIC Store.

For unattended installation, use `eigindos-install --answers FILE --events FILE` with the version 1 fields in `installer/gui/src/core.rs`. Supply both `disk` and `disk_identity` from the same `eigindos-disks --json` result. The identity expires on reboot, reattachment or partition changes. Keep the answers file private. There is no dry-run mode.

## Building and testing

Build each local package with `makepkg` in its directory under `packages/` before running `bin/build-repo`. The Launcher package checks the published archive digest and seeds a per-user executable on first launch for self-updates. Build the GUI with `cargo build --locked --release` in `installer/gui`, then run `bin/build-iso`.

Run `python3 tests/test_disks.py`, `bash tests/test-progress.sh`, `bash bench/test-cyclictest.sh` and `cargo test --locked --manifest-path installer/gui/Cargo.toml`. For an end-to-end VM test, use `bin/vm-up usb PATH` with a regular raw image containing the ISO. The VM boots the image as writable USB storage with disposable writes. The installation target is the VM disk.
