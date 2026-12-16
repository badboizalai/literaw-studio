#!/usr/bin/env bash
# TC-INT-FND-005: a GPL crate (rexiv2) must make `cargo deny check licenses bans` fail; real workspace must pass.
set -uo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root" || exit 2
[ -f tools/ci/deny-fixture/Cargo.lock ] || cargo generate-lockfile --manifest-path tools/ci/deny-fixture/Cargo.toml >/dev/null 2>&1
if out=$(cargo deny --manifest-path tools/ci/deny-fixture/Cargo.toml --config "$root/deny.toml" check licenses bans 2>&1); then
  echo "FAIL: fixture with GPL crate passed"; exit 1
fi
grep -Eq "rexiv2|GPL" <<<"$out" || { echo "FAIL: error did not mention rexiv2/GPL"; echo "$out" | tail -20; exit 1; }
cargo deny --config "$root/deny.toml" check licenses bans sources >/dev/null 2>&1 || { echo "FAIL: real workspace rejected"; exit 1; }
echo "deny-fixture tests OK"
