#!/usr/bin/env bash
# PreToolUse(Bash) hook: block `git push --force*` and `rm -rf` outside the workspace.
# Reads Claude Code hook JSON on stdin. Exit 2 + message on stderr = block.
exec python3 -I -c '
import json, os, re, shlex, sys
try:
    cmd = (json.load(sys.stdin).get("tool_input") or {}).get("command") or ""
except Exception:
    sys.exit(0)
def block(msg):
    sys.stderr.write("BLOCKED: " + msg + "\n"); sys.exit(2)
if re.search(r"git\s+push\b.*(--force\b|--force-with-lease|\s-f\b|\s-[a-zA-Z]*f[a-zA-Z]*\b)", cmd):
    block("git push --force bi chan (khong ghi de lich su chung).")
project = os.path.realpath(os.environ.get("CLAUDE_PROJECT_DIR") or os.getcwd())
for seg in re.split(r"&&|\|\||;|\|", cmd):
    try:
        toks = shlex.split(seg)
    except ValueError:
        continue
    if not toks or toks[0] != "rm":
        continue
    flags = [t for t in toks[1:] if t.startswith("-")]
    recursive = any(("r" in f.lower() and not f.startswith("--")) or f == "--recursive" for f in flags)
    if not recursive:
        continue
    for t in toks[1:]:
        if t.startswith("-"):
            continue
        p = os.path.expanduser(t)
        if t.startswith("~") or t == "/" or ".." in t.split("/"):
            block(f"rm -rf {t} nam ngoai workspace.")
        full = os.path.realpath(p if os.path.isabs(p) else os.path.join(project, p))
        if full != project and not full.startswith(project + os.sep):
            block(f"rm -rf {t} nam ngoai workspace ({project}).")
sys.exit(0)
'
