---
id: PLAN-F00
spec: SPEC-F00
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-F00

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline-first | ✔ | Công cụ chạy cục bộ/CI; không thêm network vào app. Codecov (nếu dùng) chỉ ở CI — Q8 |
| 2 Không phá hủy | n/a | Không đụng ảnh |
| 3 Hiệu năng | ✔ | Ngân sách thời gian CI (§5 spec); harness bench để SPEC sau (IMP-FND-009) |
| 4 Màu | n/a | |
| 5 i18n | ✔ | `i18n-check` + ESLint `no-literal-ui-strings` là hiện thực trực tiếp của 5.1 |
| 6 Tooltip | ✔ (một phần) | Kiểm trường tooltip trong locale; kiểm "mọi control có key" cần component (SPEC-F05/U05) — F00 để rule ở mức `warn` |
| 7 Thẩm mỹ | n/a | |
| 8 License gate | ✔ | `cargo-deny` + `models.lock.json` gate; npm license — Q7 |
| 9 Clean-room | ✔ | Không tham chiếu mã GPL/AGPL; speclint tự viết |
| 10 Test-first | ✔ | Fixtures good/bad viết trước cho speclint/i18n-check |
| 11 A11y | n/a | |
| 12 Bảo mật | ✔ | CI không chạy self-hosted cho PR fork; secrets chỉ ở Environments; hook chặn `git push --force` |
| 13 Quy trình | ✔ | Spec-gate thực thi 13.1 (khóa spec Approved, chặn merge spike) |

## 2. Thiết kế
### 2.1 Thành phần
```mermaid
flowchart LR
  subgraph Repo
    S[specs/**] --> SL[tools/speclint (Rust bin)]
    D[docs/03-requirements/*] --> SL
    C[crates/** + ui/src/**] -->|TC tags| SL
    L[locales/*.json] --> IC[tools/i18n-check (TS)]
    U[ui/src/**] --> ES[ESLint rule no-literal-ui-strings]
    M[models/models.lock.json] --> SL
    K[Cargo.lock] --> CD[cargo-deny]
  end
  SL -->|check / rtm / models| GATE[spec-gate.yml]
  IC --> GATE
  ES --> PR[pr.yml: web]
  CD --> PR2[pr.yml: deny]
  GATE & PR & PR2 --> BP[Branch protection main]
```
### 2.2 `tools/speclint` (Rust, crate `speclint`, member workspace)
- Subcommands: `check [paths]`, `rtm [--mode warn|enforce]`, `models [--profile dev|release] [--emit resources-manifest.json]`, `locked --base <ref>` (phát hiện sửa spec bị khóa), `ci-lint` (rule toolchain-pinned cho workflow).
- Parse: front-matter YAML (`serde_yaml`? — **không có trong BOM**; phương án: parser YAML tối giản tự viết cho front-matter phẳng + list, hoặc thêm `serde_yaml`/`serde_norway` qua license gate → quyết trong T-F00-07), Markdown bảng + heading bằng `pulldown-cmark` (**ngoài BOM**, MIT — qua `cargo deny` + cập nhật BOM) hoặc regex theo dòng. Mặc định: **regex theo dòng** cho Sprint 0 (đủ cho template cố định), không thêm dependency.
- Nguồn ID: `FR-` từ `01_SRS_FUNCTIONAL.md`; `NFR-` từ `02_NFR.md`; `US-` từ `03_USER_STORIES.md`; `ADR-` từ tên file `adr/`; `RISK-/BLK-` từ `05_RISK_BLOCKER_REGISTER.md`; `IMP-` từ `04_IMPLEMENTATION_PLAN.md`; `REQ/AC/T-` từ chính specs; `TC-` từ specs + `08-qa/*` + tag trong mã. Bảng nguồn khai báo trong `speclint.rules.yaml` (`id_sources`), không hardcode.
- Đầu ra: text (người đọc) + `--format sarif|json` (annotation PR qua `github/codeql-action/upload-sarif` — tùy chọn).
- RTM: đọc `refs.fr` các spec → ánh xạ FR→SPEC; đọc bảng SRS (cột Ưu tiên, Release) → tập FR(M, MVP); sinh `docs/03-requirements/04_RTM.generated.md` (bảng FR | SPEC | TC) thay vì sửa tay `04_RTM.md` (Q6).
- `locked`: `git diff --name-only <base>...HEAD` → với mỗi `spec.md` bị sửa, đọc `status` ở **base**; nếu ≥ Approved và không có CHG mới tham chiếu `spec:` tương ứng → `SPEC_LOCKED`.

### 2.3 `tools/i18n-check` (TypeScript, Node 22, chạy bằng `pnpm i18n:check`)
- Flatten JSON lồng → tập key; so parity; trích placeholder `\{[a-zA-Z0-9_]+\}` và ICU plural đơn giản; regex key từ config; với mọi node có `label` → yêu cầu đủ `tooltipFields` (cấu hình).
- Quét mã: `m.<key>()` (Paraglide) / `t('<key>')` / `data-help-key="<key>"` → key phải tồn tại (rule `KEY_UNKNOWN`), key không dùng → cảnh báo `KEY_UNUSED` (không fail ở Sprint 0 vì UI chưa có).
- Lý do TS: chạy cùng toolchain UI, Haiku/Sonnet dễ bảo trì; không thêm dependency ngoài `typescript`/`tsx` (dev-only, MIT).

### 2.4 ESLint rule `no-literal-ui-strings`
- Plugin cục bộ `ui/eslint-rules/no-literal-ui-strings.js` dùng AST của `eslint-plugin-svelte` (**ngoài BOM**, MIT — qua license gate; là devDependency chuẩn của `svelte-check`/ESLint flat config). Bắt text node không rỗng (trừ ký tự dấu câu/số/emoji-free whitelist), thuộc tính `title|aria-label|placeholder|alt|label`. Ngoại lệ: file `*.test.ts`, `*.stories.*`, comment `// i18n-ignore-next-line` (cần lý do).

### 2.5 License gate model
- `models/models.lock.json` (schema `contracts/models.lock.schema.json`): mỗi model có `licenses.{code,weights,dataset}` (SPDX hoặc `LicenseRef-*` + `evidence[]` URL), `verdict` GREEN/YELLOW/RED, `approval{by,on,ref}`, `sha256`, `source`, `ship`, `dev_only`.
- Kiểm thêm: `sha256` 64 hex; `notice_files` tồn tại trong `models/LICENSES/<id>/`; `evidence` không rỗng cho mỗi license.
- Đồng bộ với `01_THIRD_PARTY_LICENSES.md` checklist 6 điểm: (1)(2)(3) licenses, (4) `commercial`, (5) `sha256`+`source`, (6) `approval`.

### 2.6 CI
- `pr.yml`: fmt · clippy · test (nextest) · web (pnpm lint/check/vitest/i18n) · deny · win-smoke (`cargo check --workspace --locked` trên windows-latest; build NSIS chưa ký là **job tùy chọn** `workflow_dispatch` để không vượt 12 phút).
- `spec-gate.yml`: speclint check · speclint locked · speclint rtm · speclint models · pr-title · branch-policy · ci-lint.
- Toolchain: action đọc `rust-toolchain.toml` (rustup tự cài khi `cargo` chạy) — bỏ `dtolnay/rust-toolchain@stable`.
- Cache: `Swatinem/rust-cache@v2` + `mozilla-actions/sccache-action`; pnpm store cache.
- `paths-filter`: chỉ docs/specs đổi → bỏ qua build Rust/Windows (tiết kiệm phút).
- Bản nháp: `contracts/ci/*.yml`. Phiên bản action (v4/v2…) xác nhận khi dựng (T-F00-05).

### 2.7 Claude Code
- `.claude/agents/{spec-writer,implementer-rust,implementer-ui,test-writer,reviewer,i18n-translator}.md` theo `03_REPO_LAYOUT_FOR_SPECS.md` §4 (đối chiếu frontmatter thực tế của phiên bản Claude Code khi dựng).
- `.claude/settings.json` hooks: `PreToolUse(Edit|Write)` → `tools/hooks/guard-approved-spec.sh` (đọc JSON stdin, `status` từ front-matter); `PreToolUse(Bash)` chặn `git push --force`, `rm -rf` ngoài workspace; `PostToolUse` fmt; `Stop` → `cargo nextest run -q` (crate đã đổi) + `speclint check --quick`.

### 2.8 Phương án đã cân nhắc
| Quyết định | Chọn | Loại | Lý do |
|---|---|---|---|
| speclint ngôn ngữ | Rust bin trong workspace | Python script | 1 toolchain, test bằng nextest, CLAUDE.md đã quy định `cargo run -p speclint` |
| i18n-check | TS | Rust | Gần UI, cùng parser Paraglide sau này |
| Spec tool | Tự viết, lấy artefact Spec Kit/OpenSpec | Cài spec-kit CLI | Spec Kit (MIT) dùng như khung lệnh agent; kiểm tra CI cần rule riêng (EARS, RTM, model gate) |
| ADR | Không cần ADR mới | — | F00 thực thi ADR-001/002/003/008/009 sẵn có |

## 3. Contracts
- `contracts/ci/pr.yml`, `contracts/ci/spec-gate.yml` (workflow nháp)
- `contracts/speclint.rules.yaml` (rule, mã lỗi, nguồn ID, RTM)
- `contracts/models.lock.schema.json`, `contracts/models.lock.example.json`
- `contracts/deny.toml`
- `contracts/i18n-check.config.json`
- IPC/WGSL: không có.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | speclint rule (front-matter, template, ID, link, EARS, REQ↔AC↔TC, open questions, RTM, models, ci-lint) với fixtures good/bad; i18n-check (parity, placeholder, key format, tooltip fields); ESLint rule (RuleTester) | TC-UNIT-FND-001…014 |
| Property | i18n-check: hoán vị thứ tự key / lồng-phẳng tương đương → cùng kết quả (fast-check? **ngoài BOM** → dùng bảng case tay) | TC-UNIT-FND-011 |
| Integration | `cargo check` workspace, không vòng phụ thuộc; PR canary 4 lỗi; `deny` với crate GPL tạm; spec locked với git repo tạm; hook guard; branch-policy/pr-title | TC-INT-FND-001…008 |
| E2E | Dựng môi trường WSL sạch theo doc (thủ công, 2 dev) | TC-E2E-FND-001 |
| Perf | Thời gian `pr.yml`/`spec-gate.yml`, speclint, i18n-check | TC-PERF-FND-001…003 |
| Golden | n/a | — |
| Dogfood | speclint chạy trên SPEC-F00…F03 (Draft) không false-positive | TC-INT-FND-008 |

## 5. Rollout
- Ngày 1: repo + skeleton + `pr.yml` tối thiểu (fmt/clippy/test) để có "CI xanh" sớm; Ngày 2: deny, web, win-smoke, spec-gate ở mức `warn` cho rule mới; sau khi 4 spec F00–F03 qua speclint sạch → chuyển `error`.
- RTM `warn` đến hết Sprint 2, `enforce` từ Sprint 3 (TL bật trong `speclint.rules.yaml`).
- Branch protection bật sau khi `pr.yml` xanh trên `main` ≥ 3 lần liên tiếp.
- Không migration dữ liệu; không feature flag sản phẩm.

## 6. Rủi ro & spike
| Rủi ro | Xác suất/Tác động | Giảm thiểu |
|---|---|---|
| Rule speclint gây cản trở (false positive) | TB/TB | Mức `warn` → `error` theo lộ trình; escape `<!-- speclint-disable RULE reason -->` có lý do, đếm trong báo cáo |
| CI > 12 phút | TB/TB | paths-filter, sccache, tách `win-smoke` khỏi critical path (không `needs` dài) |
| Tauri 3 alpha bị kéo do `^` sai | Thấp/Cao | `deny.toml [bans]` chặn `tauri >=3`; `cargo tree` check trong TC-INT-FND-001 |
| WebKitGTK deps làm clippy Linux nặng | TB/Thấp | apt cache; `--exclude literaw-app` trong job test core, clippy riêng app |
| Tài liệu nguồn lệch (Q1–Q8) | Cao/TB | Giải quyết trong D1–D3 Sprint 0; speclint `id_sources` cấu hình được |
| Dependency ngoài BOM cho công cụ (serde_yaml, pulldown-cmark, eslint-plugin-svelte, tsx) | Cao/Thấp | Dev-only, license MIT/Apache; thêm vào BOM mục 17 "Test/Tooling" qua PR riêng có `cargo deny` |
Không cần spike.
