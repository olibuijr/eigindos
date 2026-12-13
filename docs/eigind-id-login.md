# Sign in to EigindOS with Eigind ID

Design proposal · 13 December 2026 · Offline login and build placement confirmed

See the [VM pilot](eigind-id-pilot.md) for implemented behavior, verification and remaining work.

## What the user sees

On a new computer, offer **Sign in with Eigind ID** and **Create a local account**. Keep the installer usable offline. Choosing Eigind ID defers account creation to a restricted setup screen on the installed system. Connect to Wi-Fi, enter the existing Eigind ID, complete any required second factor, confirm the proposed local username and enter COSMIC. Launcher shows the same account without opening a window. Open Drive or Mail straight from the dock and the app is already signed in. Drive can still ask which folders to sync.

On an installed computer, **Settings → Accounts → Link Eigind ID** keeps the current UID, home, files and privileges. Verify both the current local password and the online identity. Explain that the Eigind ID password will replace the local password. Provide a separate administrator-authorized **Add user with Eigind ID** action for a new home. An arbitrary cloud account must never be able to claim a configured machine.

## One password across computers

Eigind ID owns the password. Each linked computer keeps a separately salted, protected verifier for offline use. It learns the new password only when the person enters it on that computer. Never distribute a server hash, persist a recoverable password or queue an offline password change.

| Event | Expected result |
| --- | --- |
| Change in Settings or via `passwd` | Require a connection. Verify current credentials and required MFA. Have Eigind ID validate and commit first. Update this machine's verifier and unlock credentials, then renew SSO. Other devices follow the cloud-change path. |
| Change on the web or another device | At the next online login or unlock, accept the new password after full verification. Reject the old password. If a change is detected mid-session, pause affected cloud access and prompt once to verify the new password. Keep open documents intact. |
| Computer is offline | The last password verified on this computer works indefinitely, including after reboots. Local work and cached files remain available. A password changed elsewhere works here once verified online. |
| A device learns its password is stale | Persist that state, invalidate the old offline verifier and require online verification. Disconnecting must not re-enable it. |
| Wrong password, MFA failure, account lock, forced reset or device revocation | Respect the server result. Never retry that login against the cache. Persist lock and revocation decisions. Complete any forced change before issuing a session. |
| Cloud commits but local update fails or the reply is lost | Mark an update pending before submission. Reconcile against the server using an operation ID and credential version. Allow online repair with the current password. Never replay a saved password or roll back the cloud change. |

**Offline login has no time limit.** Store only a salted, slow password verifier protected by the OS. Rate-limit local attempts. Cloud tokens retain their own expiry and revocation rules. A disconnected computer cannot learn about a remote password reset, lock or device revocation and may continue accepting the previous password indefinitely. Check status on reconnect and enforce confirmed changes. Never treat a failed certificate check or explicit server rejection as a network outage.

## Integration work

### 1. Eigind ID and the OS authentication service

- Register a dedicated EigindOS client and a revocable device identity. Restrict the privileged service to account binding, password verification and changes, local verifier updates and a single-use session handoff. Keep network calls bounded. Exclude passwords, codes and tokens from logs, command arguments, installer answers and crash reports.
- Bind the local UID to the validated [OpenID Connect issuer and subject](https://openid.net/specs/openid-connect-core-1_0.html#ClaimStability). Store the chosen organization separately and check membership for each cloud session. An email change preserves the home. A name collision requires a different username or explicit dual-proof linking.
- Prototype a reviewed password proof protocol for a registered device. Evaluate [OPAQUE](https://www.rfc-editor.org/rfc/rfc9807.html) including how existing Argon2id accounts enroll and how all reset paths update or invalidate registration. This is an engineering checkpoint. Ordinary browser sign-in alone cannot establish that the password typed locally matches the account. Do not introduce the [OAuth password grant](https://www.rfc-editor.org/rfc/rfc9700.html#section-2.4).
- Use authorization code with PKCE for interactive authorization. Bind the password proof, device, account, fresh challenge and MFA result to the same transaction. Require fresh verification on enrollment and after resets. Test the MFA experience before the desktop starts. Use a separate device approval flow if the greeter cannot safely host authorization.
- Reuse the policy in `eigind-id/src/routes/account.rs` and `admin.rs`. Both password paths already bump `auth_version` and revoke refresh tokens. Add a device status check with explicit password-change, lock, account removal and device revocation outcomes. Keep password version distinct from general session invalidation. Serialize competing changes and make password, version and revocation updates atomic. Never authorize a local password update from a token or version alone.

### 2. Local account and recovery

- Extend `installer/gui` and `installer/eigindos-install`. Today archinstall gets a local password hash and a sudo user. For cloud setup provide a one-time, restricted provisioning path, with a durable completion marker and a local setup fallback. Resume safely after a power cut without creating duplicate accounts or reopening setup on an owned machine. Preserve the first owner's existing administrator role. Default subsequent accounts to standard users.
- Integrate with COSMIC greeter, greetd and PAM. Route linked users through the same policy on login, lock screen, console, sudo and password changes. Prevent a stale local password from succeeding via another PAM path. Keep ordinary local accounts independent. The installer enables sshd, so default linked users to key-only remote access and never issue desktop SSO from SSH or sudo.
- Disable first-login bypass and permanent autologin for linked accounts. Require explicit local authentication before handing a session to Launcher. Keep any disk encryption passphrase and recovery key independent.
- Update the login keyring during local changes using the old and new passwords. After a remote reset, [GNOME Keyring may still require the old password](https://wiki.gnome.org/Projects/GnomeKeyring/Pam). Offer to unlock it once or create a fresh keyring with explicit consent, preserving the old encrypted data. Never silently erase secrets. Include Secret Service and verify availability of `secret-tool` on the ISO.
- **Unlink** requires local authorization, a working standalone password and a check that an administrator remains accessible. Revoke this device's sessions, clear managed tokens and preserve the home. Document separate local administrator recovery for a lost or disabled cloud account. Revoking a device must not erase local files.

### 3. Launcher and applications

1. At desktop session start a per-user service redeems a short-lived, single-use handoff restricted to that UID and session. Use an allowlisted `eigindos → eigind-launcher` exchange. The OS credential stays outside the desktop. Start SSO independently of the Launcher window.
2. Reuse `eigind-launcher/src/account.rs` and `crates/eigind-signin` for separate Launcher → Drive, Mail and Office sessions. Confirm deployed client pairs, scopes and organization restrictions in Eigind ID. The repository default only includes Drive. Future apps register a client and an allowed exchange. Do not share the Launcher refresh token with apps.
3. Support direct launch, startup races and later installation via the shared sign-in library. Serialize renewal across processes. Store managed tokens in the unlocked user keyring and disable the library's file fallback for these credentials. If offline, resume SSO on reconnect after checking device status.
4. Fix the existing `provision()` shortcut that skips any nonempty token store. Record which sessions belong to this device, account and organization. Replace stale managed sessions after successful reauthentication, including in running apps. Preserve unrelated accounts. Track the device across refresh rotation and exchanges so remote device revocation covers all descendants. Define the maximum remaining access-token lifetime.
5. Preserve explicit sign-outs, app revocations and Mail's `eigind_removed` preference. Offer **Use Eigind ID again** to opt back in. Signing out of Launcher pauses automatic app provisioning. OS logout ends the session service and clears in-memory material. Never grant additional tenant permissions through SSO.

## Delivery and acceptance

**All builds run on build nodes only.** Use Eigind Build for applications and server crates. For now, run EigindOS package, installer and ISO builds directly on a node outside Eigind Build. Consume the approved Launcher artifact during packaging. If no node is available, wait. Never build on Titan or mac. Use Titan only to run the test VM and display its output on mac workspace 3.

| Milestone | Required demonstration |
| --- | --- |
| 1. Authentication prototype on a disposable VM and test IdP | Enroll an existing account with MFA. Prove matching passwords, wrong-password rejection, forced reset, migration and recovery after a lost response. Review the protocol before deploying. |
| 2. Existing local user pilot | Link and unlink without changing UID or files. Change the password from each side on two machines. Verify offline login after simulated periods of 8 days and 1 year, including reboots and expired app tokens. Test remote reset and revocation on reconnect, keyring recovery, console, unlock, sudo and SSH. Retain a recovery administrator. |
| 3. Desktop SSO | Cold boot and open Mail and Drive before opening Launcher. Repeat after a reset, with a locked keyring, after an offline boot and after installing an app later. Confirm removed accounts stay removed and revoking one computer leaves the other signed in. |
| 4. New installations | Test online setup, Wi-Fi failure, offline local install, cancellation, interrupted account creation, name collisions and adding a second user. Verify no account or token leaks between users. Confirm existing local and kiosk installs are unchanged. |

Before rollout, test recovery for the sole administrator. Keep enrollment optional and behind a feature flag until the recovery tests pass. Rollback must preserve authentication for already linked users until they unlink safely.
