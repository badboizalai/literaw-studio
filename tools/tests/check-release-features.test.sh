#!/usr/bin/env bash
# Test for tools/ci/check-release-features.sh (CHG-0076): the flag must fail, the default build pass.
set -uo pipefail
cd "$(dirname "$0")/../.."
script=tools/ci/check-release-features.sh
bash "$script" || { echo "FAIL: default release graph rejected"; exit 1; }
for crate in literaw-core literaw-gpu; do
  if out=$(bash "$script" --features "$crate/patent-review-filters" 2>&1); then echo "FAIL: $crate flag accepted"; exit 1; fi
  grep -q "PATENT_REVIEW_FILTERS" <<<"$out" || { echo "FAIL: wrong message: $out"; exit 1; }
done
echo "check-release-features tests OK"
