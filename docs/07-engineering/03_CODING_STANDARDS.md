# 03 — Coding Standards

- **Mục đích:** Chuẩn mã nguồn, review, commit, branching, PR cho Rust, TS/Svelte, WGSL.
- **Phạm vi:** Mọi contributor.
- **Chủ sở hữu:** Tech Lead
- **Trạng thái:** Draft
- **Liên kết:** [01_REPO_STRUCTURE](01_REPO_STRUCTURE.md), `08-qa`

## 1. Rust
### 1.1 Công cụ
- `rustfmt` (`rustfmt.toml`: `max_width=100`, `imports_granularity="Crate"`, `group_imports="StdExternalCrate"` — cần nightly fmt cho 2 key này, dùng `cargo +nightly fmt` trong CI job riêng hoặc bỏ nếu không).
- **Clippy:** `all` + subset `pedantic`. Bật cảnh báo, CI chạy `-D warnings`. Các lint pedantic **tắt** vì gây ồn: `module_name_repetitions`, `must_use_candidate`, `missing_errors_doc` (chỉ bắt buộc ở API công khai của crate `literaw-core`/`io`), `cast_precision_loss`/`cast_possible_truncation` (cho phép trong crate ảnh nếu có comment `// SAFETY-CAST: lý do` hoặc dùng helper `cast::*`).
- **Cấm:** `unwrap()`, `dbg!`, `println!` (dùng `tracing`), `todo!` ở nhánh main.
- `cargo deny` (license allowlist: MIT/Apache-2.0/BSD/ISC/MPL-2.0/LGPL-2.1 cho LibRaw/rawler theo ngoại lệ; cấm GPL/AGPL), `cargo audit`.
### 1.2 Xử lý lỗi
- Thư viện (`literaw-*`): `thiserror`, enum lỗi theo crate, `#[non_exhaustive]` cho enum công khai; **không** `Box<dyn Error>` trong API.
- `anyhow` chỉ trong `literaw-app` và `tools/`; thêm ngữ cảnh `.context("...")`.
- Biên IPC: ánh xạ sang `IpcError` với `code` ổn định (05_API_CONTRACTS). Panic không đi qua IPC.
- Không nuốt lỗi: `let _ = ` chỉ khi có comment lý do.
### 1.3 Unsafe & FFI
- Mặc định `#![forbid(unsafe_code)]`; crate được phép unsafe liệt kê ở 01_REPO_STRUCTURE §2 với `#![deny(unsafe_op_in_unsafe_fn)]`.
- Mỗi khối `unsafe` có comment `// SAFETY:` chứng minh bất biến (con trỏ hợp lệ, độ dài, lifetime, thread-safety).
- Bọc FFI thành **RAII type** (`struct LibRawProcessor(*mut libraw_data_t)` + `Drop`), `Send` nhưng **không** `Sync` trừ khi chứng minh; không để raw pointer lộ ra ngoài crate.
- Kiểm biên: mọi buffer từ C++ copy hoặc `slice::from_raw_parts` sau khi kiểm `len`; mọi mã lỗi C trả về → `Result`.
- Test FFI chạy dưới `miri` (không được cho FFI) → thay bằng **AddressSanitizer** job nightly Linux + fuzz `cargo-fuzz` cho parser.
- `catch_unwind` ở biên callback C → Rust nếu có.
### 1.4 Khác
- Đặt tên: kiểu `UpperCamelCase`, hàm `snake_case`, hằng `SCREAMING_SNAKE`; đơn vị trong tên (`temp_k`, `size_px`, `dur_ms`).
- Public API có doc `///` + ví dụ; module `//!` mô tả.
- Hàm ≤ ~60 dòng (hướng dẫn mềm), tuần tự hóa serde `#[serde(deny_unknown_fields)]` cho schema **người dùng ghi** ngoại trừ sidecar (giữ trường lạ).
- Async: không giữ lock `std::sync::Mutex` xuyên `.await`; CPU nặng → `spawn_blocking`/rayon. Hủy: nhận `CancellationToken`.
- Log: `tracing` (`error/warn/info/debug/trace`), span cho job; không log đường dẫn đầy đủ ở mức info.
- Hiệu năng: tránh cấp phát trong vòng nóng; dùng `bytemuck` cho POD; kiểm tra bằng criterion trước khi tối ưu.

## 2. TypeScript / Svelte
- `strict: true`, `noUncheckedIndexedAccess`, không `any` (dùng `unknown` + type guard).
- ESLint (`eslint-plugin-svelte`, `@typescript-eslint`, `eslint-plugin-no-unsanitized`) + Prettier (`singleQuote`, `printWidth 100`, plugin svelte). CI `pnpm lint`.
- **Quy tắc không chuỗi cứng (`no-hardcoded-strings`):** Mọi chuỗi hiển thị cho người dùng (text node, `title`, `aria-label`, `placeholder`, tooltip, toast) phải qua `m.<key>()` (Paraglide). Rule ESLint tùy chỉnh `literaw/no-literal-ui-strings`: cấm literal chứa chữ cái trong template của `.svelte` (ngoại lệ: danh sách trắng ký hiệu/đơn vị `%`, `px`, `K`, `°`, tên riêng thương hiệu) và `aria-*`. Ngoại lệ dùng `<!-- i18n-ignore: lý do -->`.
- Mỗi tool/param mới **bắt buộc** khai báo đủ khóa tooltip (`name, short, detail, tip`) ở **cả** `vi.json` và `en.json` — kiểm bởi `i18n-check` (fail CI).
- Cấu trúc component: một component ≤ 250 dòng; logic tách `.svelte.ts` module; không gọi `invoke()` trực tiếp trong component → qua `lib/ipc/*` (typed wrappers sinh từ 05_API_CONTRACTS).
- Cập nhật tần suất cao (slider): throttle bằng `requestAnimationFrame`; không tạo object mới mỗi frame; không lưu pixel trong state Svelte.
- A11y: mọi control có label; điều hướng bàn phím; `prefers-reduced-motion`; tương phản WCAG AA (≥ 4.5:1); focus ring rõ.
- CSS: biến theme (CSS custom properties), không hardcode màu; font Be Vietnam Pro cục bộ; đơn vị `rem`.
- Test: Vitest cho logic, Testing Library cho component (kiểm tooltip hiển thị khi hover/focus, i18n chuyển vi↔en), Playwright cho e2e.

## 3. WGSL
- Tên file `snake_case.wgsl`, một entry point chính/file, `// @node N08` comment đầu file; đồng bộ với bảng 02_IMAGE_PIPELINE.
- Quy ước: `@workgroup_size(8,8,1)` cho image op (tối đa 16×16 nếu cần), tile shared memory ≤ 16 KB; không branch phân kỳ trong vòng nóng; ưu tiên `textureLoad` và `array<vec4<f32>>`.
- Uniform: struct `Params` căn 16 byte, sinh từ Rust bằng `encase`/`bytemuck`; **không** hard-code số magic: dùng `override` constants.
- Toán: làm việc `f32` trong shader, lưu `rgba16float`; chặn NaN/Inf: `max(x, 0.0)` ở các hàm `pow/log`; epsilon `1e-6`.
- Mọi shader phải có **test tham chiếu CPU** (hàm Rust tương đương, tolerance định nghĩa) và golden test.
- Kiểm tra bằng `naga` ở build.rs (validate + reflect) — lỗi shader = lỗi biên dịch.

## 4. Commit convention (Conventional Commits)
`<type>(<scope>): <mô tả ngắn, mệnh lệnh, không chấm cuối>`
- type: `feat, fix, perf, refactor, docs, test, build, ci, chore, revert, style`
- scope: tên crate/khu vực: `core, raw, gpu, color, ai, retouch, preset, io, app, ui, i18n, guide, installer, ci, docs`
- Phá vỡ tương thích: `feat(io)!:` + footer `BREAKING CHANGE: ...` (ví dụ đổi schema sidecar).
- Tham chiếu: footer `Refs: IMP-GPU-012` / `Closes #123`.
- Kiểm bằng `commitlint` (pnpm) + hook `lefthook` (pre-commit: fmt, clippy nhanh, eslint; commit-msg: commitlint).
Ví dụ: `feat(retouch): add neutral-gray D&B auto layer` / `fix(raw): handle X-Trans black level per cfa channel`.

## 5. Branching (trunk-based + release branches)
```mermaid
gitGraph
  commit id: "main"
  branch feature/imp-gpu-012
  commit id: "feat"
  checkout main
  merge feature/imp-gpu-012
  branch release/1.0
  commit id: "rc1"
  checkout main
  commit id: "next"
  checkout release/1.0
  commit id: "fix"
  commit id: "v1.0.0" tag: "v1.0.0"
```
- `main` luôn xanh (CI đủ), deploy được. Nhánh feature sống ≤ 3 ngày; tính năng dở dang giấu sau **feature flag** (cargo feature/runtime flag).
- Tên nhánh: `feat/imp-xxx-mô-tả`, `fix/…`, `chore/…`. Squash-merge, tiêu đề PR = commit convention.
- `release/x.y` cắt từ main khi feature-freeze (đầu Phase 6/7); chỉ cherry-pick bugfix; tag `vX.Y.Z` kích hoạt `release.yml`.
- Version: SemVer; changelog tự sinh (`git-cliff`).
- Bảo vệ `main`: ≥ 1 review, CI pass (fmt/clippy/test/lint/i18n-check/windows build), không force-push.

## 6. Code review checklist
- [ ] Đúng yêu cầu/IMP/ADR; phạm vi PR nhỏ (< 600 dòng thay đổi logic).
- [ ] Có test (unit/golden/proptest) mới hoặc cập nhật; test chạy ổn định, không flaky.
- [ ] Không `unwrap`, không `unsafe` mới thiếu `SAFETY`; lỗi có ngữ cảnh.
- [ ] Hiệu năng: không cấp phát trong vòng nóng; benchmark nếu chạm node nóng; bộ nhớ trong ngân sách (02 §7).
- [ ] Hủy được (cancellation) cho tác vụ dài; không chặn main thread/tokio.
- [ ] GPU: validate limits, không hardcode workgroup, có CPU/ref test.
- [ ] i18n: không chuỗi cứng; đủ vi+en; tooltip đủ 4 trường.
- [ ] A11y & UX: focus, phím tắt, trạng thái loading/error rỗng.
- [ ] Bảo mật/riêng tư: không log dữ liệu nhạy cảm; permission Tauri tối thiểu; parse có giới hạn.
- [ ] Tương thích dữ liệu: schema đổi → migration + fixture + CHANGELOG.
- [ ] Tài liệu: cập nhật doc/ADR/05_API_CONTRACTS nếu đổi API; `THIRD_PARTY_NOTICES` nếu thêm dependency.
- [ ] License dependency/model qua gate.

## 7. PR template (`.github/PULL_REQUEST_TEMPLATE.md`)
```markdown
## Mô tả
<!-- Thay đổi gì, vì sao. Liên kết IMP/FR/ADR. -->
Refs: IMP-XXX-000

## Loại thay đổi
- [ ] feat  - [ ] fix  - [ ] perf  - [ ] refactor  - [ ] docs  - [ ] test  - [ ] build/ci

## Cách kiểm thử
<!-- Lệnh đã chạy, ảnh mẫu, kết quả golden/benchmark -->

## Ảnh/GIF (UI) — vi & en

## Checklist
- [ ] fmt + clippy + test pass cục bộ
- [ ] Test mới/cập nhật
- [ ] i18n vi + en + tooltip đầy đủ
- [ ] Không ảnh hưởng ngân sách RAM/VRAM (đính kèm số đo nếu chạm pipeline)
- [ ] Migration/schema (nếu có) + fixture
- [ ] Docs/ADR/API contract cập nhật
- [ ] Đã tự review diff
```
