#!/usr/bin/env python3
"""Download the RAW files of a manifest into DEST and verify their sha256.

Usage: fetch.py DEST [MANIFEST]
"""

import hashlib
import sys
import tomllib
import urllib.request
from pathlib import Path

DEFAULT_MANIFEST = Path(__file__).parents[2] / "crates/literaw-testkit/raw/manifest.toml"


def sha256(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def fetch(dest, manifest):
    entries = tomllib.loads(manifest.read_text("utf-8")).get("file", [])
    if not entries:
        raise ValueError(f"no [[file]] entries in {manifest}")
    fetch_entries(dest, entries)


def fetch_entries(dest, entries):
    dest = dest.resolve()
    for entry in entries:
        out = (dest / entry["path"]).resolve()
        if not out.is_relative_to(dest):
            raise ValueError(f"path escapes destination: {entry['path']}")
        if entry["license"] != "CC0-1.0":
            raise ValueError(f"not CC0: {entry['path']}")
        if out.is_file() and sha256(out) == entry["sha256"]:
            continue
        out.parent.mkdir(parents=True, exist_ok=True)
        part = out.with_name(out.name + ".part")
        request = urllib.request.Request(entry["url"], headers={"User-Agent": "fetch-testdata"})
        with urllib.request.urlopen(request, timeout=60) as response, part.open("wb") as f:
            while chunk := response.read(1 << 20):
                f.write(chunk)
        if sha256(part) != entry["sha256"]:
            part.unlink()
            raise ValueError(f"sha256 mismatch: {entry['path']}")
        part.replace(out)
        print(entry["path"])


if __name__ == "__main__":
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    fetch(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) == 3 else DEFAULT_MANIFEST)
