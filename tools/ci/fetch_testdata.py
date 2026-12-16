#!/usr/bin/env python3
"""Download + sha256-verify the SPEC-F01 RAW samples listed in a MANIFEST.json (CI only).

usage: fetch_testdata.py <MANIFEST.json> <dest-dir>   # files land in <dest-dir>/<manifest path>
Set LITERAW_TESTDATA=<dest-dir> afterwards.
"""
import hashlib
import json
import pathlib
import sys
import urllib.parse
import urllib.request


def main() -> int:
    manifest = json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))
    dest = pathlib.Path(sys.argv[2])
    for e in manifest["files"]:
        out = dest / e["path"]
        out.parent.mkdir(parents=True, exist_ok=True)
        if not out.exists():
            url = urllib.parse.quote(e["source_url"], safe=":/?=&")
            with urllib.request.urlopen(url) as r, out.open("wb") as f:  # noqa: S310 (fixed https URLs)
                while chunk := r.read(1 << 20):
                    f.write(chunk)
        digest = hashlib.sha256(out.read_bytes()).hexdigest()
        if digest != e["sha256"]:
            print(f"SHA256 MISMATCH {e['name']}: {digest}", file=sys.stderr)
            return 1
        print("ok", e["name"])
    return 0


if __name__ == "__main__":
    sys.exit(main())
