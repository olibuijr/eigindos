# EigindOS developer portal: API contract (2026-12-15)

Service: eigindos-portal (Rust, ~/Projects/eigindos-portal), on akurai-ec2 behind nginx at
https://eigindos.olibuijr.com/api/ (proxied to 127.0.0.1:7520). Sign-in: Eigind ID
(https://auth.olibuijr.com, OIDC auth code + PKCE, its own client "eigindos-portal"), session cookie
eigindos_session (HttpOnly, Secure, SameSite=Lax). JSON in and out. Errors: {"error": "<sentence>"}.
State-changing requests need header X-Requested-With: eigindos (CSRF guard) besides the cookie.

Roles come from Eigind ID groups: eigindos-admins (admin), eigindos-developers (developer).

## Public
- POST /api/applications {name, email, company?, reason (20-2000 chars), website?, hp (honeypot, must be empty)}
  -> 201 {"status":"received"}. Rate limit 5/hour per IP and 1 open application per email. Never says
  whether an account exists.
- GET /api/session -> {"signed_in":false} or {"signed_in":true,"email","name","roles":["admin"|"developer"]}
- GET /api/login?return_to=/developers/ -> 302 to Eigind ID; GET /api/callback; POST /api/logout.

## Admin (eigindos-admins)
- GET /api/admin/applications?status=pending|approved|rejected -> [{id,name,email,company,reason,website,created_at,status,decided_by,decided_at,note}]
- POST /api/admin/applications/{id}/approve {note?} -> creates the Eigind ID user (Eigind ID admin API,
  invitation email so the person sets their own password; existing user: just add the group) and adds group
  eigindos-developers. POST .../reject {note}.
- GET /api/admin/developers; POST /api/admin/developers/{user_id}/revoke (removes group, revokes all keys).
- GET /api/admin/keys; POST /api/admin/keys/{fpr}/revoke.

## Developer (eigindos-developers)
- GET /api/keys -> [{fingerprint, algorithm, created_at, expires_at, uid, status: active|revoked|expired, added_at}]
- POST /api/keys {armored_public_key} -> validates: exactly one primary key, signing capable, ed25519 or
  RSA >= 3072, not expired, a user id whose email equals the account email; stores it. Max 5 active keys.
  Private keys are never accepted (reject anything with a secret key packet).
- DELETE /api/keys/{fpr} (revoke own key).
- POST /api/packages (multipart: package=<name>.pkg.tar.zst, signature=<same>.sig, max 512 MiB)
  -> verifies the detached signature against the developer's active keys and that .PKGINFO packager email is
  the developer's; stores it in the incoming queue -> 202 {id,pkgname,pkgver,status:"queued"}.
  Package names: the first developer who uploads a pkgname owns it; uploads of that name by anyone else are
  refused (409). Reserved names are refused (400): EigindOS's own packages (eigindos*, eigind-*,
  cosmic-greeter*, cosmic-osd*, the T2 packages) and core system packages (linux*, pacman*,
  archlinux-keyring, systemd*, glibc, filesystem, base, sudo, openssh, grub, limine, mkinitcpio*), plus the
  portal's reserved_names setting. provides, replaces and conflicts may not name a reserved name or a
  name another developer owns.
- GET /api/packages -> the developer's uploads [{id,file,pkgname,pkgver,status: queued|published|rejected,
  message,uploaded_at,published_at}].

## Testing repository (titan side)
The portal never holds a repository key. Titan pulls the incoming queue
(GET /api/internal/incoming, POST /api/internal/incoming/{id}/done {status,message}, bearer token
EIGINDOS_PORTAL_INTERNAL_TOKEN), re-signs each package with the EigindOS Testing Key and publishes
[eigindos-testing] at /repo/eigindos-testing/x86_64/. Each queue entry carries key_fingerprint and
signing_key (the armored public key of the developer key that signed it, null when that key is no longer
active); titan verifies the developer's .sig against exactly that key before it re-signs, and refuses
reserved package names again on its side.

Using [eigindos-testing] on a machine: install the testing key first, then add the section to
/etc/pacman.conf (after [eigindos], so a name in both comes from [eigindos]) and update:

    pacman -S eigindos-testing-keyring

    [eigindos-testing]
    SigLevel = Required
    Server = https://eigindos.olibuijr.com/repo/$repo/$arch

eigindos-keyring trusts only the EigindOS Build Key. The testing key is trusted only through
eigindos-testing-keyring, because pacman would accept a trusted testing key for [eigindos] too.
Removing eigindos-testing-keyring removes the testing key from pacman's keyring.

## Repository index for the site
publish writes /repo/eigindos/x86_64/packages.json (and the same for eigindos-testing):
[{name, version, description, arch, size, build_date, packager, filename, sha256}].
