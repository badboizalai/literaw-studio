"""Download the pinned upstream files named by models.lock.json and verify sha256 (SPEC-M02 plan §2.8).

python -I fetch_upstream.py --lock models/models.lock.json --out <work dir outside the repo> [--cdn https://host]
Also holds the lock helpers shared by the other scripts.
"""

import argparse
import hashlib
import json
import pathlib
import re
import shutil
import urllib.error
import urllib.request

# Same rule as `is_path_component` in literaw-ai: the lock comes from a PR, names become paths.
SAFE_NAME = re.compile(r"[A-Za-z0-9._+-]{1,128}(?<!\.)")


def safe(name):
    if not SAFE_NAME.fullmatch(name):
        raise SystemExit(f"unsafe name in lock: {name!r}")
    return name


def load_lock(path):
    lock = json.loads(pathlib.Path(path).read_text(encoding="utf-8"))
    for model in lock["models"]:
        for name in [model["id"], model["version"], *(f["name"] for f in model["files"])]:
            safe(name)
    return lock


def sha256(path):
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def verify(path, entry):
    size, digest = pathlib.Path(path).stat().st_size, sha256(path)
    if (size, digest) != (entry["size"], entry["sha256"]):
        raise SystemExit(f"{entry['name']}: got {digest} ({size} B), lock pins {entry['sha256']} ({entry['size']} B)")


def download(url, dest, entry):
    if not url.startswith("https://"):
        raise SystemExit(f"refusing non-https URL: {url}")
    dest.parent.mkdir(parents=True, exist_ok=True)
    part = dest.with_name(dest.name + ".part")
    with urllib.request.urlopen(url, timeout=60) as response, open(part, "wb") as out:
        shutil.copyfileobj(response, out)
    verify(part, entry)
    part.replace(dest)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--lock", required=True)
    ap.add_argument("--out", required=True, type=pathlib.Path)
    ap.add_argument("--cdn", help="also fetch already published files, into <out>/published")
    args = ap.parse_args()
    for model in load_lock(args.lock)["models"]:
        url = model["source"]["url"]
        name = url.rsplit("/", 1)[-1]
        entry = next((f for f in model["files"] if f["name"] == name and "derived_from" not in f), None)
        if entry is None:
            raise SystemExit(f"{model['id']}: source file {name!r} is not pinned in files[]")
        download(url, args.out / model["id"] / name, entry)
        print(f"OK upstream {model['id']}/{name}")
        for f in model["files"]:
            if not (args.cdn and f.get("url_path")):
                continue
            try:
                download(f"{args.cdn.rstrip('/')}/{f['url_path']}", args.out / "published" / model["id"] / f["name"], f)
                print(f"OK published {model['id']}/{f['name']}")
            except urllib.error.HTTPError as error:
                if error.code != 404:
                    raise
                print(f"not published yet: {model['id']}/{f['name']}")


if __name__ == "__main__":
    main()
