#!/usr/bin/env python3
"""Download LENS-SET (T-P10-14) into DEST: CC0 RAW files + the pinned lensfun DB. About 2.5 GB.

Usage: lens_set.py [DEST]      (default ~/literaw-samples/pixls)

One download at a time, sha256 checked, finished files are kept: run it again to resume.
"""

import csv
import hashlib
import io
import re
import sys
import tarfile
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from fetch import fetch_entries  # noqa: E402

LENS_SET = Path(__file__).parents[2] / "testdata/optics/lens_set.csv"
DEFAULT_DEST = Path.home() / "literaw-samples/pixls"
# Data only (CC-BY-SA 3.0, DEC-057); the LGPL sources in the archive are never extracted.
DB_DIR = "lensfun-db-v0.3.4"
DB_URL = "https://codeload.github.com/lensfun/lensfun/tar.gz/refs/tags/v0.3.4"
DB_SHA256 = "dafb39c08ef24a0e2abd00d05d7341b1bf1f0c38bfcd5a4c69cf5f0ecb6db112"


def entries(lens_set=LENS_SET):
    with lens_set.open(encoding="utf-8", newline="") as f:
        return [
            {**row, "path": row["sha256"] + Path(row["url"]).suffix.upper()}
            for row in csv.DictReader(f)
        ]


def fetch_db(dest, url=DB_URL, sha256=DB_SHA256):
    out = dest / DB_DIR
    if (out / ".complete").is_file():
        return
    request = urllib.request.Request(url, headers={"User-Agent": "fetch-testdata"})
    with urllib.request.urlopen(request, timeout=60) as response:
        data = response.read()
    if hashlib.sha256(data).hexdigest() != sha256:
        raise ValueError("sha256 mismatch: lensfun DB")
    out.mkdir(parents=True, exist_ok=True)
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        for member in tar:
            name = re.fullmatch(r"[^/]+/data/db/([\w.-]+\.xml)", member.name)
            if name and member.isfile():
                (out / name[1]).write_bytes(tar.extractfile(member).read())
    (out / ".complete").touch()


if __name__ == "__main__":
    if len(sys.argv) > 2:
        sys.exit(__doc__)
    target = Path(sys.argv[1]) if len(sys.argv) == 2 else DEFAULT_DEST
    fetch_db(target)
    fetch_entries(target, entries())
