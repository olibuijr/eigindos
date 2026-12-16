#!/usr/bin/env bash
# Publish the EigindOS testing repository from the developer portal's incoming queue. Runs on titan.
#
#   ci/publish-testing.sh             pull the queue, re-sign, update the repository, upload, report
#   ci/publish-testing.sh --dry-run   only list what is in the queue
#
# What it does:
#   1. GET /internal/incoming on the portal (bearer token), download each package and its
#      developer signature, and check the SHA-256 the portal recorded, the developer's signature
#      (gpgv against the public key the queue entry carries, which must be the key_fingerprint the
#      portal recorded; checked in a keyring of its own, never the signing keyring), and that the
#      package name and its provides, replaces and conflicts are not reserved for EigindOS (the same
#      list as the portal's RESERVED_NAMES, a second line of defence). A package that fails a check
#      is reported to the portal as rejected and left out.
#   2. Copy the good packages into the local repository, sign each with the EigindOS Testing Key,
#      and add them with repo-add --sign (the database is signed too).
#   3. Write packages.json next to the database.
#   4. rsync to akurai-ec2 (the remote directory must exist): packages first, then the database and packages.json, then a final pass
#      with --delete that removes files the repository no longer has.
#   5. Only after the upload worked, report every published package to the portal. When anything
#      before that fails, nothing is reported and the packages stay queued for the next run.
#
# The portal never holds a repository key; the key stays in the GNUPGHOME below. It must be usable
# without a passphrase prompt (an unprotected key, or gpg-agent with the passphrase cached), because
# this script runs without a terminal.
#
# Settings (environment):
#   EIGINDOS_PORTAL_URL             default https://eigindos.olibuijr.com/api
#   EIGINDOS_PORTAL_INTERNAL_TOKEN  the bearer token, or put it in
#   EIGINDOS_PORTAL_TOKEN_FILE      default $HOME/.config/eigindos-signing/portal-token
#   EIGINDOS_REPO_DIR               default $HOME/.local/share/eigindos-repo/eigindos-testing/x86_64
#   EIGINDOS_REPO_REMOTE            default akurai-ec2:/var/www/eigindos/repo/eigindos-testing/x86_64/
#   EIGINDOS_RESERVED_NAMES         more reserved package names (space separated; a trailing * matches
#                                   every name with that start), like reserved_names in the portal
set -eEuo pipefail

export GNUPGHOME="$HOME/.config/eigindos-signing/gnupg"
KEY=2FE6D9AFBD460FFBA63CDA439A08540123AFB07E
REPO_NAME=eigindos-testing
PORTAL_URL=${EIGINDOS_PORTAL_URL:-https://eigindos.olibuijr.com/api}
PORTAL_URL=${PORTAL_URL%/}
TOKEN_FILE=${EIGINDOS_PORTAL_TOKEN_FILE:-$HOME/.config/eigindos-signing/portal-token}
REPO_DIR=${EIGINDOS_REPO_DIR:-$HOME/.local/share/eigindos-repo/eigindos-testing/x86_64}
REMOTE=${EIGINDOS_REPO_REMOTE:-akurai-ec2:/var/www/eigindos/repo/eigindos-testing/x86_64/}
DB="$REPO_DIR/$REPO_NAME.db.tar.zst"
DRY_RUN=0
[[ "${1:-}" == "--dry-run" ]] && DRY_RUN=1

log() { printf '%s %s\n' "$(date -u +%H:%M:%S)" "$*" >&2; }
die() { log "error: $*"; exit 1; }

for tool in curl python3 gpg gpgv repo-add rsync sha256sum bsdtar flock awk; do
  command -v "$tool" >/dev/null || die "$tool is not installed"
done

TOKEN=${EIGINDOS_PORTAL_INTERNAL_TOKEN:-}
if [[ -z "$TOKEN" ]]; then
  [[ -r "$TOKEN_FILE" ]] || die "no portal token: set EIGINDOS_PORTAL_INTERNAL_TOKEN or create $TOKEN_FILE"
  TOKEN=$(tr -d '[:space:]' < "$TOKEN_FILE")
fi
[[ -n "$TOKEN" ]] || die "the portal token is empty"

mkdir -p "$REPO_DIR"
exec 9>"$REPO_DIR/.publish.lock"
flock -n 9 || die "another publish is running"

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
trap 'log "publish failed; nothing was reported to the portal, the queue is untouched"' ERR

api() { curl -fsS --retry 3 --retry-delay 2 --max-time 1800 -H "Authorization: Bearer $TOKEN" "$@"; }

# Tells the portal what happened to one upload: report <id> <published|rejected> <message>.
report() {
  local body
  body=$(python3 -I -c 'import json, sys; print(json.dumps({"status": sys.argv[1], "message": sys.argv[2]}))' "$2" "$3")
  api -X POST -H 'Content-Type: application/json' --data "$body" \
    "$PORTAL_URL/internal/incoming/$1/done" >/dev/null
}

# Package names a developer may not publish: EigindOS's own packages and the core of the system.
# Keep this in step with RESERVED_NAMES in the portal (src/pkg.rs). Case does not matter.
is_reserved() {
  local name=${1,,} pattern
  local -a extra=()
  case "$name" in
    eigindos* | eigind | eigind-* | cosmic-greeter* | cosmic-osd* | linux* | pacman* | \
      archlinux-keyring | systemd* | glibc | filesystem | base | sudo | openssh | grub | limine | \
      mkinitcpio* | apple-t2* | apple-bcm-firmware | t2fanrd | t2bce* | tiny-dfr)
      return 0 ;;
  esac
  read -r -a extra <<<"${EIGINDOS_RESERVED_NAMES:-}"
  for pattern in "${extra[@]}"; do
    pattern=${pattern,,}
    if [[ "$pattern" == *"*" ]]; then
      [[ "$name" == "${pattern%"*"}"* ]] && return 0
    else
      [[ "$name" == "$pattern" ]] && return 0
    fi
  done
  return 1
}

# Checks a developer's detached signature: verify_signature <package> <signature> <key file> <fingerprint>.
# The armored key from the portal goes into a keyring of its own (a new directory per package, never
# the GNUPGHOME with the repository key), and the signature must verify with gpgv against it and
# come from the primary key <fingerprint>, the key the portal recorded for the upload.
verify_signature() {
  local package=$1 signature=$2 keyfile=$3 want=${4^^} home status signer
  home=$(mktemp -d "$WORK/devkey.XXXXXX")
  chmod 700 "$home"
  gpg --batch --quiet --homedir "$home" --dearmor --output "$home/developer.gpg" "$keyfile" 2>/dev/null || return 1
  status=$(gpgv --homedir "$home" --keyring "$home/developer.gpg" --status-fd 1 "$signature" "$package" 2>/dev/null) || return 1
  grep -q '^\[GNUPG:\] GOODSIG ' <<<"$status" || return 1
  if grep -Eq '^\[GNUPG:\] (BADSIG|ERRSIG|EXPSIG|EXPKEYSIG|REVKEYSIG) ' <<<"$status"; then
    return 1
  fi
  # VALIDSIG <key fpr> <date> <time> <expiry> <version> <reserved> <algo> <hash> <class> <primary fpr>
  signer=$(awk '$1 == "[GNUPG:]" && $2 == "VALIDSIG" { print toupper($12) }' <<<"$status")
  [[ -n "$signer" && "$signer" == "$want" ]]
}

# Rejects one queue entry and drops what was downloaded for it: reject <id> <file or ""> <message>.
reject() {
  report "$1" rejected "$3"
  REJECTED=$((REJECTED + 1))
  if [[ -n "$2" ]]; then
    rm -f "$WORK/in/$2" "$WORK/in/$2.sig"
  fi
}

log "reading the queue from $PORTAL_URL"
api "$PORTAL_URL/internal/incoming" > "$WORK/queue.json"
mkdir -p "$WORK/keys"
# One line per entry (tab separated), and the public key that signed it in keys/<id>.asc.
python3 -I -c '
import json, os, re, sys
for item in json.load(open(sys.argv[1])):
    # "-" for a missing value: read with IFS=tab would merge empty fields and shift the columns.
    fields = [str(item.get(k) or "-") for k in ("id", "file", "sha256", "pkgname", "pkgver", "key_fingerprint")]
    print("\t".join(f.replace("\t", " ").replace("\n", " ") for f in fields))
    key = item.get("signing_key")
    if re.fullmatch(r"[0-9A-Z]{26}", fields[0]) and isinstance(key, str) and key.strip():
        with open(os.path.join(sys.argv[2], fields[0] + ".asc"), "w") as out:
            out.write(key)
' "$WORK/queue.json" "$WORK/keys" > "$WORK/queue.tsv"

if [[ ! -s "$WORK/queue.tsv" ]]; then
  log "the queue is empty, nothing to publish"
  exit 0
fi
log "$(wc -l < "$WORK/queue.tsv") package(s) in the queue"
if [[ $DRY_RUN -eq 1 ]]; then
  cut -f1,2,4,5 "$WORK/queue.tsv" >&2
  exit 0
fi

mkdir -p "$WORK/in"
ACCEPTED=()   # tab separated: id, file
REJECTED=0
while IFS=$'\t' read -r id file sha pkgname pkgver fpr; do
  # The portal checks these already; this is a second line of defence for a file that goes into a repository.
  [[ "$id" =~ ^[0-9A-Z]{26}$ ]] || { log "skipping an entry with an odd id"; continue; }
  if [[ ! "$file" =~ ^[A-Za-z0-9@._+-]+\.pkg\.tar\.zst$ || "$file" == .* || "$file" == -* ]]; then
    reject "$id" "" "The file name is not allowed."
    continue
  fi
  if is_reserved "$pkgname"; then
    log "$file: $pkgname is reserved for EigindOS"
    reject "$id" "$file" "The package name $pkgname is reserved for EigindOS."
    continue
  fi
  if [[ ! "$fpr" =~ ^([0-9A-Fa-f]{40}|[0-9A-Fa-f]{64})$ ]]; then
    reject "$id" "$file" "The upload record has no valid key fingerprint."
    continue
  fi
  if [[ ! -s "$WORK/keys/$id.asc" ]]; then
    log "$file: the portal sent no active key for $fpr"
    reject "$id" "$file" "The key that signed the package is no longer active. Sign it with an active key and upload it again."
    continue
  fi
  log "fetching $file ($pkgname $pkgver)"
  api -o "$WORK/in/$file" "$PORTAL_URL/internal/incoming/$id/package"
  api -o "$WORK/in/$file.sig" "$PORTAL_URL/internal/incoming/$id/signature"
  got=$(sha256sum "$WORK/in/$file" | cut -d' ' -f1)
  if [[ "$got" != "$sha" ]]; then
    log "$file: SHA-256 does not match the portal's record"
    reject "$id" "$file" "The SHA-256 of the downloaded package did not match the upload record."
    continue
  fi
  if ! verify_signature "$WORK/in/$file" "$WORK/in/$file.sig" "$WORK/keys/$id.asc" "$fpr"; then
    log "$file: the developer signature does not verify against key $fpr"
    reject "$id" "$file" "The developer signature did not verify on the repository machine."
    continue
  fi
  if ! pkginfo=$(bsdtar -xOf "$WORK/in/$file" .PKGINFO 2>/dev/null); then
    reject "$id" "$file" "The package could not be read on the repository machine."
    continue
  fi
  # The names inside the package itself, not only what the portal recorded.
  real=$(awk -F' = ' '$1 == "pkgname" { print $2; exit }' <<<"$pkginfo")
  if [[ "$real" != "$pkgname" ]]; then
    reject "$id" "$file" "The package name in the package does not match the upload record."
    continue
  fi
  bad=""
  while IFS= read -r related; do
    related=${related%%[<>=]*}
    if [[ -n "$related" ]] && is_reserved "$related"; then
      bad=$related
      break
    fi
  done < <(awk -F' = ' '$1 == "provides" || $1 == "replaces" || $1 == "conflicts" { print $2 }' <<<"$pkginfo")
  if [[ -n "$bad" ]]; then
    log "$file: provides, replaces or conflicts with $bad, which is reserved"
    reject "$id" "$file" "The package provides, replaces or conflicts with $bad, which is reserved for EigindOS."
    continue
  fi
  ACCEPTED+=("$id"$'\t'"$file")
done < "$WORK/queue.tsv"

if [[ ${#ACCEPTED[@]} -eq 0 ]]; then
  log "nothing to publish ($REJECTED rejected)"
  exit 0
fi

# Re-sign with the repository key and add to the database.
log "signing and adding ${#ACCEPTED[@]} package(s) to $REPO_NAME"
PACKAGES=()
for entry in "${ACCEPTED[@]}"; do
  file=${entry#*$'\t'}
  cp -f "$WORK/in/$file" "$REPO_DIR/$file"
  rm -f "$REPO_DIR/$file.sig"
  gpg --batch --yes --local-user "$KEY" --detach-sign --output "$REPO_DIR/$file.sig" "$REPO_DIR/$file"
  PACKAGES+=("$REPO_DIR/$file")
done
repo-add --quiet --sign --key "$KEY" --remove "$DB" "${PACKAGES[@]}"
[[ -s "$DB" ]] || die "repo-add did not produce $DB"

# packages.json for the site: name, version, description, arch, size, build_date, packager,
# filename, sha256 of every package in the repository. size is the file size in bytes and
# build_date is the build time in UTC (ISO 8601).
python3 -I - "$REPO_DIR" <<'PY'
import datetime, hashlib, json, os, subprocess, sys

repo = sys.argv[1]
items = []
for name in sorted(os.listdir(repo)):
    if not name.endswith(".pkg.tar.zst"):
        continue
    path = os.path.join(repo, name)
    info = {}
    text = subprocess.run(["bsdtar", "-xOf", path, ".PKGINFO"], capture_output=True, text=True, check=True).stdout
    for line in text.splitlines():
        if line.startswith("#") or " = " not in line:
            continue
        key, value = line.split(" = ", 1)
        info.setdefault(key.strip(), value.strip())
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    built = ""
    if info.get("builddate", "").isdigit():
        built = datetime.datetime.fromtimestamp(int(info["builddate"]), datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    items.append({
        "name": info.get("pkgname", ""),
        "version": info.get("pkgver", ""),
        "description": info.get("pkgdesc", ""),
        "arch": info.get("arch", ""),
        "size": os.path.getsize(path),
        "build_date": built,
        "packager": info.get("packager", ""),
        "filename": name,
        "sha256": digest.hexdigest(),
    })
target = os.path.join(repo, "packages.json")
with open(target + ".new", "w") as out:
    json.dump(items, out, indent=2)
    out.write("\n")
os.replace(target + ".new", target)
PY

# Upload: packages first, then the database and packages.json, then remove what is gone.
RSYNC=(rsync -rtL --chmod=D755,F644 -e 'ssh -o BatchMode=yes')
log "uploading to $REMOTE"
"${RSYNC[@]}" --include='*.pkg.tar.zst' --include='*.pkg.tar.zst.sig' --exclude='*' "$REPO_DIR/" "$REMOTE"
"${RSYNC[@]}" --include="$REPO_NAME.db*" --include="$REPO_NAME.files*" --include='packages.json' --exclude='*' "$REPO_DIR/" "$REMOTE"
"${RSYNC[@]}" --delete --exclude='.publish.lock' --exclude='*.new' "$REPO_DIR/" "$REMOTE"

# The repository is live; now tell the portal.
for entry in "${ACCEPTED[@]}"; do
  id=${entry%%$'\t'*}
  file=${entry#*$'\t'}
  report "$id" published "Published in $REPO_NAME as $file."
done
log "done: ${#ACCEPTED[@]} published, $REJECTED rejected"
