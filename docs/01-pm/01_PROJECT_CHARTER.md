# 01 — Project Charter

| Mục | Nội dung |
|---|---|
| Dự án | LiteRAW Studio 1.0 |
| Sponsor | Chủ dự án (Product Owner) |
| PM | TBD |
| Ngày | 2026-12-16 · Draft |

## Mục tiêu (SMART)
1. Phát hành **LiteRAW Studio 1.0 cho Windows** trong **24 tuần** kể từ kick-off (mục tiêu: tuần 1 = 2027-01-04 → GA ~2027-06-18).
2. Đạt toàn bộ NFR hiệu năng trong `03-requirements/02_NFR.md` trên 3 cấu hình chuẩn.
3. Closed beta 30–50 photographer VN, SUS ≥ 75, ≥ 70% muốn tiếp tục dùng.
4. 0 thư viện/model vi phạm license (cargo-deny + model license gate xanh).

## Phạm vi, Giả định, Ràng buộc
- Phạm vi: xem `00-overview/01_PROJECT_OVERVIEW.md` §4 và `06-research/06_FEATURE_MATRIX.md`.
- Giả định: team 5–7 người full-time hoặc tương đương; có ngân sách mua chứng chỉ ký code, máy test GPU; có bộ ảnh RAW mẫu có quyền sử dụng.
- Ràng buộc: Windows 10 22H2+/11 x64; offline-first; không dùng mã/mô hình/preset vi phạm bản quyền; dev trên WSL Ubuntu.

## Mốc chính (Milestones)
| ID | Mốc | Tuần | Tiêu chí |
|---|---|---|---|
| M0 | Kick-off, tài liệu Draft duyệt | 1 | Charter, BRD, SRS v1 ký duyệt |
| M1 | Research & Design freeze | 3 | Trend pack, context profiles, UX wireframe, ADR chốt |
| M2 | "First light" — mở & chỉnh RAW cơ bản, export | 7 | 5 hãng RAW, ΔE golden pass |
| M3 | Masking + heal | 10 | AI subject/sky/face parsing chạy DirectML |
| M4 | Retouch alpha | 14 | Làm mịn da 4 mode, liquify mặt, guardrail |
| M5 | Feature complete (preset, effects, batch, i18n, guide) | 19 | Mọi FR Must đã xong |
| M6 | Beta release | 19 | Installer ký, auto-update kênh beta |
| M7 | RC / Go-no-go | 23 | 0 bug S1/S2 mở, NFR đạt |
| M8 | GA 1.0 | 24 | Phát hành |

## Ngân sách ước tính (tham khảo, cần PM cập nhật theo đơn giá thực)
| Hạng mục | Ước tính |
|---|---|
| Nhân sự 6 FTE × 6 tháng | theo đơn giá nội bộ |
| Chứng chỉ ký code (Azure Trusted Signing hoặc EV cert) | ~10 USD/tháng (Azure) hoặc vài trăm USD/năm (EV) — cần xác minh giá hiện hành |
| Máy test GPU (iGPU laptop, GTX 1650, RTX 3060, RTX 4070) | 4 máy |
| Hạ tầng (R2/CDN/Worker/Sentry) | thấp (< 50 USD/tháng giai đoạn beta, ước tính) |
| Thuê mẫu chụp bộ ảnh test đa dạng tông da + model release | theo thị trường |
| Quà/ưu đãi beta tester | license miễn phí |
