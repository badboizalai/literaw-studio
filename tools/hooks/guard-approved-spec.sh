#!/usr/bin/env bash
# PreToolUse(Edit|Write) hook (REQ-F00-17): block edits to specs/features/*/spec.md whose status >= Approved.
# Reads Claude Code hook JSON on stdin. Exit 2 + message on stderr = block.
exec python3 -I -c '
import json, re, sys, os
try:
    data = json.load(sys.stdin)
except Exception:
    sys.exit(0)
path = (data.get("tool_input") or {}).get("file_path") or ""
norm = path.replace("\\", "/")
if not re.search(r"(^|/)specs/features/[^/]+/spec\.md$", norm) or not os.path.isfile(path):
    sys.exit(0)
text = open(path, encoding="utf-8").read().split("\n")
status = ""
if text and text[0].strip() == "---":
    for line in text[1:]:
        if line.strip() == "---":
            break
        m = re.match(r"status:\s*([A-Za-z]+)", line)
        if m:
            status = m.group(1)
            break
if status in ("Approved", "Implementing", "Verified", "Done"):
    sys.stderr.write(
        f"BLOCKED: spec {norm} co status={status} (khoa theo Constitution 13 / REQ-F00-09). "
        "Khong sua truc tiep; chay /change-new de tao specs/changes/CHG-nnnn-*/proposal.md roi cho duyet.\n"
    )
    sys.exit(2)
sys.exit(0)
'
