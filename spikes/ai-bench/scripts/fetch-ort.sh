#!/usr/bin/env bash
# Usage: fetch-ort.sh <version> <out-dir>   — official ORT Linux x64 CPU build from GitHub releases (SPEC-F03).
set -euo pipefail
v="${1:?version}"; out="${2:?out dir}"
declare -A SHA=(
  [1.24.4]="3a211fbea252c1e66290658f1b735b772056149f28321e71c308942cdb54b747"
  [1.31.0]="cc5c72baf5ae5c8238a6841f0897227be2d02826b9cf98eaf02fdefaeeb03a57"
)
mkdir -p "$out"; t="$(mktemp -d)"; trap 'rm -rf "$t"' EXIT
curl -fsSL -o "$t/ort.tgz" "https://github.com/microsoft/onnxruntime/releases/download/v${v}/onnxruntime-linux-x64-${v}.tgz"
got="$(sha256sum "$t/ort.tgz" | cut -d' ' -f1)"; echo "sha256 $got"
[ -z "${SHA[$v]:-}" ] || [ "$got" = "${SHA[$v]}" ] || { echo "sha256 mismatch" >&2; exit 1; }
tar xzf "$t/ort.tgz" -C "$t"; cp -a "$t"/onnxruntime-linux-x64-"$v"/lib/libonnxruntime.so* "$out"/
