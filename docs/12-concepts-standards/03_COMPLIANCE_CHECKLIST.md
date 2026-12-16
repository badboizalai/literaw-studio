# 03 — Checklist tuân thủ phát hành (Release Gate)

| Mục | Nội dung |
|---|---|
| Mục đích | Cổng phát hành: mọi mục Must từ 02_STANDARDS_CATALOG.md phải đạt trước RC/1.0. |
| Phạm vi | Beta (Phase 6) và Release (Phase 7); chạy lại mỗi minor release. |
| Chủ sở hữu | QA/Release Engineer (người ký cổng); LEG cho mục pháp lý. |
| Trạng thái | Draft v0.1 — 2026-12-16 |
| Liên kết liên quan | 02_STANDARDS_CATALOG.md, ../03-requirements/02_NFR.md |

Cách kiểm: **CI** = job tự động (chặn merge/release); **Manual** = review có biên bản; ID kiểm = tiền tố test hoặc CHK-*. Cột "Trạng thái" bắt đầu `☐` (chưa), cập nhật khi chạy. Mục bắt nguồn từ tiêu chuẩn có `[?]` ghi chú "chờ xác minh".

## 1. Imaging & màu
| # | Mục | Tiêu chuẩn | Cách xác minh | Loại | ID | Tr.thái |
|---|---|---|---|---|---|---|
| 1.1 | Đọc DNG ≤1.7.1, ΔE2000 p95 ≤ 1.0 so với Adobe DNG SDK trên ≥20 file | STD-A01 | Golden test | CI | TC-GOLD-DNG | ☐ |
| 1.2 | Round-trip XMP không mất namespace/thuộc tính lạ (diff=0) | STD-A02 | Integration | CI | TC-INT-XMP | ☐ |
| 1.3 | EXIF 2.32/3.0 đọc đúng; MakerNote giữ nguyên byte; tên UTF-8 tiếng Việt giữ nguyên | STD-A04 | Diff exiftool trước/sau | CI | TC-INT-EXIF | ☐ |
| 1.4 | ICC nhúng hợp lệ mọi file xuất; ΔE2000 ≤ 1.0 vs lcms2 | STD-A05 | Validate + golden | CI | TC-INT-ICC, TC-GOLD-ICC | ☐ |
| 1.5 | sRGB piecewise chính xác ±0.5/255; CIE15/Lab/ΔE2000 đúng dữ liệu Sharma (≤1e-4) | STD-A07, A12–A14 | Unit | CI | TC-UNIT-COLOR | ☐ |
| 1.6 | Parser `.cube`: 30 hợp lệ + 20 hỏng; khớp Resolve ΔE ≤ 0.5 | STD-A20 | Unit + golden | CI | TC-UNIT-CUBE, TC-GOLD-CUBE | ☐ |
| 1.7 | Xuất JPEG/TIFF/PNG mở được bằng ≥3 phần mềm; validate tiffinfo/pngcheck | STD-A22–A24 | Integration | CI + Manual | TC-INT-FMT | ☐ |
| 1.8 | Fuzz parser RAW/LUT/XMP ≥ 1 h nightly, 0 crash | STD-B17 | cargo-fuzz | CI | TC-UNIT-FUZZ | ☐ |
| 1.9 | Không dùng dữ liệu/chart có bản quyền trái phép (ColorChecker data) | STD-A19 | Review nguồn | Manual | CHK-LEG-DATA | ☐ |

## 2. Chất lượng & quy trình
| # | Mục | Tiêu chuẩn | Cách xác minh | Loại | ID | Tr.thái |
|---|---|---|---|---|---|---|
| 2.1 | RTM: 100% NFR có tag ISO 25010; 0 yêu cầu mồ côi, ID duy nhất | B01, B02 | Script lint tài liệu | CI | CHK-DOC-RTM | ☐ |
| 2.2 | Mọi thay đổi so với PROJECT_BRIEF có ADR (MADR) | B07 | Review PR | Manual | CHK-DOC-ADR | ☐ |
| 2.3 | Phiên bản SemVer; `cargo-semver-checks` pass; schema sidecar có version & migration test | B08, B11 | CI | CI | TC-UNIT-SEMVER, TC-INT-SCHEMA | ☐ |
| 2.4 | Commit lint + CHANGELOG (vi/en) đã đóng cho bản release | B09, B10 | commitlint + job release | CI | CHK-REL-CHLOG | ☐ |
| 2.5 | `SPDX-License-Identifier` đầy đủ; cargo-deny/REUSE pass; không license cấm (GPL/AGPL/NC) | B12 | CI | CI | CHK-LEG-LIC | ☐ |
| 2.6 | SBOM CycloneDX đính kèm release (kể cả LibRaw, model AI), schema hợp lệ | B13 | CI artifact | CI | CHK-SEC-SBOM | ☐ |
| 2.7 | Provenance build (SLSA) + Scorecard ≥ 7/10; action pin SHA | B14 | CI | CI | CHK-SEC-SLSA | ☐ |
| 2.8 | clippy `-D warnings`, rustfmt, rustdoc sạch; `unsafe` có SAFETY | B15, B17 | CI + Miri | CI | CHK-QA-LINT | ☐ |
| 2.9 | Threat model STRIDE cập nhật; Tauri CSP/IPC allowlist review; `cargo audit`/`npm audit` 0 high | B16, B18 | Review + CI | Manual + CI | CHK-SEC-TM | ☐ |
| 2.10 | Exe, DLL, installer ký Authenticode + timestamp; `signtool verify /pa` pass; SmartScreen test trên máy sạch | B19 | CI + Manual | CI + Manual | CHK-REL-SIGN | ☐ |
| 2.11 | Cài đặt sạch Win10 22H2 (không WebView2) và Win11; upgrade & uninstall sạch | B20, B21 | E2E VM | Manual/CI | TC-E2E-INSTALL | ☐ |
| 2.12 | Test plan/report theo 29119 rút gọn cho phase | B04 | Review tài liệu | Manual | CHK-DOC-TEST | ☐ |

## 3. UX, a11y, i18n
| # | Mục | Tiêu chuẩn | Cách xác minh | Loại | ID | Tr.thái |
|---|---|---|---|---|---|---|
| 3.1 | axe-core: 0 lỗi nghiêm trọng; tương phản text ≥ 4.5:1, UI ≥ 3:1; điều hướng bàn phím đầy đủ | C01 | Vitest/Playwright | CI | TC-E2E-A11Y | ☐ |
| 3.2 | NVDA đọc đúng tên/vai trò control chính; High Contrast; scale 200% | C01, C02 | Kiểm thủ công | Manual | CHK-A11Y | ☐ |
| 3.3 | Chuỗi tiếng Việt chuẩn NFC; tìm "Nguyễn" khớp NFC/NFD; tên file VN giữ nguyên | C04 | Unit | CI | TC-UNIT-NFC | ☐ |
| 3.4 | `vi.json` và `en.json` cùng tập key, tham số khớp, 0 thiếu; tag BCP 47 hợp lệ | C06, C07 | CI script | CI | CHK-I18N-KEYS | ☐ |
| 3.5 | Chuyển ngôn ngữ ≤ 200 ms không restart; định dạng ngày/số theo CLDR | C05, NFR-014 | Perf/Unit | CI | TC-PERF-I18N, TC-UNIT-LOCALE | ☐ |
| 3.6 | Font phủ tiếng Việt, dấu không bị cắt (ảnh chụp UI so khớp) | C10 | Screenshot test | CI | TC-GOLD-VIFONT | ☐ |
| 3.7 | Mọi tool có tooltip + mục Sổ hướng dẫn, cả vi và en | NFR-i18n/UX | Script coverage | CI | CHK-I18N-TOOLTIP | ☐ |
| 3.8 | Usability test ≥ 5 người dùng VN, SUS ≥ 75, heuristic review ISO 9241-110 | C11, C12 | Biên bản | Manual | CHK-UX | ☐ |
| 3.9 | Cảnh báo khi màn hình không có profile + hướng dẫn hiệu chuẩn | A16, A17 | E2E | CI | TC-E2E-DISPLAY | ☐ |

## 4. Pháp lý (luật sư xác nhận; mọi mục chờ xác minh nguồn gốc)
| # | Mục | Tiêu chuẩn | Cách xác minh | Loại | ID | Tr.thái |
|---|---|---|---|---|---|---|
| 4.1 | Offline mặc định; telemetry/crash opt-in; khi tắt không có kết nối ra ngoài (proxy log) | D01, D02 | E2E proxy | CI + Manual | TC-E2E-NONET, CHK-LEG-PDP | ☐ |
| 4.2 | Chính sách riêng tư + điều khoản song ngữ; DPIA nếu có dịch vụ phụ trợ thu dữ liệu cá nhân | D01, D02 | Luật sư duyệt | Manual | CHK-LEG-PDP | ☐ |
| 4.3 | Vị trí máy chủ license/telemetry và nghĩa vụ lưu trữ dữ liệu tại VN (**chờ nghị định hướng dẫn**) | D03 `[?]` | Phân tích pháp lý | Manual | CHK-LEG-CYBER | ☐ |
| 4.4 | EULA: điều khoản reverse engineering/bản quyền (**số điều luật SHTT chưa xác minh**) | D04 | Luật sư duyệt | Manual | CHK-LEG-EULA | ☐ |
| 4.5 | Trang bán hàng: giá, phạm vi cập nhật, hoàn tiền theo Luật BVQLNTD 2023 | D05 | Review | Manual | CHK-LEG-CONSUMER | ☐ |
| 4.6 | Quy trình xuất hoá đơn điện tử theo văn bản hiện hành (**NĐ 254/2026 chưa xác nhận**) | D06 `[?]` | Kế toán/thuế | Manual | CHK-LEG-INVOICE | ☐ |
| 4.7 | Bán EU (nếu có): DPA/sub-processor, rà soát EU AI Act Art. 50 (**hạn 2/12/2026 vs 2027 chưa chắc**) | D07, D08 `[?]` | Luật sư | Manual | CHK-LEG-GDPR, CHK-LEG-AIACT | ☐ |
| 4.8 | HEIC/HEVC: nghĩa vụ giấy phép/patent và license libheif | A25 | Review | Manual | CHK-LEG-HEVC | ☐ |
| 4.9 | Spike C2PA (đọc manifest 5 file) có kết quả; quyết định ADR (không chặn 1.0) | D10 | Spike + ADR | Manual | CHK-DOC-C2PA | ☐ |

## 5. AI governance
| # | Mục | Tiêu chuẩn | Cách xác minh | Loại | ID | Tr.thái |
|---|---|---|---|---|---|---|
| 5.1 | Mỗi model có MODEL_CARD + hash SHA-256 khớp manifest; thiếu → CI fail | E01 | CI | CI | CHK-AI-CARD | ☐ |
| 5.2 | Bảng license từng model + dataset huấn luyện: không NC/NC-SA (kiểm BiSeNet/CelebAMask-HQ, FFHQ) | E02 | Luật sư duyệt | Manual | CHK-LEG-MODEL | ☐ |
| 5.3 | Test thiên lệch MST 1–10: chênh IoU/ΔE vùng da giữa nhóm ≤ 5% | E04 | Golden | CI + báo cáo | TC-GOLD-MST | ☐ |
| 5.4 | Mọi AI edit undo được, có nhãn trong UI; không xử lý ngoài máy | E03 | E2E + review | CI + Manual | TC-E2E-AIUNDO, CHK-AI | ☐ |
| 5.5 | Ảnh test người thật có văn bản đồng ý, lưu ngoài repo công khai | E05 | Audit | Manual | CHK-LEG-DATA | ☐ |

## 6. Ký duyệt cổng
| Vai trò | Họ tên | Ngày | Kết quả (Pass/Fail/Waiver) | Ghi chú |
|---|---|---|---|---|
| QA/Release | | | | |
| Tech Lead | | | | |
| Color Scientist | | | | |
| UX | | | | |
| LEG/PM | | | | |

Waiver: mục Must chỉ được miễn bằng ADR có ngày hết hạn và chủ sở hữu rủi ro (RISK-xxx).
