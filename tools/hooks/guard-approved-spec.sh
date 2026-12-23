#!/usr/bin/env bash
# PreToolUse(Edit|Write) hook (REQ-F00-17): block edits to specs/features/*/spec.md whose status >= Approved,
# unless this branch adds or changes a CHG with status Approved for that same spec (CHG-0045).
# Reads Claude Code hook JSON on stdin. Exit 2 + message on stderr = block.
exec python3 -I -c '
import json, re, subprocess, sys, os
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
def front(text, key):
    head = text.split("---", 2)[1] if text.startswith("---") else ""
    m = re.search(rf"^{key}:\s*([\w-]+)", head, re.M)
    return m.group(1) if m else ""

def approved_chg():
    # any git failure counts as "no approved CHG": the edit stays blocked
    root = os.path.dirname(os.path.realpath(path)).split("/specs/features/")[0]
    def git(*a):
        return subprocess.run(["git", "-C", root, *a], capture_output=True, text=True, check=True).stdout.splitlines()
    try:
        base = git("merge-base", "origin/main", "HEAD")[0]
        files = git("diff", "--name-only", base, "--", "specs/changes") + git("ls-files", "-o", "--exclude-standard", "--", "specs/changes")
        spec = front("\n".join(text), "id")
        for f in files:
            full = os.path.join(root, f)
            if spec and re.fullmatch(r"specs/changes/CHG-\d{4}-[^/]+/proposal\.md", f) and os.path.isfile(full):
                chg = open(full, encoding="utf-8").read()
                if front(chg, "spec") == spec and front(chg, "status") == "Approved":
                    return True
    except (OSError, IndexError, subprocess.CalledProcessError):
        pass
    return False

if status in ("Approved", "Implementing", "Verified", "Done") and not approved_chg():
    sys.stderr.write(
        f"BLOCKED: spec {norm} co status={status} (khoa theo Constitution 13 / REQ-F00-09). "
        "Khong sua truc tiep; chay /change-new de tao specs/changes/CHG-nnnn-*/proposal.md roi cho duyet.\n"
    )
    sys.exit(2)
sys.exit(0)
'
