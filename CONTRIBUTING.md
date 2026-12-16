# Contributing to EigindOS

Thanks for helping. This guide covers reporting problems, setting up, making changes, and getting them merged.

## Reporting a bug or hardware problem

Open an issue with:

- What you did, what you expected, and what happened.
- The ISO date (the file name, for example `eigindos-2026.12.13-x86_64.iso`).
- For hardware problems, the output of these commands (on the installed system, or the live USB):

  ```sh
  cat /sys/class/dmi/id/sys_vendor /sys/class/dmi/id/product_name
  lspci -nnk
  lsusb
  journalctl -b -p 4 --no-pager | tail -100
  ```

- For install failures, `/var/log/eigindos-install.log` from the live system (or from the target after a successful
  install).

Never paste passwords, answers files or other secrets into an issue.

## Development setup

Follow [Building from source](README.md#building-from-source). Builds are heavy: run one at a time, and give the VM at
least 5 GB of free memory.

The fastest loop for a package change is to install it into a running test system instead of rebuilding the ISO:

```sh
sudo pacman -U --noconfirm --ask=4 /var/tmp/<package>.pkg.tar.zst && sudo reboot
```

Rebuild the ISO and reinstall only when the installer itself changes.

## Making a change

1. Fork the repository and create a branch from `main` (`fix/greeter-layout`, `feat/hw-framework-laptop`).
2. Keep each pull request to one topic.
3. Run the tests (see [Testing](README.md#testing)) and, for installer or ISO changes, an install in the VM.
4. Write commit messages in the imperative (`Add Framework 13 audio quirk`), with a body explaining why.
5. Open a pull request describing what changed, how you tested it, and on what hardware.

## Project rules

- **Do not rebrand Arch's repositories.** Package names, mirrors, repository names and keyrings stay Arch's.
  Branding belongs in EigindOS's own files and packages.
- **Forks of Arch packages** live in `packages/<name>/`, start from Arch's packaging repository, are renamed
  `<name>-eigindos` with `provides=(<name>=<version>)` and `conflicts=(<name>)`, and keep Arch's sources, patches and
  checksums untouched; our patches come after them.
- **The offline repository is Arch-signed only.** `bin/build-repo` rejects anything not signed by an Arch key. The only
  exceptions are the packages in the ISO's `[eigindos]`: for every `packages/*/PKGBUILD` exactly the version it names,
  built from this checkout (`bin/build-repo` fails when one is missing), plus the prebuilt T2 packages fetched by
  `bin/fetch-t2` with SHA256 checks. Installed systems use the online `[eigindos]`, signed with the EigindOS Build Key.
- **Hardware-specific packages are installed only when the hardware is detected** (`pci_has` in
  `installer/eigindos-install`). Add new hardware there and to `installer/repo-packages.txt`, and document it in the
  README's hardware table.
- **Performance changes need numbers.** Run `bench/run CONFIG` (5 rebooted iterations) before and after, and include the
  medians and standard deviations in the pull request.
- **Shell scripts** use `set -euo pipefail` (or `set -eu` for POSIX `sh`) and must pass `bash -n`; run `shellcheck`
  where you can.
- **Rust** code is formatted with `cargo fmt` and must pass `cargo test --locked`.
- **User-facing text** in the graphical installer goes through `installer/gui/i18n/`; add both English and Icelandic.

## Licensing of contributions

By contributing you agree that your contribution is licensed under the project's
[GPL-3.0 license](LICENSE). Do not add files you have no right to distribute.
