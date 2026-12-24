"""Build the lock to publish: ship:true entries only, next lock_seq (cdn-layout.md §1-2).

It does not sign: release.yml signs the written bytes with `openssl pkeyutl -rawin` (raw ed25519).

python -I sign_lock.py --lock models/models.lock.json --files <converted dir> [--previous <lock>] --out <dir>
python -I sign_lock.py --self-test
"""

import argparse
import json
import pathlib
import sys
import tempfile

sys.path.append(str(pathlib.Path(__file__).resolve().parents[2] / "models" / "scripts"))
from fetch_upstream import load_lock, sha256, verify  # noqa: E402


def build(lock_path, files_dir, previous_path, out_dir):
    lock = load_lock(lock_path)
    if lock["schema_version"] != 2:
        raise SystemExit("only a schema_version 2 lock can be published")
    lock["models"] = [m for m in lock["models"] if m["ship"]]
    if not lock["models"]:
        raise SystemExit("no ship:true model, nothing to publish")
    uploads = []
    for model in lock["models"]:
        if model.get("revoked"):
            continue
        for f in model["files"]:
            key = f"v1/{model['id']}/{model['version']}/{f['name']}"
            if f.get("url_path") != key:
                raise SystemExit(f"{f['name']}: url_path must be {key}")
            # The reviewed lock decides the bytes; a fresh conversion with other bytes is refused.
            path = pathlib.Path(files_dir, model["id"], f["name"])
            verify(path, f)
            uploads.append((key, str(path.resolve())))
    previous = load_lock(previous_path).get("lock_seq", 0) if previous_path else 0
    lock["lock_seq"] = max(previous + 1, lock["lock_seq"])
    out = pathlib.Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    (out / "models.lock.json").write_text(json.dumps(lock, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    (out / "uploads.tsv").write_text("".join(f"{k}\t{p}\n" for k, p in uploads), encoding="utf-8")
    return lock


def self_test():
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)
        data = tmp / "files" / "m" / "a.onnx"
        data.parent.mkdir(parents=True)
        data.write_bytes(b"weights")
        entry = {"name": "a.onnx", "size": 7, "sha256": sha256(data), "url_path": "v1/m/1.0.0/a.onnx"}
        ship = {"id": "m", "version": "1.0.0", "ship": True, "files": [entry]}
        dev = {"id": "d", "version": "1.0.0", "ship": False, "files": []}
        path, previous = tmp / "lock.json", tmp / "previous.json"
        path.write_text(json.dumps({"schema_version": 2, "lock_seq": 1, "models": [ship, dev]}))
        previous.write_text(json.dumps({"lock_seq": 7, "models": []}))
        out = build(path, tmp / "files", previous, tmp / "out")
        assert out["lock_seq"] == 8 and [m["id"] for m in out["models"]] == ["m"], out
        data.write_bytes(b"weightX")
        try:
            build(path, tmp / "files", None, tmp / "out")
        except SystemExit as error:
            assert "lock pins" in str(error), error
        else:
            raise AssertionError("changed file was accepted")
    print("OK sign-lock")


def main():
    ap = argparse.ArgumentParser()
    for name in ("lock", "files", "previous", "out"):
        ap.add_argument(f"--{name}")
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    if args.self_test:
        return self_test()
    if not (args.lock and args.files and args.out):
        ap.error("--lock, --files and --out are required")
    print(f"lock_seq {build(args.lock, args.files, args.previous, args.out)['lock_seq']}")


if __name__ == "__main__":
    main()
