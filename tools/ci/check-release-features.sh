#!/usr/bin/env bash
# CHG-0076 (RISK-018): fail if a release build of literaw-app would enable `patent-review-filters`.
# Extra arguments go to `cargo tree` (e.g. the same --features as the build).
set -euo pipefail
# `{f}` lists the features cargo actually activates per package, including `--features dep/feat`.
tree=$(cargo tree -p literaw-app --target all --locked -e normal,build --prefix none -f '{p}|{f}' "$@")
if grep -q '|.*patent-review-filters' <<<"$tree"; then
  echo "PATENT_REVIEW_FILTERS: literaw-app enables a feature that no release may ship (CHG-0076)" >&2
  exit 1
fi
echo "release feature graph OK"
