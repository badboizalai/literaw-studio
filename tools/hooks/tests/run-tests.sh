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
