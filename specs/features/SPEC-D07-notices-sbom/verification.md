---
id: VER-D07
spec: SPEC-D07
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-D07

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-D07-01 | REQ-D07-01, -02 | TC-UNIT-SBOM-001 | Chưa chạy | |
| AC-D07-02 | REQ-D07-03 | TC-UNIT-SBOM-002 | Chưa chạy | |
| AC-D07-03 | REQ-D07-04 | TC-UNIT-SBOM-003 | Chưa chạy | |
| AC-D07-04 | REQ-D07-05 | TC-INT-SBOM-001 | Chưa chạy | |
| AC-D07-05 | REQ-D07-06 | TC-INT-SBOM-002 | Chưa chạy | |
| AC-D07-06 | REQ-D07-07, -14 | TC-INT-SBOM-003 | Chưa chạy | |
| AC-D07-07 | REQ-D07-08 | TC-INT-SBOM-004 | Chưa chạy | |
| AC-D07-08 | REQ-D07-09 | TC-INT-SBOM-005 | Chưa chạy | |
| AC-D07-09 | REQ-D07-10 | TC-INT-SBOM-006 | Chưa chạy | |
| AC-D07-10 | REQ-D07-11, -12 | TC-E2E-SBOM-001, TC-PERF-SBOM-001 | Chưa chạy | |
| AC-D07-11 | REQ-D07-13 | TC-INT-SBOM-007 | Chưa chạy | |
| AC-D07-12 | REQ-D07-15 | TC-UNIT-SBOM-008 (đề xuất) | Chưa chạy | |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-SBOM-001…003, TC-INT-SBOM-001…007, TC-E2E-SBOM-001, TC-PERF-SBOM-001…002. Checklist liên quan: CHK-SEC-SBOM, CHK-LEG-LIC.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Job sbom (release) | ≤ 4 phút | | windows-latest | |
| Job notices (PR) | ≤ 2 phút | | ubuntu-latest | |
| `licenses/` trong installer | ≤ 3 MB | | artefact | |
| Mở màn hình Giấy phép | ≤ 500 ms | | Tier B | |

## 3. Golden/Ảnh
- Không áp dụng. **Legal review** notices bản RC: LibRaw (LGPL/CDDL, offer nguồn, thay DLL), DirectML/ONNX Runtime (tái phân phối), lensfun DB (CC-BY-SA), font OFL, model AI 3 license — người duyệt: Legal.

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en `common.licenses.*`  - [ ] tooltip `common.help.open_source_licenses`  - [ ] guide `00-gioi-thieu#giay-phep-ma-nguon-mo`, `12-cau-hoi-thuong-gap#thay-thu-vien-libraw`  - [ ] bàn phím/AA

## 5. Hiến chương
- [ ] Điều 1.4, 5, 8.1–8.4, 10, 13 đạt; CHK-SEC-SBOM, CHK-LEG-LIC tick.

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-D07-01…05 (trạng thái).

## 7. Ký duyệt
QA/Release: ___  Tech Lead: ___  Legal: ___
