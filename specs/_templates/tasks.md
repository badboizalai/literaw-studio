---
id: TASKS-000
spec: SPEC-000
status: Draft
---
# Tasks — SPEC-000

Định dạng mỗi task (1 task = 1 PR nhỏ, ≤ 1 ngày agent, ≤ ~400 dòng diff):

## T-000-01 — <tiêu đề ngắn>
- **Refs:** REQ-000-01, AC-000-01, IMP-xxx-nnn
- **Depends:** — (hoặc T-000-00)
- **Files (phạm vi được sửa):** crates/…, src/…
- **Mô tả:** …
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-XXX-nnn (mô tả test cần viết)
- **DoD:**
  - [ ] Code + test xanh (`cargo test`/`pnpm test`)
  - [ ] fmt, clippy -D warnings, lint sạch
  - [ ] i18n vi+en, tooltip key (nếu có UI)
  - [ ] RTM + verification.md cập nhật
  - [ ] Không sửa spec Approved
  - [ ] Benchmark trong budget (nếu liên quan)
- **Trạng thái:** Todo | Doing | Review | Done
- **Chi phí agent (ghi sau):** tokens/thời gian
