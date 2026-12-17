#!/bin/sh
# Eigind Build job "publish" (titan's deployer; it compiles nothing): signs the packages of the
# "packages" job and the prebuilt ones with the EigindOS Build Key, adds them to [eigindos] and
# uploads it to eigindos.olibuijr.com. Packages go first, the database after them and old files are
# removed last, so a client never sees a database that names a missing file.
set -eu
# Deployment jobs run with HOME in the workspace; the key, the repository copy and the prebuilt
# packages are in the forge host's home.
home=${EIGIND_HOST_HOME:-$HOME}
export GNUPGHOME=${EIGINDOS_GNUPGHOME:-$home/.config/eigindos-signing/gnupg}
key=E51A47B8101ACD38288AEF10BF132E542C11A10C
repo=${EIGINDOS_REPO_DIR:-$home/.local/share/eigindos-repo}/eigindos/x86_64
dest=${EIGINDOS_REPO_DEST:-akurai-ec2:/var/www/eigindos/repo}/eigindos/x86_64
prebuilt=${EIGINDOS_PREBUILT:-$home/Projects/eigindos/packages}
mkdir -p "$repo"
ssh "${dest%%:*}" "mkdir -p '${dest#*:}'"
rsync -a "$dest/" "$repo/"

new=""
for p in out/repo/*.pkg.tar.zst "$prebuilt"/apple-t2/*.pkg.tar.zst "$prebuilt"/t2linux/*.pkg.tar.zst; do
  [ -f "$p" ] || continue
  b=$(basename "$p")
  [ -f "$repo/$b" ] && continue
  # Prebuilt packages do not come from this run: only a file pinned in git is signed.
  case "$p" in
    "$prebuilt"/*)
      rel=${p#"$prebuilt"/}
      sum=$(sha256sum "$p" | cut -d' ' -f1)
      if ! grep -qxF "$sum  $rel" packages/prebuilt.sha256; then
        echo "error: $rel is not pinned in packages/prebuilt.sha256; not signed" >&2
        exit 1
      fi
      ;;
  esac
  cp "$p" "$repo/$b"
  gpg --batch --yes --local-user "$key" --detach-sign --no-armor "$repo/$b"
  new="$new $repo/$b"
done
if [ -z "$new" ]; then echo "nothing new to publish"; exit 0; fi
# shellcheck disable=SC2086
repo-add --sign --key "$key" --verify --remove "$repo/eigindos.db.tar.zst" $new
python3 "$(dirname "$0")/packages-json.py" "$repo/eigindos.db.tar.zst" "$repo/packages.json"

rsync -a --exclude 'eigindos.db*' --exclude 'eigindos.files*' "$repo/" "$dest/"
rsync -a "$repo/" "$dest/"
rsync -a --delete "$repo/" "$dest/"
echo "published:$new"
