---
id: VER-F04
spec: SPEC-F04
status: Draft
date: 2026-12-26
---
# Báo cáo kiểm chứng — SPEC-F04

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-F04-01 | REQ-F04-01, -02 | TC-INT-IPC-001, TC-INT-IPC-002 | Đạt (CI `contracts`) | `tools/gen-contracts/src/main.rs`, `.github/workflows/pr.yml` |
| AC-F04-02 | REQ-F04-03, -16 | TC-INT-IPC-003, TC-UNIT-IPC-001 | Đạt (Tauri MockRuntime gọi `dev_set_params`: patch JSON sinh ngẫu nhiên trả thành công hoặc `E_INVALID_ARG`; `shadows: 500` trả path `/tone/shadows` và biên −100…100; đối số thiếu hoặc sai kiểu bị Tauri từ chối bằng chuỗi, lớp TS ánh xạ chuỗi sang `E_INVALID_ARG` theo Vitest) | `crates/literaw-app/tests/ipc_invalid_args.rs`, `ui/src/lib/ipc/client.test.ts`, `ipc::error::tests` |
| AC-F04-03 | REQ-F04-04 | TC-UNIT-IPC-002 | Đạt (panic async/sync → `E_UNKNOWN`, `app_ping` ≤ 50 ms, log `panic` và `IpcError.detail` che PII qua `literaw-telemetry`) | `crates/literaw-app/src/ipc/guard.rs`, `crates/literaw-app/tests/ipc_guard.rs` |
| AC-F04-04 | REQ-F04-05 | TC-UNIT-IPC-004, TC-UNIT-RAW-004 | Một phần (TC-UNIT-IPC-004 xong: Rust + i18n-check; TC-UNIT-RAW-004 chuyển T-P01-01) | ipc::error::tests, tools/i18n-check/tests/error-keys.test.ts |
| AC-F04-05 | REQ-F04-06 | TC-UNIT-IPC-003 | Đạt (CI `contracts`) | `tools/gen-contracts/src/main.rs` |
| AC-F04-06 | REQ-F04-07 | TC-UNIT-UI-004, TC-UNIT-IPC-005 | Một phần (TC-UNIT-IPC-005 đã viết; chờ chạy Docker/CI do host thiếu pkg-config/webkit; TC-UNIT-UI-004 xong ở T-F04-08: `VersionGate`) | `crates/literaw-app/tests/event_size.rs`, `ui/src/lib/ipc/client.test.ts` |
| AC-F04-07 | REQ-F04-08, -09, -12 | TC-INT-IPC-008, TC-UNIT-IPC-006 | Một phần (TC-UNIT-IPC-006: event size + khung nhị phân Rust/TS xanh trên CI, PR #39; TC-INT-IPC-008 chưa chạy. Câu hỏi mở: binary-frames.md §3 ghi histogram 4 124 B nhưng layout §2 cho 4 120 B; đã theo §2) | `crates/literaw-app/tests/event_size.rs`, `crates/literaw-app/src/ipc/frames.rs`, `ui/src/lib/ipc/frames.test.ts` |
| AC-F04-08 | REQ-F04-10 | TC-INT-IPC-005 | Đạt (100 job ngẫu nhiên + panic async: đúng 1 terminal, `start` p95 ≤ 20 ms) | `crates/literaw-app/tests/jobs.rs` |
| AC-F04-09 | REQ-F04-11 | TC-INT-IPC-007 | Đạt (hủy tile giả lập 50 ms ≤ 200 ms, xóa `.tmp`) | `crates/literaw-app/tests/jobs.rs` |
| AC-F04-10 | REQ-F04-13 | TC-INT-IPC-011 | Một phần (vitest: core lệch → `E_API_VERSION`, chỉ gọi `app_get_info`; hộp thoại do shell SPEC-U01 gắn) | `ui/src/lib/ipc/bootstrap.test.ts` |
| AC-F04-11 | REQ-F04-14 | TC-INT-IPC-009 | Đạt (cargo test -p capability-audit; audit chạy trên tệp, không link Tauri) | tools/capability-audit/tests/audit.rs |
| AC-F04-12 | REQ-F04-15 | TC-INT-IPC-010 | Một phần (core giữ session/`paramsVersion`/job qua 2 lần đọc; UI resync `VersionGate`. Tham số + History chờ `dev_get_params` và webview thật) | `crates/literaw-app/src/ipc/version.rs`, `ui/src/lib/ipc/bootstrap.test.ts` |
| AC-F04-13 | REQ-F04-17 | TC-INT-IPC-004 | Chưa chạy | |
| AC-F04-14 | REQ-F04-18 | TC-UNIT-UI-002, TC-INT-IPC-006 | Đạt (TC-UNIT-UI-002: `throttleLatest`; TC-INT-IPC-006: latest-wins phía core, T-P02-14, khung và renderer giả lập) | `ui/src/lib/ipc/client.test.ts`, `crates/literaw-app/tests/slider_flood.rs` |
| AC-F04-16 | REQ-F04-21 | TC-INT-IPC-013 | Đạt (chuỗi queued/running/paused/resumed, throttle ≤ 10/s, 14 `JobKind`, `bindings.ts` + `ipc-schema.json` sinh qua `gen-contracts`) | `crates/literaw-app/tests/jobs.rs`, `tools/gen-contracts/src/main.rs` |
| AC-F04-15 | REQ-F04-19, -20 | TC-UNIT-IPC-007 | Một phần (span `ipc.command` ghi `name`/`ms`/`req_bytes`/`resp_bytes`/`ok`; bump check `apiVersion`: test hash `ipc-schema.json` nhắc bump, không thấy đổi kiểu trường) | `crates/literaw-app/src/ipc/guard.rs`, `crates/literaw-app/tests/ipc_guard.rs`, `crates/literaw-app/src/ipc/version.rs` |
| (liên spec) | — | TC-INT-IPC-012 (model-based undo/redo — SPEC-P13 T-P13-17) | Đạt (PR #249) | `crates/literaw-app/tests/history_ipc.rs`, `ui/tests/contract/history.model.test.ts` |

**TC mới đề xuất bổ sung vào `docs/08-qa/02_UNIT_TEST_PLAN.md` / `06_PERFORMANCE_TEST_PLAN.md`:** TC-UNIT-IPC-001…007, TC-PERF-IPC-001…003.

**Tổng hợp AC:** 9 đạt, 6 một phần, 1 chưa chạy (theo các trạng thái chi tiết ở bảng trên). TC-INT-IPC-012 được ghi nhận riêng vì thuộc SPEC-P13 T-P13-17. Các hạn chế đo hiệu năng tại §2 vẫn còn mở.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Round-trip `app_ping` p95 / p99 | ≤ 1 ms / ≤ 3 ms | Chưa đo: harness `node-harness` không gọi `app_ping` (chỉ no-op); cần harness Vitest trong webview | Tier B (Win, RTX 5070 Ti host) | Chưa đo |
| Overhead `ipc_guard` | ≤ 20 µs | criterion Windows: noop 179.6 ns; có request payload 182.6 ns (`ipc_guard` bench, `--locked`) | Win (host Tier B) | Đạt |
| Channel 4 MB | ≥ 200 MB/s | Rust criterion `send_100x4mb`: 55.7 ms / 400 MB ≈ 7.0 GiB/s (sink đếm byte, không qua webview). TS parse-only (Node 22.22.1, Win, 2 lần chạy): 5 285 và 7 706 MB/s | Win (host Tier B) | Một phần (không đo qua webview) |
| Trả `jobId` p95 | ≤ 20 ms | | Tier B | |
| Hủy job p95 | ≤ 200 ms | | Tier B | |
| `bindings.ts` gzip | ≤ 40 KB | | CI | |

## 3. Golden/Ảnh
- Không áp dụng (không xử lý pixel).

## 4. i18n / Tooltip / Guide / A11y
- [x] vi/en đủ key `common.error.*` cho mọi ErrorCode  - [ ] tooltip (N/A)  - [ ] guide `12-cau-hoi-thuong-gap#ma-loi`  - [ ] toast lỗi `role="alert"` (U01)

## 5. Hiến chương
- [ ] Điều 1, 5, 8, 10, 12, 13 liên quan đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Kết quả spike T-F04-01 (nhánh `spike/f04-specta`, CHG-010): **GO**. Phiên bản ghim: `tauri = "2"` (2.13.1), `tauri-specta = "=2.0.0-rc.30"` (`derive`, `typescript`), `specta = "=2.0.0-rc.29"`, `specta-typescript = "=0.0.16"`. (1) Event `dev://x` OK qua `#[tauri_specta(event_name = "dev://x")]` (bắt buộc tường minh; Q-F04-04 đóng). (2) `Channel<InvokeResponseBody>` không implement `specta::Type` → dùng newtype `Bin` (`IpcResponse` + `#[specta(transparent)]` + `#[specta(type = Any)]`, tham số top-level). (3) `u64` mặc định Fail (`BigIntExportBehavior` đã gỡ; cấm gọi `dangerously_cast_bigints_to_number()`). (4) Tauri không bắt panic async → `ipc_guard` `catch_unwind` bắt buộc (T-F04-03). (5) Lỗi deserialize tham số là chuỗi thuần → TS wrapper map sang `IpcError` (`E_INVALID_ARG`). (6) Không dùng `#[specta::specta]` (E0255); đặt `pub` command trong `ipc::commands`; `gen-contracts` trên Linux CI cần `libwebkit2gtk-4.1-dev`, `libsoup-3.0-dev`, `libgtk-3-dev`; host test dùng `tauri::test::get_ipc_response` với `tauri://localhost`.
- Q-F04-01…05: đã đóng toàn bộ (Q-F04-04 xác nhận ở T-F04-01).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___

## 8. Hạng mục kiểm chứng từ quyết định chốt 2026-12-17
- [x] V-Q-F04-04: Spike T-F04-01 (nhánh `spike/f04-specta`, CHG-010): xác nhận tauri-specta cho phép tên event `dev://…` qua `#[tauri_specta(event_name = "...")]`; giữ nguyên quy ước tên event.
