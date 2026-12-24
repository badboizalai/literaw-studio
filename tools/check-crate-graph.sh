#!/usr/bin/env bash
# TC-INT-FND-001 — verify literaw-* crate dependency graph (01_REPO_STRUCTURE §2): no cycles, only allowed edges.
# Usage: tools/check-crate-graph.sh [--metadata <cargo-metadata.json>]
set -euo pipefail
meta=""
if [[ "${1:-}" == "--metadata" ]]; then meta="$2"; fi
if [[ -z "$meta" ]]; then
  meta="$(mktemp)"; trap 'rm -f "$meta"' EXIT
  cargo metadata --format-version 1 --no-deps --locked > "$meta"
fi
python3 -I - "$meta" <<'PY'
import json, sys
ALLOWED = {
    "literaw-app": {"literaw-core", "literaw-io", "literaw-preset", "literaw-license"},
    "literaw-core": {"literaw-color", "literaw-gpu", "literaw-raw", "literaw-ai", "literaw-retouch"},
    "literaw-retouch": {"literaw-ai", "literaw-gpu", "literaw-color"},
    "literaw-gpu": {"literaw-color"},
    "literaw-raw": {"literaw-raw-sys"},
    "literaw-preset": {"literaw-core", "literaw-io"},
    "literaw-io": {"literaw-color"},
    "literaw-testkit": {"literaw-color"},
}
data = json.load(open(sys.argv[1]))
names = {p["name"] for p in data["packages"] if p["name"].startswith("literaw-")}
edges = {n: set() for n in names}
errors = []
for p in data["packages"]:
    if p["name"] not in names:
        continue
    for d in p["dependencies"]:
        if d["name"] in names and d.get("kind") in (None, "build"):
            edges[p["name"]].add(d["name"])
            if d["name"] not in ALLOWED.get(p["name"], set()):
                errors.append(f"FORBIDDEN_EDGE {p['name']} -> {d['name']}")
# cycle detection (DFS)
state = {}
def dfs(n, path):
    state[n] = 1
    for m in sorted(edges[n]):
        if state.get(m) == 1:
            errors.append("CYCLE " + " -> ".join(path + [n, m]))
        elif m not in state:
            dfs(m, path + [n])
    state[n] = 2
for n in sorted(names):
    if n not in state:
        dfs(n, [])
if errors:
    print("\n".join(errors)); sys.exit(1)
print(f"crate graph OK ({len(names)} literaw-* crates, {sum(len(v) for v in edges.values())} edges)")
PY
