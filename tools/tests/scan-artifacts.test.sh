#!/usr/bin/env bash
# TC-INT-LIC-010: a fixture with a fake key must fail the scan, a clean one must pass.
# Keys are built at run time so that none is ever stored in the repo.
set -uo pipefail
cd "$(dirname "$0")/../.."
script=tools/ci/scan-artifacts.sh
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
body=$(printf 'Q7%.0s' {1..29})   # 58 characters
license="LRSK1-$body"
age="AGE-SECRET-KEY-1$body"

mkdir "$tmp/clean" "$tmp/text" "$tmp/binary" "$tmp/age"
echo 'const prefix = "LRSK1-";' >"$tmp/clean/worker.js"
echo "const k = \"$license\";" >"$tmp/text/worker.js"
printf 'MZ\0\0%s\0' "$license" >"$tmp/binary/app.exe"
echo "$age" >"$tmp/age/key.txt"

bash "$script" "$tmp/clean" || { echo "FAIL: clean fixture rejected"; exit 1; }
for case in text binary age missing; do
  if out=$(bash "$script" "$tmp/$case" 2>&1); then echo "FAIL: $case accepted"; exit 1; fi
  if grep -q "$body" <<<"$out"; then echo "FAIL: $case output prints the key"; exit 1; fi
done

# The two custom rules must fire in gitleaks itself: the repo scan has no grep fallback.
for pair in "text literaw-license-private-key" "age literaw-age-private-key"; do
  read -r dir rule <<<"$pair"
  gitleaks dir --config .gitleaks.toml --redact --no-banner --report-format json \
    --report-path "$tmp/report.json" "$tmp/$dir"
  grep -q "$rule" "$tmp/report.json" || { echo "FAIL: rule $rule did not fire"; exit 1; }
done
echo "scan-artifacts tests OK"
