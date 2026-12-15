#!/usr/bin/env python3
"""Write packages.json for the EigindOS site's Packages page from a pacman repository database.

  packages-json.py REPO.db.tar.zst OUT.json

Each entry: name, version, description, arch, size (bytes of the package file), build_date
(ISO 8601 UTC), packager, filename, sha256. Read with tarfile (zstd needs Python 3.14 or bsdtar).
"""
import datetime
import json
import subprocess
import sys


def entries(db):
    # bsdtar reads every compression pacman uses; print each desc with a separator line.
    names = subprocess.run(["bsdtar", "-tf", db], check=True, capture_output=True, text=True).stdout.split()
    for name in sorted(n for n in names if n.endswith("/desc")):
        text = subprocess.run(["bsdtar", "-xOf", db, name], check=True, capture_output=True, text=True).stdout
        fields, key = {}, None
        for line in text.splitlines():
            if line.startswith("%") and line.endswith("%"):
                key = line.strip("%")
                fields[key] = []
            elif line and key:
                fields[key].append(line)
        yield {k: v[0] if len(v) == 1 else v for k, v in fields.items()}


def main():
    db, out = sys.argv[1], sys.argv[2]
    rows = []
    for f in entries(db):
        built = int(f.get("BUILDDATE", "0") or 0)
        rows.append({
            "name": f.get("NAME", ""), "version": f.get("VERSION", ""), "description": f.get("DESC", ""),
            "arch": f.get("ARCH", ""), "size": int(f.get("CSIZE", "0") or 0),
            "build_date": datetime.datetime.fromtimestamp(built, datetime.UTC).strftime("%Y-%m-%dT%H:%M:%SZ"),
            "packager": f.get("PACKAGER", ""), "filename": f.get("FILENAME", ""), "sha256": f.get("SHA256SUM", ""),
        })
    with open(out, "w") as fh:
        json.dump(rows, fh, indent=1)
        fh.write("\n")
    print(f"packages.json: {len(rows)} packages")


if __name__ == "__main__":
    main()
