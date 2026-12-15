#!/usr/bin/env bash
# Publish the EigindOS testing repository from the developer portal's incoming queue. Runs on titan.
#
#   ci/publish-testing.sh             pull the queue, re-sign, update the repository, upload, report
#   ci/publish-testing.sh --dry-run   only list what is in the queue
#
# What it does:
#   1. GET /internal/incoming on the portal (bearer token), download each package and its
#      developer signature, and check the SHA-256 the portal recorded. A package that fails a check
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

for tool in curl python3 gpg repo-add rsync sha256sum bsdtar flock; do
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

log "reading the queue from $PORTAL_URL"
api "$PORTAL_URL/internal/incoming" > "$WORK/queue.json"
python3 -I -c '
import json, sys
for item in json.load(open(sys.argv[1])):
    print("\t".join(str(item.get(k, "")) for k in ("id", "file", "sha256", "pkgname", "pkgver")))
' "$WORK/queue.json" > "$WORK/queue.tsv"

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
while IFS=$'\t' read -r id file sha pkgname pkgver; do
  # The portal checks these already; this is a second line of defence for a file that goes into a repository.
  [[ "$id" =~ ^[0-9A-Z]{26}$ ]] || { log "skipping an entry with an odd id"; continue; }
  if [[ ! "$file" =~ ^[A-Za-z0-9@._+-]+\.pkg\.tar\.zst$ || "$file" == .* || "$file" == -* ]]; then
    report "$id" rejected "The file name is not allowed."
    REJECTED=$((REJECTED + 1))
    continue
  fi
  log "fetching $file ($pkgname $pkgver)"
  api -o "$WORK/in/$file" "$PORTAL_URL/internal/incoming/$id/package"
  api -o "$WORK/in/$file.sig" "$PORTAL_URL/internal/incoming/$id/signature"
  got=$(sha256sum "$WORK/in/$file" | cut -d' ' -f1)
  if [[ "$got" != "$sha" ]]; then
    log "$file: SHA-256 does not match the portal's record"
    report "$id" rejected "The SHA-256 of the downloaded package did not match the upload record."
    REJECTED=$((REJECTED + 1))
    rm -f "$WORK/in/$file" "$WORK/in/$file.sig"
    continue
  fi
  if ! bsdtar -xOf "$WORK/in/$file" .PKGINFO >/dev/null 2>&1; then
    report "$id" rejected "The package could not be read on the repository machine."
    REJECTED=$((REJECTED + 1))
    rm -f "$WORK/in/$file" "$WORK/in/$file.sig"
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
