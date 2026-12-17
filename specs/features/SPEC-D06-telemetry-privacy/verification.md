---
id: VER-D06
spec: SPEC-D06
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-D06

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-D06-01 | REQ-D06-01, -02 | TC-UNIT-TEL-001, TC-INT-TEL-001 | Chưa chạy | |
| AC-D06-02 | REQ-D06-03, -04, -06 | TC-E2E-TEL-001, TC-UNIT-TEL-002 | Chưa chạy | |
| AC-D06-03 | REQ-D06-05 | TC-INT-TEL-002 | Chưa chạy | |
| AC-D06-04 | REQ-D06-07, -08 | TC-UNIT-TEL-003, TC-UNIT-TEL-004 | Chưa chạy | |
| AC-D06-05 | REQ-D06-09 | TC-UNIT-TEL-005 | Chưa chạy | |
| AC-D06-06 | REQ-D06-10 | TC-UNIT-TEL-006 | Chưa chạy | |
| AC-D06-07 | REQ-D06-11, -12, -19 | TC-INT-TEL-003 | Chưa chạy | |
| AC-D06-08 | REQ-D06-13, -14, -15 | TC-INT-TEL-004 | Chưa chạy | |
| AC-D06-09 | REQ-D06-16 | TC-INT-TEL-005 | Chưa chạy | |
| AC-D06-10 | REQ-D06-17 | TC-INT-TEL-006, TC-E2E-TEL-002 | Chưa chạy | |
| AC-D06-11 | REQ-D06-18 | TC-INT-TEL-007 | Chưa chạy | |
| AC-D06-12 | REQ-D06-20 | TC-UNIT-TEL-007 | Chưa chạy | |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-TEL-001…007, TC-INT-TEL-001…007, TC-E2E-TEL-001…002, TC-PERF-TEL-001 (khớp tiền tố RTM `TC-INT-TEL-*`, `TC-E2E-TEL-*`). TC-INT-UPD-010 (08-qa) được thay bằng TC-INT-TEL-001/004.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| `track_*` bật / tắt | ≤ 2 µs p99 / ≤ 20 ns | | CI | |
| RAM khi bật / tắt | ≤ 2 MB / 0 | | Tier B | |
| Băng thông | ≤ 20 KB/giờ | | mock | |
| Crash report | ≤ 5 MB | | mock | |
| Kết nối khi tắt | 0 | | Win CI + proxy | |

## 3. Golden/Ảnh
- Không áp dụng. **Privacy review thủ công:** bắt 3 payload thật (crash không minidump, crash có minidump, 1 lô telemetry nếu bật) trên staging; Tech Lead + Legal xác nhận không PII — đính kèm (đã che) vào bằng chứng.

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en `common.privacy.*`, `common.privacy.event.*`  - [ ] tooltip 5 tool-leaf `common.settings.privacy.*`  - [ ] guide `12-cau-hoi-thuong-gap#quyen-rieng-tu`, `#du-lieu-gui-di`, `#xoa-du-lieu`  - [ ] không dark pattern (UX review)  - [ ] axe 0 lỗi nghiêm trọng

## 5. Hiến chương / Pháp lý
- [ ] Điều 1.2–1.4, 5, 10, 11, 12.1 đạt; CLAUDE.md quy tắc 7 đạt (mặc định tắt, không dữ liệu ảnh).
- [ ] Văn bản đồng ý/chính sách theo Luật 91/2025/QH15 + NĐ 356/2025 (BLK-011) — Legal ký; Q-21 đóng trước khi bật telemetry.

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-D06-01…06 (trạng thái); Q-21.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  Legal: ___
