<div align="center">

# EigindOS

**A fast, quiet Arch Linux desktop with COSMIC, installed offline in about a minute.**

[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue.svg)](LICENSE)
![Base: Arch Linux](https://img.shields.io/badge/base-Arch%20Linux-1793d1)
![Desktop: COSMIC](https://img.shields.io/badge/desktop-COSMIC-5fafff)
![Arch: x86__64](https://img.shields.io/badge/arch-x86__64-lightgrey)

</div>

![The EigindOS desktop: COSMIC with the Dettifoss wallpaper](docs/screenshots/desktop.png)

EigindOS is a distribution built on Arch Linux. It ships a graphical installer, the COSMIC desktop with sensible
defaults, a silent Plymouth boot, and the drivers a machine needs, picked for that machine at install time.
All packages install from the USB stick. Create a local account offline or connect to the internet and
[sign in with Eigind ID](#eigind-id-login-pilot) to use one password for the desktop and Eigind apps.

[Download EigindOS 2026.12.15 (build 8)](https://github.com/olibuijr/eigindos/releases/tag/v2026.12.15-2) · [Installation guide](#installing)

The distribution is called EigindOS, but **the Arch package repositories are not rebranded**: package names, mirrors
and keyrings are Arch's own, and an installed system updates with `pacman -Syu` from the normal Arch mirrors.
Branding lives only in EigindOS's own files and packages.

## Contents

- [Screenshots](#screenshots)
- [Features](#features)
- [Eigind ID login (pilot)](#eigind-id-login-pilot)
- [Hardware support](#hardware-support)
- [Installing](#installing)
- [Building from source](#building-from-source)
- [Repository layout](#repository-layout)
- [Testing](#testing)
- [Contributing](#contributing)
- [License](#license)

## Screenshots

Screenshots taken in a QEMU virtual machine installing the release ISO.

### Boot

| Boot menu (shown when a key is pressed during boot) | Splash | Login |
| :---: | :---: | :---: |
| ![Limine boot menu with the EigindOS entry](docs/screenshots/boot-menu.png) | ![Plymouth splash with the EigindOS logo](docs/screenshots/boot-splash.png) | ![COSMIC login screen with clock, user and Icelandic layout indicator](docs/screenshots/login.png) |

### Installer screens

The live USB boots straight into the installer. Four steps: language and keyboard, disk, account, and confirmation.
The installer then copies the system from the USB in about a minute.

| Welcome | Account |
| :---: | :---: |
| ![Installer welcome: language and keyboard](docs/screenshots/installer-welcome.png) | ![Installer account step with name, username, password and computer name](docs/screenshots/installer-account.png) |
| **Confirm** | **Installing** |
| ![Installer asks to confirm erasing the disk](docs/screenshots/installer-erase.png) | ![Install progress: the logo fills in as the system is copied](docs/screenshots/installer-progress.png) |

### First login and desktop

The first login shows a short keyboard shortcuts guide; after that, it is a clean COSMIC desktop with the dock pinned to
Firefox, Thunderbird, Files, Text Editor, Terminal, Eigind Launcher, COSMIC Store and Settings.

![First login: the keyboard shortcuts guide over the desktop](docs/screenshots/first-login.png)

### Eigind Launcher

Eigind Launcher is pinned in the dock and installs Eigind's desktop apps (Writer, Sheets, Slides, Photo, Vector, Layout
and more) with one click: it downloads the app, checks its size and SHA-256, and keeps it updated.

| Discover | Installing Eigind Writer |
| :---: | :---: |
| ![Eigind Launcher's Discover page with Eigind Writer featured](docs/screenshots/launcher-discover.png) | ![Eigind Writer downloading in Eigind Launcher](docs/screenshots/launcher-installing.png) |

Eigind Writer, installed from the launcher, editing a document:

![Eigind Writer with the Open Studio Handbook template open](docs/screenshots/writer.png)

## Features

- **Offline install.** The ISO carries a complete, signature-checked Arch package repository. Installing takes about a
  minute and downloads nothing.
- **Graphical installer** (Rust, `installer/gui`) with a keyboard-driven text installer as fallback
  (`installer/eigindos-install`). The disk picker refuses mounted, too-small or changed disks.
- **COSMIC desktop** with a branded greeter, Plymouth splash and Limine boot menu, a keyboard shortcuts guide on first
  login, Firefox, Thunderbird, and Flathub in COSMIC Store.
- **Eigind Launcher** installs and updates Eigind's own apps (Writer, Sheets, Slides, Photo and more) in one click.
- **Plain, predictable base:** UEFI and GPT, a 2 GiB ESP, a Btrfs root (`noatime,compress=zstd:1`), zram swap,
  NetworkManager, PipeWire with realtime scheduling (rtkit), and fstrim.
- **Performance tuning chosen by benchmark** (`bench/`), not by folklore.

## Eigind ID login (pilot)

On the graphical installer's **Account** screen, turn on **Sign in with Eigind ID**. Enter your existing
email address and password, check the suggested Linux username and enter a verification code if prompted.
The installer verifies your account online before you confirm erasing the disk.

On first boot, enter your Eigind ID password at the COSMIC login screen. Launcher signs in automatically.
Install Drive and Mail from Launcher and open them without another sign-in. Drive still lets you choose
which folder to sync.

- **Offline login** works indefinitely with the last password verified on this computer.
- **Password changes** through `passwd` require a connection. After changing your password elsewhere,
  sign in online with the new password on this computer. A disconnected computer can still accept the
  old password. The login keyring may ask for the previous password after a remote reset.
- **Automatic desktop login** is available only for standalone local accounts. Linked accounts require
  a public key for SSH.

The [pilot report](docs/eigind-id-pilot.md) covers VM testing and limitations. Password changes were
tested with simulated server responses. Linking an existing user in Settings is not available yet.

## Hardware support

All of Arch's `linux-firmware` is included, plus hardware video decoding (VA-API for Intel and AMD, the GStreamer VA
decoders) on every install. Some hardware gets extra packages, added only when the installer detects it:

| Hardware | Detected by | What gets installed |
| --- | --- | --- |
| NVIDIA GPUs, Turing (RTX 20 / GTX 16) and newer | PCI vendor `10de`, display class | `nvidia-open`, `nvidia-utils`, `libva-nvidia-driver` (Arch) |
| Intel Macs with the Apple T2 chip | PCI `106b:1801` | `eigindos-t2`: the `linux-t2` kernel, `t2fanrd` fan control, `tiny-dfr` Touch Bar, T2 audio profiles and Apple's Wi-Fi/Bluetooth firmware |

The live USB picks its kernel the same way: on UEFI it boots through GRUB, which reads the firmware's manufacturer and
starts `linux-t2` on Macs (so the internal keyboard and trackpad work in the installer) and Arch's `linux` everywhere else.

Older NVIDIA cards use the open-source nouveau driver. T2 packages come from the [t2linux](https://t2linux.org)
project's Arch repository.

## Installing

> [!WARNING]
> The installer **erases the whole selected drive**. It needs an unmounted drive of at least 16 GiB. Back up first.
> Disk encryption and dual boot are not supported yet.

You need a USB stick of at least 8 GB (it will be erased too) and a 64-bit PC or Intel Mac that boots in UEFI mode.
A local installation works offline. The optional Eigind ID sign-in needs an internet connection.

### 1. Download the ISO

Get the three `.iso.partN` files, `SHA256SUMS` and `SHA256SUMS.sig` from the
[latest release](https://github.com/olibuijr/eigindos/releases/latest). The ISO is split because GitHub limits each
file to 2 GiB. Put all five files in an empty folder. Join the parts in order and check the result.

- **Linux and macOS** (Terminal, in the download folder):

  ```sh
  cat eigindos-2026.12.15-2-x86_64.iso.part0 eigindos-2026.12.15-2-x86_64.iso.part1 eigindos-2026.12.15-2-x86_64.iso.part2 > eigindos.iso
  shasum -a 256 eigindos.iso        # or: sha256sum eigindos.iso
  ```

- **Windows** (Command Prompt, in the download folder):

  ```bat
  copy /b eigindos-2026.12.15-2-x86_64.iso.part0 + eigindos-2026.12.15-2-x86_64.iso.part1 + eigindos-2026.12.15-2-x86_64.iso.part2 eigindos.iso
  certutil -hashfile eigindos.iso SHA256
  ```

Compare the result with the `.iso` line in `SHA256SUMS`. The SHA-256 for **build 7** is
`2f61707b8b7fb8e77b402cb3fba6536f39dab39e3bd46531e45686554ff4a092`.
If the hashes differ, stop and download the parts again.

`SHA256SUMS` is signed with the EigindOS Build Key (`E51A 47B8 101A CD38 288A EF10 BF13 2E54 2C11 A10C`). With GnuPG:

```sh
curl -fsSLO https://eigindos.olibuijr.com/keys/eigindos.asc && gpg --import eigindos.asc
gpg --verify SHA256SUMS.sig SHA256SUMS
```

It must say "Good signature from EigindOS Build Key". More on https://eigindos.olibuijr.com/download/

### 2. Write it to a USB stick

Write the image to the whole stick, not to a partition and not as a copied file.

- **Any system:** [balenaEtcher](https://etcher.balena.io): *Flash from file*, pick `eigindos.iso`, pick the stick,
  *Flash*.
- **Windows:** [Rufus](https://rufus.ie): pick the stick and `eigindos.iso`, *Start*, and choose **Write in DD Image
  mode** when asked.
- **Linux:** find the stick with `lsblk` (for example `/dev/sdb`; **not** your system disk), then:

  ```sh
  sudo dd if=eigindos.iso of=/dev/sdX bs=4M oflag=direct conv=fsync status=progress
  ```

- **macOS:** find the stick with `diskutil list` (for example `/dev/disk4`), then:

  ```sh
  diskutil unmountDisk /dev/diskN
  sudo dd if=eigindos.iso of=/dev/rdiskN bs=4m
  ```

### 3. Boot from the stick

1. Plug the stick in and turn the computer on (or restart it).
2. Open the firmware's one-time boot menu and choose the USB stick, listed by brand or as *UEFI: USB …*. The key
   depends on the maker: <kbd>F12</kbd> (Lenovo, Dell, Acer), <kbd>F11</kbd> (MSI, ASRock), <kbd>F8</kbd> (ASUS),
   <kbd>F9</kbd> (HP) or <kbd>Esc</kbd>.
3. If the stick is not listed or will not start, enter the firmware setup (usually <kbd>F2</kbd> or <kbd>Del</kbd>),
   **turn off Secure Boot** (the ISO is not signed yet), make sure UEFI boot is enabled, save and try again.
4. **T2 Macs** (2018 to 2020 Intel models): start macOS Recovery (hold <kbd>⌘</kbd>+<kbd>R</kbd>), open
   *Utilities → Startup Security Utility*, choose **No Security** and **Allow booting from external media**. Then turn
   the Mac on holding <kbd>Option</kbd> and pick **EFI Boot**. The stick boots the Mac kernel by itself, so the
   keyboard and trackpad work in the installer.

The installer starts automatically. On images built from this checkout, the UEFI menu offers
**EigindOS installer (Safe graphics)** for four seconds. Press **G** or select it with the arrow keys
if the graphical installer lags. It keeps the full account setup, including Eigind ID, and tries
software composition and a lower supported display mode. It only changes the live session.

Press **F8** on any installer page to toggle the wallpaper without clearing the form. This is a
quick way to reduce drawing work without rebooting.

### 4. Run the installer

1. **Welcome:** choose the language and keyboard layout. Type in the test field to check the layout.
2. **Disk:** choose the drive to install to. Its size and what is on it now are shown.
3. **Account** creates the first administrator (`sudo`). Choose a local account or [Eigind ID](#eigind-id-login-pilot).
   Check your username and use *Change* to edit the suggested computer name. For a TV or kiosk, a local account
   can use **Log in automatically** at startup and after logout. To turn it off, run `sudo rm /etc/eigindos/autologin`.
4. **Erase this disk?** Check the drive once more, then **Erase and Install**.

Copying takes a few minutes. Keep the computer plugged in. When it is done, remove the USB stick and restart.

### 5. First start

Press any key during startup to see the boot menu. With Eigind ID, enter your password at the login screen.
A local account opens the desktop automatically on first boot. Later boots require your password unless
you enabled automatic login. A short keyboard shortcut guide appears when you first reach the desktop.

Updates come from Arch Linux: open a terminal and run `sudo pacman -Syu`.

### Unattended installs

`eigindos-install --answers FILE --events FILE` installs without prompts using the version 1 fields defined in
`installer/gui/src/core.rs`. Take `disk` and `disk_identity` from the same `eigindos-disks --json` result; the
identity expires on reboot, reattachment or partition changes. Keep the answers file private (it holds the password
hash). There is no dry-run mode.

## Building from source

You need an x86_64 Arch Linux host with about 10 GB free disk space and 4 GB free memory.

```sh
sudo pacman -S --needed archiso grub base-devel rustup git
rustup default stable
git clone https://github.com/olibuijr/eigindos.git && cd eigindos
```

1. **Build EigindOS's own packages** (each directory under `packages/` with a `PKGBUILD`):

   ```sh
   for d in packages/*/; do
     [ -f "$d/PKGBUILD" ] || continue
     (cd "$d" && makepkg -f --nodeps --noconfirm)
   done
   ```

   `bin/build-repo` uses exactly the version each `PKGBUILD` names and stops when one is not built.
   `ci/build-packages.sh` does the same build into `out/repo/` (it skips what the online repository already has).

2. **Fetch the T2 Mac packages** from t2linux (SHA256-checked against their repository database):
   `bin/fetch-t2`. Put `apple-bcm-firmware` and `t2bce_audio-alsa-ucm-conf` packages in `packages/apple-t2/`
   (see [its README](packages/apple-t2/README.md); Apple's firmware is not in this repository).
3. **Build the offline repository:** `VMDIR=/path/to/workdir bin/build-repo`. It downloads the package closure from
   Arch's core and extra repositories only, and fails on any package not signed by an Arch key.
4. **Build the graphical installer:** `cargo build --locked --release --manifest-path installer/gui/Cargo.toml`.
5. **Build the ISO:** `VMDIR=/path/to/workdir bin/build-iso`. The ISO lands in `out/` (about 3.8 GB, roughly 2 minutes).

For a limited rebuild of an existing trusted EigindOS image, run
`bin/remaster-installer previous.iso EXPECTED_SHA256 out/test.iso` on the build node.
It replaces the graphical installer, kiosk startup script, identity helper, login package and
UEFI menu, then verifies both boot entries and the live filesystem. Build the GUI and a single
`eigind-id-login` package first. This path preserves the base image's boot UUID, kernels, drivers
and other packages. Use the full build when those inputs or the installation backend change.

## Repository layout

| Path | What it is |
| --- | --- |
| `installer/eigindos-install` | Install backend and text installer: writes an archinstall configuration and runs it offline |
| `installer/gui/` | Graphical installer (Rust, libcosmic), localized in `i18n/` (English, Icelandic) |
| `installer/eigind-id.py` | Eigind ID verification, account enrollment and desktop sessions |
| `packages/eigind-id-login/` | PAM module and desktop startup entry |
| `installer/packages.txt` | Packages every installed system gets |
| `installer/repo-packages.txt` | Everything the offline repository carries, including hardware-specific packages |
| `installer/eigindos-bootmenu` | Rewrites the Limine menu into EigindOS's and applies hardware kernel choices |
| `packages/` | EigindOS's own packages; forks of Arch packages are named `<name>-eigindos` |
| `branding/` | Logo, wallpapers, os-release, issue, motd |
| `overlay/` | Files laid over archiso's `releng` profile for the live system |
| `bin/` | Build scripts (`build-repo`, `prepare-profile`, `build-iso`, `fetch-t2`) and dev VM helpers (`vm-*`) |
| `vm/` | QEMU dev VM launcher |
| `bench/` | Benchmark harness used to decide performance settings |
| `tests/` | Installer tests |

## Testing

```sh
python3 tests/test_disks.py
python3 tests/test_eigind_id.py
bash tests/test-progress.sh
bash tests/test-kiosk.sh
bash tests/test-grub.sh
bash bench/test-cyclictest.sh
cargo test --locked --manifest-path installer/gui/Cargo.toml
```

For an end-to-end test, boot the ISO in QEMU: `bin/vm-up --restart iso out/<iso>` installs it onto the VM disk like
real hardware (the VM scripts expect a `VMDIR` work directory; see `vm/run.sh`).

## Contributing

Contributions are welcome: bug reports, hardware reports, fixes and new hardware support. Read
[CONTRIBUTING.md](CONTRIBUTING.md) for how to set up, what to test and the few project rules.

## License

EigindOS is licensed under the [GNU General Public License v3.0](LICENSE). Packages built from other projects keep their
own licenses (see each `PKGBUILD`). Arch Linux, COSMIC and t2linux are the work of their respective projects;
EigindOS is not affiliated with them.
