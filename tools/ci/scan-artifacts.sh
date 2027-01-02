#!/usr/bin/env bash
# T-D04-12 (AC-D04-13): fail on private keys.
#   scan-artifacts.sh            scan the git history of this repo
#   scan-artifacts.sh PATH...    scan build output (Worker bundle, release staging directory)
# shortcut: compressed installers and UTF-16 strings are not read; scan the staging directory
# before it is packed.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
gl=(--config "$root/.gitleaks.toml" --redact --no-banner)

if [ $# -eq 0 ]; then
  gitleaks git "${gl[@]}" "$root"
  exit
fi

for path in "$@"; do
  [ -e "$path" ] || { echo "scan-artifacts: no such path: $path" >&2; exit 2; }
  gitleaks dir "${gl[@]}" --max-archive-depth 3 "$path"
  # gitleaks skips binaries, so search them for our two key formats; -l never prints the key.
  rc=0
  grep -rlaE -e 'LRSK1-[A-Z0-9]{20,}' -e 'AGE-SECRET-KEY-1[A-Z0-9]{58}' -- "$path" || rc=$?
  case $rc in
    0) echo "scan-artifacts: private key found in the files above" >&2; exit 1 ;;
    1) ;;
    *) echo "scan-artifacts: could not read $path" >&2; exit 2 ;;
  esac
done
