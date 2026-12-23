---
id: SPEC-F00
title: Monorepo, toolchain, CI skeleton, constitution checks
status: Approved            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
owner: Tech Lead (A) · QA/Release Engineer (R) · Opus spec-writer (soạn nháp)
refs:
  fr: [FR-158, FR-160, FR-162]
  us: [US-091, US-092]
  nfr: [NFR-043, NFR-045, NFR-056, NFR-057, NFR-061, NFR-062, NFR-063]
  adr: [ADR-001, ADR-002, ADR-003, ADR-008, ADR-009]
  risk: [RISK-004, RISK-011, RISK-014]
  imp: [IMP-FND-001, IMP-FND-002, IMP-FND-003, IMP-FND-004]
---
# SPEC-F00 — Monorepo, toolchain, CI skeleton, constitution checks

## 1. Bối cảnh & mục tiêu
Mọi spec còn lại (53 spec) giả định có sẵn một repo chuẩn, CI xanh và các "cổng hiến chương" chạy tự động. SPEC-F00 dựng **nền móng thực thi** cho phương pháp Spec-Driven (`docs/14-spec-driven/01_SDD_METHODOLOGY.md` §9): monorepo Cargo + pnpm theo `docs/07-engineering/01_REPO_STRUCTURE.md`, toolchain ghim phiên bản, pipeline PR, và các bộ kiểm tra biến hiến chương thành lệnh CI: `speclint` (spec/ID/trạng thái), RTM check, i18n parity, `cargo-deny` (license crate), **license gate cho `models.lock.json`** (Điều 8.3). Người hưởng lợi: toàn team và các agent AI (Sonnet/Haiku làm task nhỏ được kiểm tự động, Opus review ít hơn).

## 2. Phạm vi
- **Trong phạm vi:**
  - Repo GitHub, branch protection, CODEOWNERS, PR template, issue template, quy ước nhánh/commit/PR.
  - Cargo workspace + skeleton rỗng của các crate trong `01_REPO_STRUCTURE.md` §1 (chỉ `lib.rs` + README), `rust-toolchain.toml`, lint config.
  - pnpm workspace, `ui/` (Svelte 5 + TS + Vite), `crates/literaw-app` (Tauri **2.x** ghim), cửa sổ trống chạy được `pnpm tauri dev` (WSL) và build trên `windows-latest`.
  - Workflow `pr.yml` (fmt, clippy, test, web, deny, win-smoke) và `spec-gate.yml` (speclint, RTM, i18n, license-models).
  - Công cụ: `tools/speclint` (Rust bin), RTM check (subcommand của speclint), `tools/i18n-check` (TS), ESLint rule no-hardcoded-string, `tools/license-gate` (subcommand speclint `models`) + JSON Schema `models.lock.schema.json`.
  - `deny.toml` (license allowlist, advisories, bans, sources).
  - `.claude/agents/*`, `.claude/commands/*`, hooks `.claude/settings.json` theo `03_REPO_LAYOUT_FOR_SPECS.md` §4–6.
  - `tools/dev-setup.sh` kiểm chứng môi trường WSL (`02_DEV_ENV_WSL.md`).
- **Ngoài phạm vi (Out of scope):**
  - Build LibRaw / ORT / preview (SPEC-F01/F02/F03).
  - Typed IPC + job `contracts` diff (SPEC-F04) — F00 chỉ để chỗ (job placeholder, tắt).
  - Runtime i18n Paraglide, component tooltip (SPEC-F05); F00 chỉ kiểm **file** locale và lint mã nguồn.
  - Logging/crash (SPEC-F06); golden/bench/fuzz nightly (`nightly.yml`) — skeleton để sau (IMP-FND-006, IMP-FND-009).
  - Release pipeline, ký số, NSIS chính thức (SPEC-D01/D02); Terraform (SPEC-D05); SBOM/THIRD_PARTY_NOTICES (SPEC-D07).
  - Coverage gate cứng (NFR-061) — F00 chỉ thu số liệu, chưa chặn merge (chưa có mã lõi).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-F00-01 | Ubiquitous | Repo SHALL có cấu trúc thư mục và crate skeleton đúng `01_REPO_STRUCTURE.md` §1 (tên `literaw-*`), với `[workspace]` gồm `crates/*` và `tools/speclint`, đồ thị phụ thuộc không vòng. | IMP-FND-001, NFR-063 |
| REQ-F00-02 | Ubiquitous | Toolchain SHALL được ghim: `rust-toolchain.toml` (channel cố định, rustfmt, clippy, target `x86_64-pc-windows-msvc`), `.nvmrc` = Node 22 LTS, pnpm 9 qua corepack, `Cargo.lock` + `pnpm-lock.yaml` commit; CI dùng đúng toolchain ghim (không `@stable`). | ADR-001, ADR-009 |
| REQ-F00-03 | Ubiquitous | Dependency Tauri SHALL ghim `tauri = "2"` và plugin `^2`; `@tauri-apps/api`/CLI `^2`. | BOM §16 #12, PROJECT_BRIEF v0.2 |
| REQ-F00-04 | Event | WHEN một PR mở/cập nhật vào `main`, hệ thống CI SHALL chạy các job `fmt`, `clippy`, `test`, `web`, `deny`, `win-smoke`, `spec-gate`, `i18n`, `license-models` và đánh dấu PR không merge được nếu bất kỳ job bắt buộc nào fail. | NFR-062, NFR-043 |
| REQ-F00-05 | Event | WHEN `speclint` chạy, hệ thống SHALL kiểm mọi `specs/**/*.md` có front-matter hợp lệ (`id`, `status` ∈ tập hợp lệ, `version`, `owner`/`spec`), đủ các mục bắt buộc của template tương ứng, và báo lỗi kèm `file:line`. | SDD §9 |
| REQ-F00-06 | Event | WHEN `speclint` gặp ID được trích dẫn (FR-, NFR-, US-, ADR-, RISK-, BLK-, IMP-, REQ-, AC-, T-, TC-), hệ thống SHALL xác nhận ID đó tồn tại trong nguồn định nghĩa (docs/specs/code) và link Markdown tương đối không gãy. | SDD §9 |
| REQ-F00-07 | Event | WHEN `speclint` kiểm `spec.md`, hệ thống SHALL xác nhận mỗi REQ có từ khóa EARS (SHALL + một trong WHEN/WHILE/IF…THEN/WHERE hoặc dạng Ubiquitous), mỗi REQ có ≥ 1 AC tham chiếu, mỗi AC có dòng "Kiểm chứng" trỏ ≥ 1 TC. | SDD §3, §9 |
| REQ-F00-08 | State | WHILE một spec có `status` ∈ {Approved, Implementing, Verified, Done}, `speclint` SHALL fail nếu mục "Câu hỏi mở" còn mục chưa tick; WHILE `status` = Review, `speclint` SHALL fail nếu một câu hỏi mở thiếu owner hoặc hạn. | SDD §4 |
| REQ-F00-09 | Unwanted | IF một PR sửa `spec.md` có `status` ∈ {Approved, Implementing, Verified, Done} mà không kèm thư mục `specs/changes/CHG-nnnn-*` tham chiếu spec đó, THEN `spec-gate` SHALL fail với mã `SPEC_LOCKED`. | Constitution 13, SDD §4 |
| REQ-F00-10 | Event | WHEN RTM check chạy, hệ thống SHALL báo mỗi FR có Ưu tiên M và Release MVP chưa ánh xạ tới ≥ 1 SPEC, và mỗi TC được liệt kê trong `verification.md` của spec ở trạng thái Verified+ mà không tìm thấy tag `// TC-…`/`it('TC-…')` trong mã. | SDD §9, Constitution 10.2 |
| REQ-F00-11 | Optional | WHERE cờ `rtm.mode = warn` (mặc định Sprint 0–2), RTM check SHALL chỉ cảnh báo; WHERE `rtm.mode = enforce` (từ Sprint 3, do TL bật), RTM check SHALL fail job. | 05_IMPLEMENTATION_MASTER_PLAN §3 |
| REQ-F00-12 | Event | WHEN `pnpm i18n:check` chạy, hệ thống SHALL fail nếu tập key `locales/vi.json` ≠ `locales/en.json`, placeholder `{name}` không khớp giữa hai locale, key không theo quy ước, hoặc control khai báo trong mã thiếu bộ trường tooltip bắt buộc. | FR-158, FR-162, NFR-056, NFR-057, Constitution 5.1, 6.1 |
| REQ-F00-13 | Unwanted | IF một file `.svelte`/`.ts` trong `ui/src` chứa chuỗi hiển thị literal (text node, `title`, `aria-label`, `placeholder`, `alt`) không qua hàm i18n, THEN lint SHALL báo lỗi `no-literal-ui-strings`. | FR-160, NFR-057 |
| REQ-F00-14 | Event | WHEN `cargo deny check` chạy, hệ thống SHALL fail nếu có crate với license ngoài allowlist, crate GPL/AGPL, advisory mức high/critical chưa được miễn trừ có hạn, hoặc nguồn ngoài crates.io không khai báo. | Constitution 8.1–8.2, NFR-043 |
| REQ-F00-15 | Event | WHEN `license-models` chạy, hệ thống SHALL validate `models/models.lock.json` theo `contracts/models.lock.schema.json` và fail nếu bất kỳ model nào thiếu một trong ba license (`code`, `weights`, `dataset`), thiếu `sha256`/`source`, có verdict `RED`, hoặc có `verdict: YELLOW` + `ship: true` mà chưa có `approval` (người + ngày + link bằng chứng). Model `dev_only: true` (spike/test) được phép YELLOW chưa duyệt nhưng không bao giờ được đóng gói. | Constitution 8.3, PROJECT_BRIEF v0.2, NFR-045, RISK-004 |
| REQ-F00-16 | Optional | WHERE build cấu hình `release`, `license-models` SHALL chỉ cho phép model có `ship: true` với verdict `GREEN` hoặc `YELLOW`+approval; model `dev_only: true` SHALL bị loại khỏi resource đóng gói. | Constitution 8.3 |
| REQ-F00-17 | Event | WHEN agent Claude Code sửa file `specs/features/**/spec.md` có `status` ≥ Approved, hook `PreToolUse` SHALL chặn thao tác và hướng dẫn tạo CHG, trừ khi nhánh hiện tại thêm hoặc sửa một CHG `status: Approved` có `spec` trùng spec đó (CHG-0045). | 03_REPO_LAYOUT_FOR_SPECS §6, CLAUDE.md |
| REQ-F00-18 | State | WHILE nhánh có tiền tố `spike/`, CI SHALL chạy các job như PR nhưng branch protection SHALL không cho merge nhánh đó vào `main`. | Constitution 13.1 |
| REQ-F00-19 | Event | WHEN dev chạy `tools/dev-setup.sh --check` trên WSL Ubuntu 24.04 sạch sau khi cài theo `02_DEV_ENV_WSL.md`, script SHALL kiểm đủ toolchain/gói và in `OK` hoặc danh sách thiếu kèm lệnh sửa. | IMP-FND-004 |
| REQ-F00-20 | Ubiquitous | PR title SHALL có dạng `T-<SPEC>-nn: <mô tả>` (hoặc `CHG-nnnn:`/`DOCS:`; PR của Dependabot được miễn) và PR template SHALL yêu cầu link task, checklist DoD, ảnh chụp UI vi/en (nếu có UI). | CLAUDE.md, SDD §7.3 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-F00-01** (REQ-F00-01, REQ-F00-02, REQ-F00-03)
  - Given repo vừa clone trên WSL sạch có toolchain theo `02_DEV_ENV_WSL.md`, When chạy `cargo check --workspace --locked` và `pnpm install --frozen-lockfile`, Then cả hai thoát mã 0; `cargo tree -i tauri` chỉ ra phiên bản `2.x`; không có vòng phụ thuộc giữa crate (`cargo metadata` + script kiểm).
  - Kiểm chứng: TC-INT-FND-001, TC-INT-FND-002
- **AC-F00-02** (REQ-F00-02)
  - Given workflow CI, When grep `.github/workflows/*.yml`, Then không còn `dtolnay/rust-toolchain@stable` cho job build/test (toolchain lấy từ `rust-toolchain.toml`), Node lấy từ `.nvmrc`.
  - Kiểm chứng: TC-UNIT-FND-001 (speclint rule `ci.toolchain-pinned`)
- **AC-F00-03** (REQ-F00-04)
  - Given một PR cố ý vi phạm (1 lỗi rustfmt, 1 clippy warning, 1 test fail, 1 key thiếu ở `en.json`), When CI chạy, Then đúng 4 job tương ứng fail, PR bị chặn merge; PR sạch thì tất cả job xanh.
  - Kiểm chứng: TC-INT-FND-003 (PR "canary" trong repo sandbox)
- **AC-F00-04** (REQ-F00-05)
  - Given fixture `tools/speclint/tests/fixtures/bad/missing-status.md` và `bad/missing-section-ears.md`, When `cargo run -p speclint -- check fixtures/bad`, Then thoát mã ≠ 0, in lỗi `FRONTMATTER_STATUS` và `TEMPLATE_SECTION_MISSING` với số dòng; fixture `good/` thoát mã 0.
  - Kiểm chứng: TC-UNIT-FND-002, TC-UNIT-FND-003
- **AC-F00-05** (REQ-F00-06)
  - Given spec trích dẫn `FR-999` (không tồn tại) và link `../nope.md`, When speclint chạy, Then báo `ID_UNKNOWN FR-999` và `LINK_BROKEN`; spec trích dẫn `FR-001`, `NFR-004` hợp lệ không bị báo.
  - Kiểm chứng: TC-UNIT-FND-004, TC-UNIT-FND-005
- **AC-F00-06** (REQ-F00-07)
  - Given REQ không có "SHALL", hoặc REQ không có AC tham chiếu, hoặc AC thiếu "Kiểm chứng", When speclint chạy, Then báo lần lượt `EARS_KEYWORD`, `REQ_NO_AC`, `AC_NO_TC`.
  - Kiểm chứng: TC-UNIT-FND-006
- **AC-F00-07** (REQ-F00-08, REQ-F00-09)
  - Given spec `status: Approved` có câu hỏi mở `- [ ]`, When speclint chạy, Then `OPEN_QUESTIONS_NOT_EMPTY`. Given PR sửa spec Approved không kèm CHG, When `spec-gate` chạy với `--base origin/main`, Then fail `SPEC_LOCKED`; kèm `specs/changes/CHG-0001-*/proposal.md` có `spec: SPEC-xxx` thì pass.
  - Kiểm chứng: TC-UNIT-FND-007, TC-INT-FND-004
- **AC-F00-08** (REQ-F00-10, REQ-F00-11)
  - Given `rtm.mode=warn` và FR-001 (M, MVP) chưa có SPEC nào tham chiếu, When `speclint rtm`, Then in cảnh báo `RTM_FR_UNMAPPED FR-001`, thoát 0; với `rtm.mode=enforce` thoát ≠ 0. Given spec Verified có `TC-UNIT-FND-002` trong verification nhưng không có tag trong mã, Then `RTM_TC_MISSING`.
  - Kiểm chứng: TC-UNIT-FND-008, TC-UNIT-FND-009
- **AC-F00-09** (REQ-F00-12)
  - Given `en.json` thiếu 1 key, hoặc `vi.json` có `{count}` mà `en.json` có `{n}`, hoặc key `Edit.Basic` sai quy ước, When `pnpm i18n:check`, Then thoát ≠ 0 với lỗi `KEY_PARITY`, `PLACEHOLDER_MISMATCH`, `KEY_FORMAT`. Với `locales/` hiện tại (766 key mỗi bên), thoát 0.
  - Kiểm chứng: TC-UNIT-FND-010, TC-UNIT-FND-011
- **AC-F00-10** (REQ-F00-13)
  - Given component `<button>Lưu</button>` và `<input placeholder="Tìm">`, When `pnpm lint`, Then báo 2 lỗi `no-literal-ui-strings`; `<button>{m.common_save()}</button>` không lỗi; chuỗi trong `*.test.ts` và `class=`, `data-*` không bị báo.
  - Kiểm chứng: TC-UNIT-FND-012
- **AC-F00-11** (REQ-F00-14)
  - Given thêm tạm crate GPL-3.0 (ví dụ `rexiv2`) vào một crate, When `cargo deny check licenses`, Then fail; gỡ ra thì pass. Given advisory high giả lập (fixture `advisory-db` cục bộ), Then `deny check advisories` fail.
  - Kiểm chứng: TC-INT-FND-005
- **AC-F00-12** (REQ-F00-15, REQ-F00-16)
  - Given `models.lock.json` có entry thiếu `licenses.dataset`, When `cargo run -p speclint -- models`, Then fail `MODEL_LICENSE_MISSING dataset`; entry `verdict: RED` → `MODEL_RED`; `YELLOW` + `ship: true` không có `approval` → `MODEL_UNAPPROVED`; `YELLOW` + `dev_only: true` không có approval → pass (chỉ cảnh báo); entry hợp lệ → pass. Với `--profile release`, entry `dev_only: true` bị liệt kê trong danh sách loại trừ và không xuất hiện trong `resources-manifest.json`.
  - Kiểm chứng: TC-UNIT-FND-013, TC-UNIT-FND-014
- **AC-F00-13** (REQ-F00-17)
  - Given spec giả `status: Approved`, When agent gọi Edit lên file đó trong Claude Code, Then hook trả `block` kèm thông điệp hướng dẫn `/change-new`; với `status: Draft` thì cho phép; có CHG Approved cùng spec trên nhánh thì cho phép, CHG Draft hoặc của spec khác thì vẫn chặn (CHG-0045).
  - Kiểm chứng: TC-INT-FND-006 (chạy script hook với JSON input mẫu)
- **AC-F00-14** (REQ-F00-18, REQ-F00-20)
  - Given nhánh `spike/f01-libraw`, When mở PR vào `main`, Then check `branch-policy` fail với thông điệp "spike không được merge"; PR title không khớp `^T-[A-Z]\d{2}-\d{2}: ` → check `pr-title` fail.
  - Kiểm chứng: TC-INT-FND-007
- **AC-F00-15** (REQ-F00-19)
  - Given máy WSL Ubuntu 24.04 sạch, When dev làm theo `02_DEV_ENV_WSL.md` rồi chạy `tools/dev-setup.sh --check`, Then in `OK` trong ≤ 60 phút tổng (2 dev khác nhau, ghi thời gian).
  - Kiểm chứng: TC-E2E-FND-001 (thủ công, ghi biên bản)
- **AC-F00-16** (REQ-F00-04, NFR budget)
  - Given cache nóng, When PR chỉ sửa 1 file Rust, Then tổng thời gian wall-clock của `pr.yml` ≤ 12 phút (p50 trên 10 lần chạy) và `spec-gate.yml` ≤ 3 phút.
  - Kiểm chứng: TC-PERF-FND-001

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Thời gian `pr.yml` (cache nóng) | ≤ 12 phút p50, ≤ 15 phút p95 | GitHub Actions run duration, 10 lần | TC-PERF-FND-001 |
| Thời gian `pr.yml` (cache lạnh) | ≤ 25 phút | 1 lần sau xóa cache | TC-PERF-FND-001 |
| `win-smoke` | ≤ 20 phút (ADR-009 mục tiêu release < 20 phút cho build) | Actions log | TC-PERF-FND-002 |
| `speclint check` toàn repo (54 spec + docs) | ≤ 10 s trên runner ubuntu-latest | `time` | TC-PERF-FND-003 |
| `pnpm i18n:check` | ≤ 5 s với 5.000 key | `time` | TC-PERF-FND-003 |
| Dựng môi trường dev | ≤ 60 phút (2 dev) | biên bản | TC-E2E-FND-001 |
| Tỷ lệ false-positive speclint | 0 trên 4 spec F00–F03 Draft (dogfooding) | chạy trên repo | TC-INT-FND-008 |
| RAM/VRAM | n/a (công cụ dev) | — | — |
| Độ chính xác màu | n/a | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- Không có UI sản phẩm mới. Cửa sổ trống của `literaw-app` hiển thị 1 chuỗi qua key `app.shell.placeholder.label` (vi/en) để dogfood i18n-check; không tooltip.
- **Quy ước key tooltip mà i18n-check áp dụng** lấy từ `05-ux/03_TOOLTIP_SYSTEM_SPEC.md` (`<module>.<tool>.<field>.{label, tooltip_short, tooltip_long, guide_anchor}`) vì `locales/*.json` hiện tại theo dạng này — xem Câu hỏi mở Q3 về xung đột với I18N-T04.
- Thông điệp lỗi công cụ CI viết tiếng Anh ngắn + mã lỗi ổn định (công cụ dev, không phải UI người dùng).
- A11y: n/a.

## 7. Dữ liệu & hợp đồng
- `contracts/ci/pr.yml`, `contracts/ci/spec-gate.yml` — bản nháp workflow.
- `contracts/speclint.rules.yaml` — tập rule, mã lỗi, mức độ, cấu hình RTM.
- `contracts/models.lock.schema.json` + `contracts/models.lock.example.json` — manifest model (JSON Schema draft 2020-12).
- `contracts/deny.toml` — cấu hình cargo-deny.
- `contracts/i18n-check.config.json` — cấu hình i18n-check.
- Mã lỗi công cụ (ổn định, dùng trong test): xem `speclint.rules.yaml`.

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: GitHub org/repo + quyền admin (TL); runner `windows-latest`; không phụ thuộc spec khác.
- Rủi ro: speclint quá nghiêm làm chậm viết spec (→ mức `warn` cho rule mới 1 sprint); CI chậm vượt 12 phút khi workspace lớn (→ sccache, tách job, `paths-filter`); Tauri 3.0 alpha bị kéo nhầm (→ ghim + `cargo deny bans`); các tài liệu nguồn mâu thuẫn tên file/đường dẫn (xem Q1–Q7).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q1 — Tên manifest model: `models.lock.json` (PROJECT_BRIEF v0.2, 02_AI_MODEL_LICENSE_MATRIX, 02_PACKAGING_WINDOWS) vs `models/models.lock.json` (01_REPO_STRUCTURE, 04_AI_SUBSYSTEM) vs `models/models.lock.json` (05_IMPLEMENTATION_MASTER_PLAN §5). Đề xuất: `models/models.lock.json` = **license + hash gate** (spec này); `models/models.lock.json` = registry runtime (SPEC-M02) sinh/kiểm chéo từ lock. — Tech Lead + AI Eng — D2 Sprint 0 → **Chốt 2026-12-17:** Theo đề xuất: `models/models.lock.json` là cổng license + hash (F00); registry runtime của SPEC-M02 sinh/kiểm chéo từ lock; các doc còn lại sửa theo.
- [x] Q2 — Tên workflow & đường dẫn công cụ không thống nhất: `pr.yml/nightly.yml` (09-devops/01) vs `ci.yml/ci-windows.yml/nightly-bench.yml` (01_REPO_STRUCTURE) vs `ci.yml/spec-gate.yml` (03_REPO_LAYOUT); `scripts/i18n-check.mjs` vs `tools/i18n-check/`; crate `literaw-golden` (CLAUDE.md, 01_CI_CD) vs `literaw-testkit` (01_REPO_STRUCTURE); `src-tauri/` (01_CI_CD, CLAUDE.md) vs `crates/literaw-app/` (01_REPO_STRUCTURE). Đề xuất theo spec này: `pr.yml` + `spec-gate.yml` + `nightly.yml` + `release.yml`; `tools/i18n-check`; `literaw-testkit`; `crates/literaw-app`. Cần cập nhật các doc còn lại. — Tech Lead — D2 Sprint 0 → **Chốt 2026-12-17:** Theo đề xuất: `pr.yml` + `spec-gate.yml` + `nightly.yml` + `release.yml`; `tools/i18n-check`; `literaw-testkit`; `crates/literaw-app`; doc còn lại sửa theo (Follow-ups).
- [x] Q3 — Quy ước key tooltip có 3 biến thể: `{label, tooltip_short, tooltip_long, guide_anchor}` (03_TOOLTIP_SYSTEM_SPEC + locales hiện tại) vs `.label/.tooltip.short/.tooltip.long/.guide` + regex `^[a-z]+(\.[a-zA-Z0-9]+)+$` (I18N-T04, cấm `_`) vs `tooltip.<tool>.title|body|shortcut` (01_CI_CD §2). Đề xuất giữ dạng hiện tại của locales và sửa I18N-T04 regex cho phép `_` ở segment cuối. — UX + BA — D3 Sprint 0 (trước SPEC-F05) → **Chốt 2026-12-17:** Giữ dạng hiện tại của locales `{label, tooltip_short, tooltip_long, guide_anchor}` (khớp Q-F05-01); sửa regex I18N-T04 cho phép `_` ở segment cuối.
- [x] Q4 — Phiên bản ghim trong `01_REPO_STRUCTURE.md` §3 lệch BOM/OSS catalog (wgpu 24 vs 31.0.1; rusqlite 0.32 vs 0.44; ed25519-dalek 2 vs 3; criterion 0.5 vs 0.8; edition 2021/`rust-version 1.85` vs CLAUDE.md "edition mới nhất"). Đề xuất: BOM là nguồn sự thật (PROJECT_BRIEF v0.2) → F00 chỉ khai báo dependency thực dùng ở Sprint 0; phiên bản crate khác chốt trong spec dùng nó. Cần TL chốt channel Rust + edition. — Tech Lead — D1 Sprint 0 → **Chốt 2026-12-17:** BOM là nguồn sự thật; F00 chỉ khai báo dependency thực dùng ở Sprint 0, phiên bản khác chốt trong spec dùng nó; Rust ghim toolchain 1.97.0 (đang dùng), edition mới nhất đã hỗ trợ; sửa `01_REPO_STRUCTURE` §3.
- [x] Q5 — Quy ước commit: Conventional Commits + commitlint/lefthook (03_CODING_STANDARDS §4) vs tiêu đề `T-xxx-nn: mô tả` (CLAUDE.md). Đề xuất: **PR title** `T-…: …` (squash-merge dùng PR title), commit trong nhánh tự do; footer `Refs: T-…`. `lefthook` chưa có trong BOM/OSS catalog → cần license gate trước khi dùng (hoặc dùng hook Git thuần). — Tech Lead — D2 Sprint 0 → **Chốt 2026-12-17:** PR title `T-…: …` (squash-merge), commit nhánh tự do, footer `Refs: T-…`; dùng hook Git thuần (đã có trong `tools/hooks`), không thêm `lefthook`.
- [x] Q6 — RTM (`04_RTM.md`) chưa có cột `SPEC`; RTM check cần nguồn ánh xạ FR→SPEC. Đề xuất: speclint lấy từ `refs.fr` trong front-matter spec và **sinh** cột SPEC vào RTM (không sửa tay). — BA + QA — D5 Sprint 0 → **Chốt 2026-12-17:** speclint lấy từ `refs.fr` trong front-matter spec và sinh cột SPEC vào RTM (không sửa tay).
- [x] Q7 — License npm: `11-legal/01_THIRD_PARTY_LICENSES.md` đề xuất `license-checker --onlyAllow` nhưng công cụ chưa có trong BOM/OSS catalog. Có đưa vào F00 (job `web`) hay để SPEC-D07? — QA/Release + Legal — D3 Sprint 0 → **Chốt 2026-12-17:** Không đưa vào F00; giao SPEC-D07 (notices/SBOM) làm kiểm tra license npm bằng công cụ dev-only qua license gate. F00 giữ `pnpm audit` + `cargo deny`.
- [x] Q8 — Coverage gate: 01_CI_CD đặt `core ≥ 80%`, `colorsci ≥ 90%` (crate `colorsci` không tồn tại; tên đúng `literaw-color`) và dùng Codecov (dịch vụ ngoài, cần token). F00 chỉ thu số liệu; xác nhận khi nào bật gate và có dùng Codecov không. — QA — Sprint 2 → **Chốt 2026-12-17:** F00 chỉ thu số liệu coverage (cargo-llvm-cov, artifact, không Codecov/không token ngoài). Gate bật ở Sprint 2 sau khi có baseline; tên crate đúng `literaw-color`.
