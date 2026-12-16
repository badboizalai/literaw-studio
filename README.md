# LiteRAW Studio — Bộ tài liệu dự án (Draft v0.1, 2026-12-16)

App chỉnh ảnh RAW + retouch chân dung, nhẹ, tiếng Việt (chuyển English), cho photographer Việt & châu Á. Windows `.exe`, dev trên WSL Ubuntu.

**Đọc theo thứ tự (v0.2):** `docs/12-concepts-standards/01_CONCEPT_CLARITY.md` → `docs/14-spec-driven/05_IMPLEMENTATION_MASTER_PLAN.md` → `docs/14-spec-driven/04_SPEC_MAP.md` → `specs/README.md`. Bản cũ: `docs/PROJECT_BRIEF.md` (quyết định gốc) → `docs/00-overview/01_PROJECT_OVERVIEW.md` → `docs/01-pm/06_MASTER_BACKLOG_TODO.md` (tất cả việc cần làm) → `docs/01-pm/05_RISK_BLOCKER_REGISTER.md`.

| Thư mục | Nội dung chính |
|---|---|
| `docs/01-pm` | Charter, WBS + Gantt, 12 sprint, RACI, 17 rủi ro + 10 blocker, master backlog, governance |
| `docs/02-ba` | BRD, 6 persona + journey, 114 user story (13 epic), 15 use case + 36 business rule, glossary 193 thuật ngữ VN/EN/CN |
| `docs/03-requirements` | 196 FR, 67 NFR, i18n/L10n, RTM, Definition of Done |
| `docs/04-architecture` | C4, pipeline ảnh, khoa học màu, AI, retouch engine, data model, bảo mật, ADR-001..010 |
| `docs/05-ux` | Nguyên tắc UX, design system, tooltip spec + catalog 159 mục vi/en, onboarding, sổ hướng dẫn (13 chương vi + mẫu en) |
| `docs/06-research` | Tool LR/PS/plugin CN, trend VN/CN, tiêu chuẩn đẹp theo 15 ngữ cảnh, thông số đã xác minh, playbook REA, preset JSON |
| `docs/07-engineering` | Repo, dev env WSL, coding standard, ~177 task implement, API contract Tauri |
| `docs/08-qa` | Chiến lược test, ~150 unit / ~100 integration / 23 E2E, golden image, perf, test data, checklist |
| `docs/09-devops` | CI/CD GitHub Actions, đóng gói NSIS + ký code, auto-update, Terraform (Cloudflare/Sentry), observability, secrets |
| `docs/10-release-ops` | Quy trình release, hỗ trợ, license & thanh toán |
| `docs/11-legal` | License bên thứ ba, privacy (NĐ 13/2023), EULA, chính sách clean-room + REA |
| `docs/12-concepts-standards` | **Làm rõ ý tưởng** (khái niệm, Beauty Quality Model, giao thức đánh giá đẹp BAP), ~80 chuẩn áp dụng, checklist tuân thủ |
| `docs/13-open-source` | Catalog open source theo 15 năng lực, **BOM v1.0**, ma trận license model AI, học gì từ darktable/RawTherapee/vkdt/RapidRAW |
| `docs/14-spec-driven` | Phương pháp SDD, so sánh công cụ, layout repo, **Spec Map 54 spec**, **Implementation Master Plan**, nhật ký quyết định DEC-001..028 |
| `specs/` | Constitution, template, 10 spec đầu (F00–F06, P01, P02, P13) |
| `CLAUDE.md` | Quy tắc cho AI agent khi code |
| `locales/` | `vi.json`, `en.json` — 766 key khớp nhau (label + tooltip ngắn/dài + anchor hướng dẫn) |

Ký hiệu độ tin cậy trong research: `[NGUỒN]` có link, `[ƯỚC LƯỢNG]`, `[CHUYÊN GIA]`, `[CHƯA XÁC MINH]`, `verified_from_source` trong preset JSON.
