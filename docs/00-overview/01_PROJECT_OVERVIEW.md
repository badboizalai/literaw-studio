# 01 — Tổng quan dự án LiteRAW Studio

| Mục | Nội dung |
|---|---|
| Mục đích | Mô tả ngắn gọn dự án cho mọi thành viên/stakeholder |
| Chủ sở hữu | PM + Product Owner |
| Trạng thái | Draft v0.1 — 2026-12-16 |
| Liên quan | `PROJECT_BRIEF.md`, `01-pm/*`, `02-ba/01_BRD.md` |

## 1. Tầm nhìn (Vision)
> "Một phần mềm chỉnh ảnh RAW **nhẹ, dễ dùng, đẹp chuẩn Á** — photographer Việt mở máy là chỉnh được, không cần máy mạnh, không cần thuê bao."

## 2. Vấn đề
1. Lightroom + Photoshop nặng (RAM nhiều GB, GPU/CPU cao), thuê bao đắt; 56% người không dùng Lightroom nêu lý do subscription (Shotkit).
2. Photographer chân dung VN phải ghép nhiều công cụ: Lightroom (màu) → Photoshop + plugin (DR5, Portraiture, Retouch4me) → app Trung (像素蛋糕) — nhiều bản crack, rủi ro mã độc.
3. Preset/tone "trend" lan truyền trên TikTok/Douyin/小红书 nhưng không chuẩn hoá theo ngữ cảnh → áp sai ngữ cảnh làm ảnh xấu (da vàng xỉn, da nhựa, mặt méo).
4. Công cụ hiện có tiếng Anh, thuật ngữ khó với người mới.

## 3. Giải pháp
Một app desktop Windows gộp **Develop RAW + Retouch chân dung + Look/Preset theo ngữ cảnh**, giao diện tiếng Việt (chuyển English tức thì), mỗi tool có tooltip giải thích + sổ hướng dẫn tích hợp, pipeline GPU tối ưu, AI chạy local.

## 4. Phạm vi (tóm tắt)
- **Trong phạm vi 1.0:** đọc RAW 7 hãng + JPEG/TIFF/HEIF; develop đầy đủ (WB, tone, curve, HSL, color grading, profile/LUT, detail, lens, crop); mask (brush, gradient, range, AI subject/sky/người/vùng mặt); heal/remove; retouch da (4 thuật toán), mắt/răng/môi, liquify khuôn mặt; hiệu ứng (grain, glow, halation, tia sáng); preset (+ import .xmp/.cube) & Context Profile + Beauty Guardrails; batch/sync/nhóm theo người; export; i18n vi/en; tooltip + user guide; license offline; auto-update.
- **Ngoài phạm vi 1.0 (v2+):** chỉnh thân (body) đầy đủ, makeup AI, tether, HDR/Pano, preset marketplace, macOS, tiếng Trung, cloud sync, plugin SDK.

## 5. Khác biệt cạnh tranh
| | Lightroom | Photoshop+plugin | 像素蛋糕 | darktable | **LiteRAW** |
|---|---|---|---|---|---|
| Nhẹ | ✗ | ✗ | ~ | ~ | **✓** |
| Retouch chân dung 1-click | ~ | ✓ (plugin) | ✓ | ✗ | **✓** |
| Tiếng Việt + tooltip giải thích | ✗ (một phần) | ✗ | ✗ | ✗ | **✓** |
| Preset theo ngữ cảnh + cảnh báo đẹp | ✗ | ✗ | ~ | ✗ | **✓** |
| Mua đứt / offline | ✗ | ✗ | ✗ | ✓ (free) | **✓** |

## 6. Mục tiêu đo lường (KPI 1.0)
- RAM idle < 400MB; mở RAW 24MP preview < 1.5s; slider ≤ 33ms trên GPU tầm trung (GTX 1650/iGPU Iris Xe ≤ 60ms).
- Thời gian hoàn tất 1 ảnh chân dung (develop + retouch) giảm ≥ 40% so với LR+PS ở beta tester.
- SUS ≥ 75, NPS beta ≥ 30, crash-free sessions ≥ 99.5%.
- 100% chuỗi UI có bản vi + en; 100% tool có tooltip ngắn + dài.

## 7. Bản đồ tài liệu
| Thư mục | Nội dung |
|---|---|
| `00-overview` | Tổng quan, bản đồ tài liệu |
| `01-pm` | Charter, WBS, roadmap, sprint plan, RACI, rủi ro, blocker, backlog việc cần làm, ngân sách, truyền thông |
| `02-ba` | BRD, persona & journey, user story, use case & business rule, glossary VN/EN/CN |
| `03-requirements` | SRS chức năng, NFR, i18n, RTM, tiêu chí nghiệm thu |
| `04-architecture` | Kiến trúc C4, pipeline ảnh, khoa học màu, AI, retouch engine, data model, bảo mật, ADR |
| `05-ux` | Nguyên tắc UX, design system, tooltip spec + catalog, onboarding, sổ hướng dẫn (user guide) |
| `06-research` | Research tool LR/PS/CN, trend VN/CN/JP/KR, tiêu chuẩn đẹp theo ngữ cảnh, preset JSON |
| `07-engineering` | Repo, môi trường WSL, coding standard, kế hoạch implement, API contract |
| `08-qa` | Chiến lược test, unit, integration, golden image, E2E/UAT, performance, test data, checklist |
| `09-devops` | CI/CD, đóng gói Windows, auto-update, Terraform hạ tầng, observability, secrets |
| `10-release-ops` | Quy trình release, hỗ trợ, license & phân phối |
| `11-legal` | License bên thứ ba, chính sách riêng tư, EULA, clean-room |
