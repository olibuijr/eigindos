#!/bin/sh
# Eigind Build job "packages" (build node): builds every packages/<name> whose version is not in the
# published [eigindos] repository yet. The packages go to out/repo/ as the job's artifacts; the
# "publish" job signs them on titan. Prebuilt packages (packages/apple-t2, packages/t2linux) are not
# built here: publish takes them from titan's checkout, because the Apple firmware is not in git.
set -eu
root=$PWD
out=$root/out/repo
mkdir -p "$out" "$root/out/build"
db=${EIGINDOS_REPO_URL:-https://eigindos.olibuijr.com/repo}/eigindos/x86_64/eigindos.db
published=$(mktemp)
curl -fsL "$db" 2>/dev/null | bsdtar -tf - 2>/dev/null | sed -n 's,/$,,p' | sort -u > "$published" || true
echo "published: $(wc -l < "$published") packages"

# On a node the toolchains live in the build home (EIGIND_HOST_HOME), not in $HOME.
tools=${EIGIND_HOST_HOME:-$HOME}
builder=""
if [ "$(id -u)" = 0 ]; then
  # makepkg refuses to run as root. Root build hosts run a read-only system image (systemd-nspawn
  # --read-only), so no user can be added: build as nobody with a home under /tmp.
  builder=nobody
  mkdir -p /tmp/eigindosbuild
  chown -R nobody "$root/packages" "$out" "$root/out/build" /tmp/eigindosbuild
fi

failed=""
for dir in "$root"/packages/*/; do
  name=$(basename "$dir")
  [ -f "$dir/PKGBUILD" ] || continue
  want=$(cd "$dir" && bash -c '. ./PKGBUILD; for n in "${pkgname[@]}"; do echo "$n-${epoch:+$epoch:}$pkgver-$pkgrel"; done')
  missing=""
  for p in $want; do grep -qx "$p" "$published" || missing="$missing $p"; done
  if [ -z "$missing" ]; then echo "== $name: published"; continue; fi
  echo "== $name: building$missing"
  # BUILDDIR keeps makepkg's src/ out of the package folder (eigindos-shortcuts keeps its code in src/).
  # The nodes run cargo offline for the forge's own builds; these recipes fetch their crates.
  cmd="cd '$dir' && BUILDDIR='$root/out/build' PKGDEST='$out' CARGO_NET_OFFLINE=false makepkg --nodeps --noconfirm --cleanbuild --force"
  if [ -n "$builder" ]; then
    ok=0; runuser -u "$builder" -- env PATH="$tools/.cargo/bin:/usr/bin" RUSTUP_HOME="$tools/.rustup" \
      CARGO_HOME=/tmp/eigindosbuild/cargo HOME=/tmp/eigindosbuild sh -c "$cmd" || ok=1
  else
    ok=0; env PATH="$tools/.cargo/bin:/usr/bin" RUSTUP_HOME="$tools/.rustup" CARGO_HOME="$tools/.cargo" sh -c "$cmd" || ok=1
  fi
  [ "$ok" = 0 ] || failed="$failed $name"
done
rm -f "$out"/*-debug-*.pkg.tar.zst "$published"
ls -l "$out"
if [ -n "$failed" ]; then echo "failed:$failed" >&2; exit 1; fi
