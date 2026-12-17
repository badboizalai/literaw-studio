---
id: VER-D01
spec: SPEC-D01
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-D01

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-D01-01 | REQ-D01-01, REQ-D01-20 | TC-INT-PKG-001 | Chưa chạy | |
| AC-D01-02 | REQ-D01-02, REQ-D01-14 | TC-E2E-PKG-001, TC-E2E-PKG-004 | Chưa chạy | |
| AC-D01-03 | REQ-D01-03 | TC-UNIT-PKG-001, TC-E2E-PKG-002 | Chưa chạy | |
| AC-D01-04 | REQ-D01-04, REQ-D01-05 | TC-INT-PKG-002 | Chưa chạy | |
| AC-D01-05 | REQ-D01-06 | TC-INT-PKG-003 | Chưa chạy | |
| AC-D01-06 | REQ-D01-07, REQ-D01-08, REQ-D01-09 | TC-E2E-PKG-003 | Chưa chạy | |
| AC-D01-07 | REQ-D01-10, REQ-D01-11 | TC-E2E-PKG-005, TC-UNIT-PKG-002 | Chưa chạy | |
| AC-D01-08 | REQ-D01-10 | TC-E2E-PKG-005 | Chưa chạy | |
| AC-D01-09 | REQ-D01-12 | TC-E2E-PKG-006 | Chưa chạy | |
| AC-D01-10 | REQ-D01-13, REQ-D01-21 | TC-E2E-PKG-007 | Chưa chạy | |
| AC-D01-11 | REQ-D01-15, REQ-D01-16 | TC-E2E-PKG-008, TC-UNIT-PKG-003 | Chưa chạy | |
| AC-D01-12 | REQ-D01-17 | TC-E2E-PKG-003 | Chưa chạy | |
| AC-D01-13 | REQ-D01-18 | TC-E2E-PKG-009 | Chưa chạy | |
| AC-D01-14 | REQ-D01-19 | TC-PERF-PKG-001 | Chưa chạy | |
| AC-D01-15 | REQ-D01-22 | TC-E2E-PKG-010 | Chưa chạy | |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-PKG-001…003, TC-INT-PKG-001…003, TC-E2E-PKG-001…010, TC-PERF-PKG-001 (mô tả từng hàng E2E trong `contracts/installer-test-matrix.md`).

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Installer chuẩn | ≤ 70 MB (gate 80 MB) | | CI | |
| Portable zip | ≤ 85 MB | | CI | |
| Bản offline | ≤ 230 MB | | CI | |
| Dung lượng sau cài | ≤ 200 MB | | VM Win11 | |
| Thời gian cài per-user | ≤ 30 s | | VM Win11 | |
| Smoke test sau cài | ≤ 60 s, mã 0 | | CI | |
| Mở RAW từ Explorer | ≤ 2 s (Tier B) | | Tier B | |

## 3. Golden/Ảnh
- Không áp dụng. Bằng chứng ảnh chụp: trang chọn ngôn ngữ, hộp thoại liên kết tệp, hộp thoại gỡ (vi/en), MessageBox thiếu WebView2.

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key `installer.*`; `installer/lang/*.nsh` khớp nguồn  - [ ] tooltip: không áp dụng (không có control lá)  - [ ] guide `01-bat-dau#cai-dat`, `#ban-portable`, `12-cau-hoi-thuong-gap#webview2`  - [ ] Narrator đọc được trang NSIS

## 5. Hiến chương
- [ ] Điều 1.1, 2.1–2.2, 5.1, 8.2, 8.4, 10, 12.1 đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Kết quả spike hook NSIS (T-D01-01): _chưa chạy_.
- Q-D01-01…07 (trạng thái); BLK-003 (tên publisher/identifier), BLK-004 (cert — SPEC-D02).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
