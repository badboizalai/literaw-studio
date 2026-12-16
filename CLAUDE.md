# CLAUDE.md — LiteRAW Studio (bản nháp cho repo code)

Ứng dụng Windows chỉnh ảnh RAW + retouch chân dung. Rust core + wgpu + ONNX Runtime + Tauri v2 + Svelte 5/TS. Phát triển trên WSL Ubuntu 24.04. UI mặc định tiếng Việt, có English.

## Đọc trước khi làm
1. `specs/constitution.md` (bất biến) · 2. spec/plan/tasks của tính năng trong `specs/features/SPEC-xxx-*/` · 3. `docs/PROJECT_BRIEF.md` khi cần bối cảnh.
Không đọc toàn bộ `docs/`; chỉ tệp liên quan tới task.

## Lệnh
- `cargo fmt --all` · `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo nextest run --workspace` (hoặc `cargo test`) · `cargo bench -p <crate>`
- Golden: `cargo test -p literaw-golden` (không dùng `INSTA_UPDATE`/regenerate để ép xanh)
- UI: `pnpm install` · `pnpm check` · `pnpm test` (Vitest) · `pnpm tauri dev` · E2E: `pnpm e2e`
- Spec gate: `cargo run -p speclint` · i18n: `pnpm i18n:check` · Contracts: `cargo run -p gen-contracts && git diff --exit-code`
- Build installer: CI `windows-latest` (NSIS); dev tham khảo `cargo xwin build --release`.

## Quy ước
- Rust: edition mới nhất, `thiserror` cho lỗi thư viện, `anyhow` ở biên; không `unwrap()` trong code sản phẩm; `unsafe` cần chú thích `// SAFETY:`.
- Pipeline ảnh: float linear scene-referred; tham số node là struct có `serde` + `schemars` + `bytemuck` (WGSL).
- IPC: `tauri-specta`; không viết tay kiểu TS cho command.
- UI: Svelte 5 runes; **không hardcode chuỗi** — dùng key i18n (`locales/vi.json` trước, `en.json` cùng PR); mỗi control có `tooltip.*`.
- Test: toán lõi viết test trước (proptest/golden); gắn ID `// TC-UNIT-DEV-012`.
- Nhánh ngắn từ main, commit nhỏ, PR theo 1 task (T-xxx-nn). Tiêu đề: `T-001-03: mô tả`.

## Quy tắc cho agent
1. Làm đúng 1 task trong `tasks.md`; chỉ sửa file trong `Files:`.
2. **Không sửa spec đã Approved**; cần đổi → tạo `specs/changes/CHG-nnnn-*` rồi dừng chờ duyệt.
3. Kết thúc task: fmt + clippy + test xanh, cập nhật `tasks.md`, `04_RTM.md`, `verification.md`.
4. Không thêm dependency khi chưa chạy `cargo deny check`; không dùng model/font/asset không rõ license.
5. Không đọc/chép mã không tương thích license; tuân thủ clean-room (constitution Điều 9).
6. Không thay golden/baseline để làm test xanh; không bỏ qua hook/CI.
7. Không gửi dữ liệu ảnh ra mạng; không thêm telemetry mặc định bật.
8. Gặp mơ hồ/mâu thuẫn spec → hỏi, ghi vào "Câu hỏi mở", không tự đoán.
9. Routing: Opus = spec/plan/review; Sonnet = implement; Haiku = test boilerplate/i18n (xem docs/14-spec-driven/01_SDD_METHODOLOGY.md §7.2).

## Subagents (`.claude/agents/`)
spec-writer, implementer-rust, implementer-ui, test-writer, reviewer, i18n-translator.

## Bản đồ
`crates/` (core, raw, gpu, color, pipeline, ai, retouch, io) · `src-tauri/` · `ui/` · `locales/` · `specs/` · `docs/` · `tools/speclint`.
