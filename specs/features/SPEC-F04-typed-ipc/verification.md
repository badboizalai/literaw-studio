---
id: VER-F04
spec: SPEC-F04
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-F04

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-F04-01 | REQ-F04-01, -02 | TC-INT-IPC-001, TC-INT-IPC-002 | Chưa chạy | |
| AC-F04-02 | REQ-F04-03, -16 | TC-INT-IPC-003, TC-UNIT-IPC-001 | Một phần (TC-UNIT-IPC-001 xong) | ipc::error::tests |
| AC-F04-03 | REQ-F04-04 | TC-UNIT-IPC-002 | Chưa chạy | |
| AC-F04-04 | REQ-F04-05 | TC-UNIT-IPC-004, TC-UNIT-RAW-004 | Một phần (TC-UNIT-IPC-004 phía Rust xong; TC-UNIT-RAW-004 chuyển T-P01-01) | ipc::error::tests |
| AC-F04-05 | REQ-F04-06 | TC-UNIT-IPC-003 | Chưa chạy | |
| AC-F04-06 | REQ-F04-07 | TC-UNIT-UI-004, TC-UNIT-IPC-005 | Chưa chạy | |
| AC-F04-07 | REQ-F04-08, -09, -12 | TC-INT-IPC-008, TC-UNIT-IPC-006 | Chưa chạy | |
| AC-F04-08 | REQ-F04-10 | TC-INT-IPC-005 | Chưa chạy | |
| AC-F04-09 | REQ-F04-11 | TC-INT-IPC-007 | Chưa chạy | |
| AC-F04-10 | REQ-F04-13 | TC-INT-IPC-011 | Chưa chạy | |
| AC-F04-11 | REQ-F04-14 | TC-INT-IPC-009 | Chưa chạy | |
| AC-F04-12 | REQ-F04-15 | TC-INT-IPC-010 | Chưa chạy | |
| AC-F04-13 | REQ-F04-17 | TC-INT-IPC-004 | Chưa chạy | |
| AC-F04-14 | REQ-F04-18 | TC-UNIT-UI-002, TC-INT-IPC-006 | Chưa chạy | |
| AC-F04-16 | REQ-F04-21 | TC-INT-IPC-013 | Chưa chạy | |
| AC-F04-15 | REQ-F04-19, -20 | TC-UNIT-IPC-007 | Chưa chạy | |
| (liên spec) | — | TC-INT-IPC-012 (model-based undo/redo — SPEC-P13 T-P13-17) | Chưa chạy | |

**TC mới đề xuất bổ sung vào `docs/08-qa/02_UNIT_TEST_PLAN.md` / `06_PERFORMANCE_TEST_PLAN.md`:** TC-UNIT-IPC-001…007, TC-PERF-IPC-001…003.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Round-trip `app_ping` p95 / p99 | ≤ 1 ms / ≤ 3 ms | | Tier B | |
| Overhead `ipc_guard` | ≤ 20 µs | | CI Linux + Win | |
| Channel 4 MB | ≥ 200 MB/s | | Tier B | |
| Trả `jobId` p95 | ≤ 20 ms | | Tier B | |
| Hủy job p95 | ≤ 200 ms | | Tier B | |
| `bindings.ts` gzip | ≤ 40 KB | | CI | |

## 3. Golden/Ảnh
- Không áp dụng (không xử lý pixel).

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key `common.error.*` cho mọi ErrorCode  - [ ] tooltip (N/A)  - [ ] guide `12-cau-hoi-thuong-gap#ma-loi`  - [ ] toast lỗi `role="alert"` (U01)

## 5. Hiến chương
- [ ] Điều 1, 5, 8, 10, 12, 13 liên quan đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Kết quả spike T-F04-01: (điền)
- Q-F04-01…05: (trạng thái)

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___

## 8. Hạng mục kiểm chứng từ quyết định chốt 2026-12-17
- [ ] V-Q-F04-04: Spike T-F04-01: xác nhận tauri-specta cho phép tên event `dev://…`; nếu không, đổi quy ước tên event và ghi vào 05_API_CONTRACTS.
