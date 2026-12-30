#!/usr/bin/env bash
# TC-PERF-PYR-006 (AC-P11-22): 500 open/close cycles, 24 and 61 MP alternating.
# Usage: tools/bench/p11_soak/run.sh [cycles]   (default 500; see README.md)
set -euo pipefail
cd "$(dirname "$0")/../../.."
LITERAW_SOAK_CYCLES="${1:-500}" cargo test --release --locked -p literaw-testkit \
    --test pyramid_golden open_close_soak -- --ignored --nocapture
