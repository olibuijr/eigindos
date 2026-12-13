# Eigind ID login pilot

## Try the linked account

In the graphical installer, select **Sign in with Eigind ID**. Enter your email, confirm the proposed Linux username and enter your password. If prompted, enter your verification code. The installer needs connectivity for this option. It verifies the identity before asking permission to erase the selected disk. Leave the switch off to install a standalone local account offline.

The linked account is the machine's first administrator. Its UID and home stay local. The first boot stops at the COSMIC greeter. Sign in with the same password. Opening Launcher should show your identity without a browser prompt. Local sign-in has no expiry when disconnected. A password changed on another computer takes effect here after an online sign-in. Until then a disconnected computer can accept the previous password.

## What is in the image

- The live installer invokes `installer/eigind-id.py verify` over a private pipe. The helper uses fresh cookies, the existing first-party login and MFA forms, the Launcher's registered authorization code flow with PKCE and the issuer's userinfo endpoint. It revokes the temporary installer grant. The installer passes identity metadata and the salted local password verifier to the install step.
- The target package `eigind-id-login` supplies the PAM module, helper and XDG desktop startup entry. Enrollment links the UID to the issuer, subject and organization, configures PAM and requires a public key for SSH. Standalone installations skip enrollment.
- On a linked login PAM verifies the identity online, updates a changed local verifier, then continues through the normal Arch local authentication path. Only an unavailable network at the initial probe can select offline authentication. A certificate failure, wrong password or missing MFA cannot select it. The offline check has no clock dependency.
- After a successful online desktop authentication the helper stages a short-lived handoff under `/run/eigind-id` for that UID. The desktop service consumes it into Secret Service and uses allowlisted token exchange for Drive, Mail and Office. The user state file records managed clients without storing credentials. Explicitly cleared managed stores are skipped.
- For linked accounts, `passwd` submits the change online before updating the local verifier. A failed or interrupted change requires online reconciliation. A remote reset can leave the login keyring locked with the previous password. Keep disk and keyring recovery credentials independent.

## Before broader rollout

This is a VM pilot. The protocol depends on the current server's web forms and Launcher client registration. Dedicated device registration and revocation, existing-account linking from Settings, recovery UI and coordination with running apps remain separate work. Use a disposable test identity for those cases.

Build `packages/eigind-id-login` alongside the other OS packages before refreshing the offline repository. Run installer tests with `cargo test --locked` in `installer/gui` and `python tests/test_eigind_id.py` from the repository root.

## VM verification on 13 December 2026

The build node remastered the existing driver ISO with the new installer and updated offline repository, preserving the boot UUID. Both El Torito entries and the embedded filesystem checksum were verified. Extracted copies of the installer binary, identity helper, installation script, package list, repository database and login package matched the staged inputs. The ISO SHA-256 was checked again after transfer to the VM host.

The dev VM booted that ISO and installed to its sole virtual disk. Live Eigind ID verification succeeded before erase. The first boot required a password. The desktop service recorded all four managed clients before Launcher opened. Launcher displayed the verified account. Drive and Mail were installed from Launcher and started directly with its window closed. Drive reached folder selection with sign-in complete and Mail loaded the inbox. Drive sync was left off.

With the QEMU network link down and no IP route, the user logged out and logged back into a new desktop session with the same password. Reconnecting restored online access. Sudo authentication succeeded, the pending handoff file was empty and the account record was root-only. A further online login restored Launcher sign-in. The VM was left online at the greeter.

Ten installer tests and nine helper tests passed on the node. The password-change tests use simulated cloud responses. No live account password was changed and no device was revoked.

## Screen unlock and the next installer image

COSMIC runs its screen locker inside the user session. The locker calls PAM's
`login` service without root privileges. For a linked account, the PAM module
checks the local UID and connects to the root-owned `eigind-unlock.socket`.
The helper derives the account from the kernel's peer credentials. It accepts
only an authentication request for that UID and never stages a Launcher
handoff. The normal local password check still runs. This path requires the
`eigind-id-login` 0.1.0-2 package and its socket unit.

The 13 December test image was remastered from build 3 on a build node.
Both the default UEFI installer and **Safe graphics** booted in the VM. On
the account page, Tab moved focus and F8 switched the wallpaper without
losing text. The physical ThinkCentre delay remains unverified.

A fresh install from virtual USB reached the greeter with the new socket
active. Sign-in and an online screen unlock succeeded. With the VM network
link down, the locker rejected an incorrect password and accepted the last
verified password in the same session. After reconnection, Launcher showed
the linked account. All four managed clients were present. Before installing
the sync app, Writer opened both previous test documents from Eigind Drive
with their original text. Writer offered a substitute for the missing Aptos
font. These checks used the published apps. No live password was changed.
