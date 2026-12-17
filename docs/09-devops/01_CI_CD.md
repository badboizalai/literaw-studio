# 01 — CI/CD (GitHub Actions)
- **Mục đích**: Định nghĩa pipeline PR, nightly, release cho LiteRAW Studio.
- **Phạm vi**: Build/test/ký/phát hành bản Windows; không có deploy server cho app.
- **Chủ sở hữu**: QA/Release Engineer (DevOps). **Trạng thái**: Draft
- **Liên kết**: `02_PACKAGING_WINDOWS.md`, `03_AUTO_UPDATE.md`, `06_ENVIRONMENTS_SECRETS.md`, `../11-legal/01_THIRD_PARTY_LICENSES.md`

## 1. Tổng quan
| Pipeline | Trigger | Runner | Mục tiêu thời gian |
|---|---|---|---|
| `pr.yml` | pull_request | ubuntu-latest (+ windows-2022 cho smoke) | < 12 phút (cache nóng) |
| `spec-gate.yml` | pull_request (đổi `specs/`, `docs/`) | ubuntu-latest | < 2 phút (speclint) |
| `nightly.yml` | cron 18:00 UTC (01:00 VN) | windows-2022 (+ job canary `windows-latest`) | < 90 phút |
| `release.yml` | tag `v*.*.*` | windows-2022 | < 45 phút |

Ghim `windows-2022` cho release/nightly; job canary `windows-latest` riêng báo sớm drift image (Q6 SPEC-F01). Workflow đặt tên theo Q2 SPEC-F00: `pr.yml`, `spec-gate.yml`, `nightly.yml`, `release.yml`.

Nguyên tắc: PR nhanh trên Linux (core Rust không phụ thuộc Windows dùng feature `libraw-vendored` hoặc `rawler`); thứ gì cần MSVC/DirectML chỉ chạy trên Windows.

## 2. Pipeline PR
Các job: `fmt`, `clippy`, `test` (cargo-nextest), `web` (vitest + i18n check), `deny` (license/advisory), `coverage` (cargo-llvm-cov), `win-smoke` (compile check Windows).

```yaml
# .github/workflows/pr.yml
name: PR
on:
  pull_request:
    branches: [main]
concurrency:
  group: pr-${{ github.ref }}
  cancel-in-progress: true
env:
  CARGO_TERM_COLOR: always
  RUSTC_WRAPPER: sccache
  SCCACHE_GHA_ENABLED: "true"
  RUSTFLAGS: "-D warnings"
jobs:
  fmt:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with: { components: rustfmt }
      - run: cargo fmt --all -- --check

  clippy:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with: { components: clippy }
      - uses: mozilla-actions/sccache-action@v0.0.6
      - uses: Swatinem/rust-cache@v2
      - run: sudo apt-get update && sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev
      - run: cargo clippy --workspace --all-targets --locked -- -D warnings

  test:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - uses: mozilla-actions/sccache-action@v0.0.6
      - uses: Swatinem/rust-cache@v2
      - uses: taiki-e/install-action@v2
        with: { tool: "cargo-nextest,cargo-llvm-cov" }
      - run: sudo apt-get update && sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev
      - run: cargo nextest run --workspace --locked --profile ci
      - run: cargo llvm-cov nextest --workspace --lcov --output-path lcov.info
      - uses: actions/upload-artifact@v4   # không Codecov (Q8 SPEC-F00)
        with: { name: coverage-lcov, path: lcov.info }

  web:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: pnpm/action-setup@v4
        with: { version: 9 }
      - uses: actions/setup-node@v4
        with: { node-version: 22, cache: pnpm }
      - run: pnpm install --frozen-lockfile
      - run: pnpm lint && pnpm check          # eslint + svelte-check
      - run: pnpm vitest run --coverage
      - name: i18n key check (vi == en, không key mồ côi)
        run: pnpm i18n:check -- --base locales/vi.json --compare locales/en.json --src src

  deny:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: EmbarkStudios/cargo-deny-action@v2
        with: { command: check, arguments: --all-features }

  win-smoke:
    runs-on: windows-2022
    needs: [fmt, clippy]
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2
      - run: cargo check --workspace --locked
```

Quy tắc coverage: F00 chỉ thu số liệu `cargo-llvm-cov` (artifact, không Codecov/không token ngoài); gate bật ở Sprint 2 sau baseline: `literaw-core` ≥ 80% line, `literaw-color` ≥ 90%, toàn workspace không giảm quá 1% so với main (Q8 SPEC-F00).

Script `tools/i18n-check` (tóm tắt hành vi): (1) tập key vi == en; (2) mọi `m.key`/`t('key')` trong `src` tồn tại; (3) cảnh báo key không dùng; (4) placeholder `{name}` khớp giữa hai ngôn ngữ; (5) mọi tool có đủ `tooltip.<tool>.title|body|shortcut`.

## 3. Pipeline Nightly
Golden-image (ΔE2000 ≤ 1.0, SSIM ≥ 0.995), benchmark criterion so với baseline, fuzz các parser (sidecar JSON, XMP, .cube).

```yaml
# .github/workflows/nightly.yml
name: Nightly
on:
  schedule: [{ cron: "0 18 * * *" }]
  workflow_dispatch:
jobs:
  golden:
    runs-on: windows-2022
    steps:
      - uses: actions/checkout@v4
        with: { lfs: true }          # ảnh RAW test lưu bằng Git LFS (chỉ ảnh có bản quyền sạch)
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2
      - run: vcpkg install libraw:x64-windows-static-md
      - run: cargo nextest run -p literaw-testkit --release --run-ignored all
      - uses: actions/upload-artifact@v4
        if: failure()
        with: { name: golden-diff, path: target/golden-diff/ }

  bench:
    runs-on: windows-2022     # runner tự host có GPU sẽ ổn định hơn (xem mục 8)
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2
      - run: cargo bench -p literaw-core -- --save-baseline nightly
      - uses: benchmark-action/github-action-benchmark@v1
        with:
          tool: criterion
          output-file-path: target/criterion/summary.json
          alert-threshold: "115%"       # cảnh báo nếu chậm hơn 15%
          fail-on-alert: false
          comment-on-alert: true
          github-token: ${{ secrets.GITHUB_TOKEN }}

  fuzz:
    runs-on: ubuntu-latest
    strategy:
      matrix: { target: [sidecar_json, xmp_preset, cube_lut, exif_parse] }
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@nightly
      - run: cargo install cargo-fuzz --locked
      - run: cargo fuzz run ${{ matrix.target }} -- -max_total_time=900
        working-directory: fuzz
      - uses: actions/upload-artifact@v4
        if: failure()
        with: { name: "crash-${{ matrix.target }}", path: fuzz/artifacts/ }
```

## 4. Pipeline Release
Luồng: tag `vX.Y.Z` → build LibRaw (vcpkg, MSVC) → tải ONNX Runtime DirectML → `tauri build` (NSIS) → ký → sinh `latest.json` → upload R2 + GitHub Release.

```yaml
# .github/workflows/release.yml
name: Release
on:
  push:
    tags: ["v*.*.*"]
permissions:
  contents: write
  id-token: write
env:
  RUSTC_WRAPPER: sccache
  SCCACHE_GHA_ENABLED: "true"
  VCPKG_BINARY_SOURCES: "clear;x-gha,readwrite"
  ORT_VERSION: "1.24.4"        # pin; kiểm tra tương thích crate `ort`
jobs:
  build:
    runs-on: windows-2022
    environment: production        # bắt buộc approval thủ công
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with: { targets: x86_64-pc-windows-msvc }
      - uses: mozilla-actions/sccache-action@v0.0.6
      - uses: Swatinem/rust-cache@v2
      - uses: ilammy/msvc-dev-cmd@v1            # môi trường MSVC cho cc/cmake
      - uses: actions/github-script@v7           # xuất ACTIONS_CACHE_URL cho vcpkg x-gha
        with:
          script: |
            core.exportVariable('ACTIONS_CACHE_URL', process.env.ACTIONS_CACHE_URL || '');
            core.exportVariable('ACTIONS_RUNTIME_TOKEN', process.env.ACTIONS_RUNTIME_TOKEN || '');
      - name: LibRaw (vcpkg, dynamic CRT, DLL — bắt buộc DLL vì LGPL)
        run: |
          vcpkg install libraw[core]:x64-windows --clean-after-build
          echo "LIBRAW_DIR=$env:VCPKG_INSTALLATION_ROOT\installed\x64-windows" >> $env:GITHUB_ENV
      - name: ONNX Runtime DirectML
        shell: pwsh
        run: |
          nuget install Microsoft.ML.OnnxRuntime.DirectML -Version $env:ORT_VERSION -OutputDirectory .nuget
          $d = Get-ChildItem .nuget -Directory -Filter "Microsoft.ML.OnnxRuntime.DirectML*" | Select -First 1
          Copy-Item "$($d.FullName)\runtimes\win-x64\native\*.dll" crates\literaw-app\resources\ort\ -Force
          # DirectML.dll nằm trong gói Microsoft.AI.DirectML
      - uses: pnpm/action-setup@v4
        with: { version: 9 }
      - uses: actions/setup-node@v4
        with: { node-version: 22, cache: pnpm }
      - run: pnpm install --frozen-lockfile
      - name: Gate chất lượng
        run: |
          cargo nextest run --workspace --release --locked
          pnpm vitest run
          cargo deny check
      - name: Build + NSIS (chưa ký)
        shell: pwsh
        env:
          TAURI_SIGNING_PRIVATE_KEY: ${{ secrets.TAURI_SIGNING_PRIVATE_KEY }}
          TAURI_SIGNING_PRIVATE_KEY_PASSWORD: ${{ secrets.TAURI_SIGNING_PRIVATE_KEY_PASSWORD }}
          SENTRY_DSN: ${{ secrets.SENTRY_DSN_PROD }}
        run: pnpm tauri build --config crates/literaw-app/tauri.release.conf.json
      - name: Ký code qua Azure Trusted Signing (Authenticode)
        uses: azure/trusted-signing-action@v0.5.0
        with:
          azure-tenant-id: ${{ secrets.AZURE_TENANT_ID }}
          azure-client-id: ${{ secrets.AZURE_CLIENT_ID }}
          azure-client-secret: ${{ secrets.AZURE_CLIENT_SECRET }}
          endpoint: https://eus.codesigning.azure.net/
          trusted-signing-account-name: literaw-signing
          certificate-profile-name: literaw-public
          files-folder: crates/literaw-app/target/release/bundle/nsis
          files-folder-filter: exe
          file-digest: SHA256
          timestamp-rfc3161: http://timestamp.acs.microsoft.com
          timestamp-digest: SHA256
      - name: Re-sign updater (.sig) sau khi ký Authenticode
        shell: pwsh
        env:
          TAURI_SIGNING_PRIVATE_KEY: ${{ secrets.TAURI_SIGNING_PRIVATE_KEY }}
          TAURI_SIGNING_PRIVATE_KEY_PASSWORD: ${{ secrets.TAURI_SIGNING_PRIVATE_KEY_PASSWORD }}
        run: |
          $exe = Get-ChildItem crates\literaw-app\target\release\bundle\nsis\*-setup.exe | Select -First 1
          pnpm tauri signer sign $exe.FullName
      - name: Portable zip + checksums
        shell: pwsh
        run: ./scripts/make-portable.ps1 -Version "${{ github.ref_name }}"
      - name: Sinh latest.json
        shell: pwsh
        run: ./scripts/gen-latest-json.ps1 -Tag "${{ github.ref_name }}" -Channel stable -Out dist/latest.json
      - uses: actions/upload-artifact@v4
        with: { name: release, path: dist/ }

  publish:
    needs: build
    runs-on: ubuntu-latest
    environment: production
    steps:
      - uses: actions/download-artifact@v4
        with: { name: release, path: dist }
      - name: Upload lên Cloudflare R2 (S3 API)
        env:
          AWS_ACCESS_KEY_ID: ${{ secrets.R2_ACCESS_KEY_ID }}
          AWS_SECRET_ACCESS_KEY: ${{ secrets.R2_SECRET_ACCESS_KEY }}
        run: |
          aws s3 cp dist/ s3://literaw-releases/${{ github.ref_name }}/ --recursive \
            --endpoint-url https://${{ secrets.CF_ACCOUNT_ID }}.r2.cloudflarestorage.com
      - name: Cập nhật manifest kênh (Worker đọc từ R2/KV)
        run: ./scripts/promote-manifest.sh --channel stable --version ${{ github.ref_name }} --rollout 10
      - uses: softprops/action-gh-release@v2
        with:
          draft: true               # QA xác nhận rồi mới publish
          files: |
            dist/*-setup.exe
            dist/*-setup.exe.sig
            dist/*-portable.zip
            dist/SHA256SUMS.txt
          body_path: dist/CHANGELOG_RELEASE.md
```

Ghi chú:
- Phương án EV certificate (HSM/USB token): dùng runner self-hosted hoặc dịch vụ cloud HSM (Azure Key Vault + `AzureSignTool`, DigiCert KeyLocker). Cấu hình `bundle.windows.signCommand` trong `tauri.conf.json` gọi `AzureSignTool sign ...`. **[Cần xác minh chính sách hiện hành của Azure Trusted Signing về điều kiện đăng ký cho tổ chức tại Việt Nam]** — nếu không đủ điều kiện, dùng EV/OV cert từ CA (xem `02_PACKAGING_WINDOWS.md`).
- Thứ tự ký quan trọng: ký Authenticode trước, sau đó ký minisign `.sig` trên file đã ký cuối cùng (hash thay đổi sau khi ký).

## 5. Caching
| Lớp | Công cụ | Ghi chú |
|---|---|---|
| Rust compile | `sccache` (backend GHA) + `Swatinem/rust-cache` | rust-cache cache `target/` deps; sccache cache từng unit C/C++ (LibRaw wrapper) |
| vcpkg | `x-gha` binary cache | LibRaw build ~6 phút → ~30 giây |
| Node | `setup-node cache: pnpm` | |
| ONNX/Model test | `actions/cache` key theo SHA256 trong `models.lock` | model dùng cho test AI nightly |

## 6. Matrix
```yaml
strategy:
  fail-fast: false
  matrix:
    include:
      - { os: ubuntu-latest,  target: x86_64-unknown-linux-gnu,  features: "rawler-backend" }
      - { os: windows-2022, target: x86_64-pc-windows-msvc,    features: "libraw-backend,directml" }
```
ARM64 Windows (`aarch64-pc-windows-msvc`): ngoài phạm vi 1.0, theo dõi ở backlog.

## 7. Danh sách secrets (GitHub Environments)
| Secret | Dùng ở | Ghi chú |
|---|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` / `_PASSWORD` | release | minisign key updater |
| `AZURE_TENANT_ID/CLIENT_ID/CLIENT_SECRET` | release | Trusted Signing (ưu tiên OIDC federated credential thay secret) |
| `R2_ACCESS_KEY_ID/SECRET_ACCESS_KEY`, `CF_ACCOUNT_ID` | publish | token R2 phạm vi bucket `literaw-releases` |
| `CLOUDFLARE_API_TOKEN` | terraform workflow | |
| `SENTRY_AUTH_TOKEN`, `SENTRY_DSN_PROD` | release | upload PDB/symbol |
| `LICENSE_ED25519_PRIVATE` | **KHÔNG để trong CI** | chỉ ở máy/HSM cấp key (xem `06`) |
Chi tiết xoay vòng: `06_ENVIRONMENTS_SECRETS.md`.

## 8. Symbol & runner GPU
- Upload `.pdb` lên Sentry: `sentry-cli debug-files upload --org literaw --project desktop target/release/*.pdb`.
- Benchmark ổn định cần GPU thật: cân nhắc 1 máy Windows self-hosted (RTX 3050 / iGPU) gắn label `gpu-bench`. **Không** chạy self-hosted runner cho PR từ fork (rủi ro bảo mật).

## 9. Bảo vệ nhánh
`main`: require PR, require checks `fmt, clippy, test, web, deny`, ít nhất 1 review, linear history. Tag release chỉ do Release Engineer tạo (tag protection rule `v*`).
