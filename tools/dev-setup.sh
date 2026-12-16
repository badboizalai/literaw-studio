#!/usr/bin/env bash
# LiteRAW dev environment check (REQ-F00-19, docs/07-engineering/02_DEV_ENV_WSL.md).
# Usage: tools/dev-setup.sh --check     (read-only; never uses sudo; prints OK or the list of fixes)
#        tools/dev-setup.sh --install   (prints the install commands; run them yourself)
set -uo pipefail
mode="${1:---check}"
cd "$(dirname "$0")/.." || exit 2
missing=()
need() { # description, test command, fix command
  if ! bash -c "$2" >/dev/null 2>&1; then missing+=("$1  ->  $3"); fi
}
channel=$(sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml 2>/dev/null)
node_major=$(tr -dc '0-9' < .nvmrc 2>/dev/null)

need "rustup" "command -v rustup" "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain none"
need "Rust toolchain ${channel:-?} (rust-toolchain.toml)" "rustup toolchain list | grep -q '${channel:-@@}'" "rustup toolchain install ${channel:-<channel>}"
need "cargo-nextest" "cargo nextest --version" "cargo install --locked cargo-nextest"
need "cargo-deny" "cargo deny --version" "cargo install --locked cargo-deny"
need "Node ${node_major:-22}" "node -v | grep -q '^v${node_major:-22}\\.'" "nvm install ${node_major:-22} (or fnm/volta)"
need "pnpm" "pnpm --version" "corepack enable && corepack prepare --activate"
need "git-lfs" "git lfs version" "sudo apt install -y git-lfs && git lfs install"
need "build-essential / pkg-config / cmake / clang" "command -v cc && command -v pkg-config && command -v cmake && command -v clang" "sudo apt install -y build-essential pkg-config cmake clang"
for pc in webkit2gtk-4.1 gtk+-3.0 librsvg-2.0 ayatana-appindicator3-0.1 libsoup-3.0 openssl; do
  need "pkg-config $pc" "pkg-config --exists $pc" "sudo apt install -y libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev libsoup-3.0-dev libssl-dev"
done
need "mold (optional, faster linking)" "command -v mold || true" "sudo apt install -y mold"
need "shellcheck (for tools/*.sh)" "command -v shellcheck" "sudo apt install -y shellcheck"
# vulkaninfo is optional (GPU in WSLg); only informational.

if [[ "$mode" == "--install" ]]; then
  printf 'Run these commands manually:\n'
  printf '  %s\n' "sudo apt update && sudo apt install -y build-essential pkg-config cmake clang libssl-dev git-lfs shellcheck libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev libsoup-3.0-dev"
  printf '  %s\n' "rustup toolchain install ${channel:-stable} && cargo install --locked cargo-nextest cargo-deny" "corepack enable"
  exit 0
fi
if ((${#missing[@]} == 0)); then
  echo "OK"
  exit 0
fi
echo "Missing / not satisfied:"
printf '  - %s\n' "${missing[@]}"
exit 1
