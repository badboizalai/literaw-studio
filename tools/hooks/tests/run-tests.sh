#!/usr/bin/env bash
# TC-INT-FND-006: run hook scripts with sample JSON payloads. exit 2 = blocked, 0 = allowed.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"; hooks="$here/.."
fail=0
expect() { # name expected_exit script json
  out=$(printf '%s' "$4" | "$hooks/$3" 2>&1); rc=$?
  if [[ $rc -ne $2 ]]; then echo "FAIL $1: rc=$rc expected $2 ($out)"; fail=1; else echo "ok   $1"; fi
  if [[ $2 -eq 2 && "$out" != *"change-new"* && "$3" == guard-approved-spec.sh ]]; then echo "FAIL $1: message lacks /change-new"; fail=1; fi
}
sp="$here/fixtures/specs/features"
j() { printf '{"tool_name":"%s","tool_input":{"file_path":"%s"}}' "$1" "$2"; }
b() { printf '{"tool_name":"Bash","tool_input":{"command":"%s"}}' "$1"; }
expect "approved spec blocked (Edit)"   2 guard-approved-spec.sh "$(j Edit  "$sp/SPEC-T01-a/spec.md")"
expect "approved spec blocked (Write)"  2 guard-approved-spec.sh "$(j Write "$sp/SPEC-T01-a/spec.md")"
expect "implementing spec blocked"      2 guard-approved-spec.sh "$(j Edit  "$sp/SPEC-T03-c/spec.md")"
expect "draft spec allowed"             0 guard-approved-spec.sh "$(j Edit  "$sp/SPEC-T02-b/spec.md")"
expect "other file allowed"             0 guard-approved-spec.sh "$(j Edit  "$here/run-tests.sh")"
expect "plan.md of approved allowed"    0 guard-approved-spec.sh "$(j Edit  "$sp/SPEC-T01-a/plan.md")"
expect "new spec file allowed"          0 guard-approved-spec.sh "$(j Write "$sp/SPEC-T09-new/spec.md")"
expect "changes dir allowed"            0 guard-approved-spec.sh "$(j Write "$here/fixtures/specs/changes/CHG-0001-x/proposal.md")"

# CHG-0045: an Approved CHG on this branch for the same spec unlocks the edit; anything else stays blocked
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/specs/features/SPEC-T01-a" "$tmp/specs/changes/CHG-0001-x"
printf -- '---\nid: SPEC-T01\nstatus: Approved\n---\n' > "$tmp/specs/features/SPEC-T01-a/spec.md"
g() { git -C "$tmp" -c user.name=t -c user.email=t@example.invalid "$@" >/dev/null 2>&1; }
g init; g add -A; g commit -m base; g update-ref refs/remotes/origin/main HEAD
chg() { printf -- '---\nid: CHG-0001\nspec: %s\nstatus: %s\n---\n' "$1" "$2" > "$tmp/specs/changes/CHG-0001-x/proposal.md"; }
locked="$tmp/specs/features/SPEC-T01-a/spec.md"
expect "no CHG blocked"                 2 guard-approved-spec.sh "$(j Edit "$locked")"
chg SPEC-T01 Draft;    expect "draft CHG blocked"             2 guard-approved-spec.sh "$(j Edit "$locked")"
chg SPEC-T02 Approved; expect "CHG of another spec blocked"   2 guard-approved-spec.sh "$(j Edit "$locked")"
chg SPEC-T01 Approved; expect "approved CHG allowed"          0 guard-approved-spec.sh "$(j Edit "$locked")"
g add -A; g commit -m chg; expect "committed approved CHG allowed" 0 guard-approved-spec.sh "$(j Edit "$locked")"
g update-ref refs/remotes/origin/main HEAD; expect "CHG already on main blocked" 2 guard-approved-spec.sh "$(j Edit "$locked")"
expect "git push --force blocked"       2 guard-bash.sh "$(b 'git push --force origin main')"
expect "git push -f blocked"            2 guard-bash.sh "$(b 'git push -f')"
expect "force-with-lease blocked"       2 guard-bash.sh "$(b 'git push --force-with-lease')"
expect "plain git push allowed"         0 guard-bash.sh "$(b 'git push origin feat/x')"
expect "rm -rf / blocked"               2 guard-bash.sh "$(b 'rm -rf /')"
expect "rm -rf ~ blocked"               2 guard-bash.sh "$(b 'rm -rf ~/work')"
expect "rm -rf outside blocked"         2 guard-bash.sh "$(b 'rm -rf /etc/foo')"
expect "rm -rf parent blocked"          2 guard-bash.sh "$(b 'rm -rf ../x')"
expect "rm -rf target allowed"          0 guard-bash.sh "$(b 'rm -rf target')"
expect "rm -rf inside project allowed"  0 guard-bash.sh "$(CLAUDE_PROJECT_DIR=$PWD b "rm -rf $PWD/dist")"
expect "ls allowed"                     0 guard-bash.sh "$(b 'ls -la')"
exit $fail
