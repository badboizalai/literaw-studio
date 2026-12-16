#!/usr/bin/env bash
# Test for tools/check-crate-graph.sh (TC-INT-FND-001): forbidden edge literaw-color -> literaw-core must fail.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
script="$here/../check-crate-graph.sh"
"$script" --metadata "$here/fixtures/graph-good.json" >/dev/null || { echo "FAIL: good graph rejected"; exit 1; }
if out=$("$script" --metadata "$here/fixtures/graph-forbidden-edge.json" 2>&1); then echo "FAIL: forbidden edge accepted"; exit 1; fi
grep -q "FORBIDDEN_EDGE literaw-color -> literaw-core" <<<"$out" || { echo "FAIL: wrong message: $out"; exit 1; }
grep -q "CYCLE" <<<"$out" || { echo "FAIL: cycle not reported"; exit 1; }
echo "check-crate-graph tests OK"
