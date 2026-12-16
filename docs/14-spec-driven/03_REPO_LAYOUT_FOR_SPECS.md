# 03 — Bố cục repo cho Specs, Agents, Hooks, CI

| Mục | Nội dung |
|---|---|
| Trạng thái | Draft v0.1 |
| Liên quan | 01_SDD_METHODOLOGY.md, ../07-engineering/01_REPO_STRUCTURE.md |

> Frontmatter của subagent/skill/hook thay đổi theo phiên bản Claude Code; các trường `model`, `effort`, `tools` dưới đây là đề xuất, cần đối chiếu https://code.claude.com/docs/en/subagents khi dựng repo.

## 1. Cây thư mục
```
/CLAUDE.md                      # luật ngắn cho agent
/specs/
  constitution.md               # bất biến
  _templates/                   # spec, plan, tasks, verification, change-proposal, adr
  features/SPEC-001-open-raw/
    spec.md  plan.md  tasks.md  verification.md
    contracts/                  # *.schema.json, ipc.d.ts (sinh), params.wgsl.md
  changes/CHG-0007-xtrans-fix/  # proposal.md + delta spec + tasks.md
  changes/archive/
/docs/04-architecture/adr/      # ADR-nnn (MADR)
/.claude/agents/*.md  /.claude/commands/*.md  /.claude/settings.json
/tools/speclint/                # script kiểm tra (Rust bin hoặc Python)
/.github/workflows/{ci.yml,spec-gate.yml,release.yml}
```
Quy ước ID: `SPEC-nnn` (feature), `CHG-nnnn` (change), `T-<SPEC>-nn` (task, trỏ về `IMP-xxx` trong 04_IMPLEMENTATION_PLAN nếu có), `AC-<SPEC>-nn` (acceptance), `REQ-<SPEC>-nn` (EARS).

## 2. Contracts
- JSON Schema sinh từ Rust bằng `schemars` (sidecar `.literaw.json`, preset, settings) → `contracts/*.schema.json`, commit vào repo; CI so sánh bản sinh với bản commit.
- IPC Tauri: `tauri-specta` sinh `bindings.ts`; CI fail nếu lệch.
- WGSL param structs: tài liệu `params.wgsl.md` + test kiểm tra kích thước/alignment struct Rust (`bytemuck`) khớp WGSL.
- i18n: `locales/vi.json` là chuẩn, `en.json` phải đủ key.

## 3. Đề xuất `/CLAUDE.md`
Xem file `/CLAUDE.md` ở gốc (bản nháp).

## 4. Đề xuất `.claude/agents/`
```markdown
# .claude/agents/spec-writer.md
---
name: spec-writer
description: Viết/sửa spec.md, plan.md từ FR/US; dùng khi cần spec mới hoặc delta.
model: opus
effort: high
tools: Read, Grep, Glob, Edit, Write, WebFetch
---
Bạn viết spec theo specs/_templates. Mọi yêu cầu dùng EARS và trỏ FR/US/NFR. Không viết code. Không sửa spec Approved: tạo change proposal.
```
```markdown
# .claude/agents/implementer-rust.md
---
name: implementer-rust
description: Hiện thực task Rust/WGSL trong tasks.md (test trước cho toán lõi).
model: sonnet
effort: medium     # high cho GPU/color/RAW
tools: Read, Grep, Glob, Edit, Write, Bash
---
Chỉ làm đúng 1 task ID. Viết test trước (proptest/golden). Kết thúc: cargo fmt, clippy -D warnings, cargo test xanh, cập nhật RTM + tasks.md.
```
```markdown
# .claude/agents/implementer-ui.md
---
name: implementer-ui
description: Hiện thực UI Svelte/TS + i18n + tooltip theo spec.
model: sonnet
effort: medium
tools: Read, Grep, Glob, Edit, Write, Bash
---
Không hardcode chuỗi: dùng key i18n (vi trước, en cùng PR). Mọi control có tooltip key. Chạy pnpm check, vitest, lint a11y.
```
```markdown
# .claude/agents/test-writer.md
---
name: test-writer
description: Viết test boilerplate (unit, snapshot insta, Vitest, bước cucumber) từ Given/When/Then.
model: haiku
effort: low
tools: Read, Grep, Glob, Edit, Write, Bash
---
Chỉ thêm test; không sửa code sản phẩm. Mỗi AC có ≥1 test mang tag TC-ID.
```
```markdown
# .claude/agents/reviewer.md
---
name: reviewer
description: Review diff theo spec + constitution; kiểm tra traceability, hiệu năng, an toàn dữ liệu.
model: opus
effort: high
tools: Read, Grep, Glob, Bash
---
Chỉ đọc. Xuất danh sách: lỗi chặn / nên sửa / nit; đối chiếu AC, NFR budget, constitution.
```
```markdown
# .claude/agents/i18n-translator.md
---
name: i18n-translator
description: Dịch/kiểm tra key vi↔en, thuật ngữ ảnh; không đổi key.
model: haiku
effort: low
tools: Read, Grep, Edit
---
Theo glossary docs (thuật ngữ nhiếp ảnh). Giữ placeholder {name}, ICU plural. Văn phong ngắn, tự nhiên.
```

## 5. Commands / Skills đề xuất
| Tên | Việc | Model |
|---|---|---|
| `/spec-new <tên>` | tạo SPEC-nnn từ template, điền FR/US | opus |
| `/spec-plan <SPEC>` | sinh plan.md + contracts | opus |
| `/spec-tasks <SPEC>` | tách tasks.md có routing | opus |
| `/spec-analyze <SPEC>` | kiểm tra nhất quán spec↔plan↔tasks↔RTM | opus |
| `/task-run <T-ID>` | gọi implementer phù hợp | theo task |
| `/spec-verify <SPEC>` | chạy test, điền verification.md | sonnet |
| `/change-new` | tạo CHG + delta | opus |
Skill (đóng gói tri thức): `ears-writing`, `golden-image-testing`, `wgsl-conventions`, `i18n-rules`.

## 6. Hooks (`.claude/settings.json`)
- `Stop`: chạy `cargo test -q --workspace` (nhanh) + `speclint --quick`; fail → báo agent tiếp tục.
- `PostToolUse` (Edit/Write `*.rs`): `cargo fmt`; (`*.svelte|ts`): `prettier`.
- `PreToolUse` (Edit/Write): script chặn sửa `specs/features/**/spec.md` khi status = Approved/Implementing/Done (trừ thư mục `changes/`).
- `PreToolUse` (Bash): chặn `git push --force`, `rm -rf` ngoài workspace.
- `UserPromptSubmit`: nhắc ID task đang mở (tùy chọn).

## 7. CI jobs
| Job | Nội dung | Chặn merge |
|---|---|---|
| `fmt-lint` | rustfmt, clippy -D warnings, eslint, svelte-check | Có |
| `test-core` | cargo test, nextest, proptest | Có |
| `golden` | golden image ΔE2000/SSIM (CPU/WARP) | Có |
| `bench` | criterion vs baseline, fail nếu > +10% | Có (nhánh main) |
| `ui-test` | Vitest + Playwright/tauri-driver (windows-latest) | Có |
| `spec-gate` | speclint: front-matter, ID, link, RTM, i18n, delta | Có |
| `contracts` | schemars/tauri-specta sinh lại và diff | Có |
| `license` | cargo-deny + model license manifest | Có |
| `build-win` | NSIS installer artifact | Release |
