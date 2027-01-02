#!/usr/bin/env bash
# Fetch the Legal-approved XMP golden reference set (SPEC-L02, NFR-036, BLK-005).
#
# Usage:
#   tools/xmp-ref/fetch.sh [--strict] [DEST_DIR [MANIFEST_JSON]]
#
# Environment:
#   LITERAW_XMP_REF_DIR  Default destination directory when DEST_DIR is omitted.
#   LITERAW_XMP_REF_URL  Base URL for relative file entries in manifest.json.
#
# Reference renders are NEVER committed to the repository. Without written Legal
# approval in testdata/golden/xmp/manifest.json (BLK-005), this script reports
# `skipped(license)` and exits 0 (or 2 when `--strict` is passed).

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
DEFAULT_MANIFEST="${REPO_ROOT}/testdata/golden/xmp/manifest.json"
FORBIDDEN_DIR="${REPO_ROOT}/testdata/golden/xmp"

STRICT=0
ARGS=()
for arg in "$@"; do
  case "${arg}" in
    --strict)
      STRICT=1
      ;;
    -h|--help)
      sed -n '2,13p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      ARGS+=("${arg}")
      ;;
  esac
done

DEST="${ARGS[0]:-${LITERAW_XMP_REF_DIR:-}}"
MANIFEST="${ARGS[1]:-${DEFAULT_MANIFEST}}"

if [[ ! -f "${MANIFEST}" ]]; then
  echo "xmp-ref/fetch.sh: manifest not found: ${MANIFEST}" >&2
  exit 1
fi

exec python3 -I - "${MANIFEST}" "${DEST}" "${FORBIDDEN_DIR}" "${STRICT}" <<'PY'
import hashlib
import json
import os
import sys
import urllib.parse
import urllib.request
from pathlib import Path

manifest_path = Path(sys.argv[1])
dest_arg = sys.argv[2]
forbidden_dir = Path(sys.argv[3]).resolve()
strict = sys.argv[4] == "1"

manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
approval = manifest.get("legal_approval") or {}
approved = (
    approval.get("approved") is True
    and isinstance(approval.get("approved_by"), str)
    and bool(approval["approved_by"].strip())
    and isinstance(approval.get("approved_date"), str)
    and bool(approval["approved_date"].strip())
    and isinstance(approval.get("evidence_ref"), str)
    and bool(approval["evidence_ref"].strip())
)

if not approved:
    blocker = approval.get("blocker", "BLK-005")
    print(
        f"xmp-ref/fetch.sh: skipped(license) — {blocker} awaiting written Legal approval "
        f"in {manifest_path}"
    )
    sys.exit(2 if strict else 0)

if not dest_arg:
    print(
        "xmp-ref/fetch.sh: destination required (pass DEST_DIR or set LITERAW_XMP_REF_DIR)",
        file=sys.stderr,
    )
    sys.exit(1)

dest = Path(dest_arg).resolve()
if dest == forbidden_dir or dest.is_relative_to(forbidden_dir):
    print(
        f"xmp-ref/fetch.sh: refusing to download reference files into repo directory {forbidden_dir}",
        file=sys.stderr,
    )
    sys.exit(1)

files = manifest.get("files") or []
if not files:
    print(f"xmp-ref/fetch.sh: manifest {manifest_path} has no files to fetch", file=sys.stderr)
    sys.exit(1)

base_url = os.environ.get("LITERAW_XMP_REF_URL", "").strip()


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


dest.mkdir(parents=True, exist_ok=True)
fetched = 0
verified = 0

for entry in files:
    rel = entry.get("path")
    expected_sha = entry.get("sha256")
    if not isinstance(rel, str) or not rel or not isinstance(expected_sha, str) or len(expected_sha) != 64:
        print(f"xmp-ref/fetch.sh: invalid manifest entry: {entry!r}", file=sys.stderr)
        sys.exit(1)

    out = (dest / rel).resolve()
    if not out.is_relative_to(dest):
        print(f"xmp-ref/fetch.sh: path escapes destination: {rel}", file=sys.stderr)
        sys.exit(1)

    if out.is_file() and sha256_file(out) == expected_sha.lower():
        verified += 1
        continue

    url = entry.get("url")
    if not url:
        if not base_url:
            print(
                f"xmp-ref/fetch.sh: entry {rel} has no url and LITERAW_XMP_REF_URL is unset",
                file=sys.stderr,
            )
            sys.exit(1)
        url = urllib.parse.urljoin(base_url.rstrip("/") + "/", rel.lstrip("/"))

    out.parent.mkdir(parents=True, exist_ok=True)
    part = out.with_name(out.name + ".part")
    req = urllib.request.Request(url, headers={"User-Agent": "literaw-xmp-ref-fetch/1"})
    try:
        with urllib.request.urlopen(req, timeout=60) as resp, part.open("wb") as fh:
            while True:
                chunk = resp.read(1 << 20)
                if not chunk:
                    break
                fh.write(chunk)
        actual_sha = sha256_file(part)
        if actual_sha != expected_sha.lower():
            part.unlink(missing_ok=True)
            print(
                f"xmp-ref/fetch.sh: sha256 mismatch for {rel}: expected {expected_sha}, got {actual_sha}",
                file=sys.stderr,
            )
            sys.exit(1)
        part.replace(out)
        fetched += 1
        print(f"fetched {rel}")
    except Exception:
        part.unlink(missing_ok=True)
        raise

print(f"xmp-ref/fetch.sh: ready in {dest} (fetched={fetched}, verified={verified})")
PY
