# 02 — So sánh công cụ Spec-Driven Development (SDD)

| Mục | Nội dung |
|---|---|
| Mục đích | Chọn công cụ/phương pháp SDD cho LiteRAW Studio |
| Chủ sở hữu | Tech Lead + PM |
| Trạng thái | Draft v0.1 (nghiên cứu 2026-12-16) |
| Liên quan | 01_SDD_METHODOLOGY.md, 03_REPO_LAYOUT_FOR_SPECS.md |

> Lưu ý xác thực: thông tin lấy từ tài liệu chính thức và bài tổng hợp; tên lệnh thay đổi theo phiên bản (vd Spec Kit dùng `/speckit.*`). Cần kiểm tra lại trước khi cài.

## 1. Bảng so sánh

| Tiêu chí | GitHub Spec Kit | OpenSpec | Kiro specs | BMAD-METHOD | ADR + Issues (thuần) |
|---|---|---|---|---|---|
| Bản chất | CLI + template + slash command | CLI + thư mục specs/changes | Tính năng của Kiro IDE | Framework nhiều persona agent | Quy ước nhẹ |
| Luồng | constitution → specify → (clarify) → plan → tasks → (analyze) → implement | proposal → specs(delta) → design → tasks → implement → archive | requirements.md (EARS) → design.md → tasks.md | Analyst/PM/Architect/SM/Dev/QA agents, PRD → arch → story | Issue → PR → ADR khi có quyết định |
| Source of truth | spec theo feature + constitution | `specs/` hiện hành, `changes/` là delta | `.kiro/specs/<feature>/` | PRD/architecture/story files | Code + ADR |
| Hỗ trợ brownfield / thay đổi | Trung bình (spec theo nhánh feature) | Rất tốt (delta, archive) | Tốt (Sync Files) | Tốt nhưng nặng | Tốt, thiếu cấu trúc |
| Gắn chặt với IDE/agent | Đa agent (Claude Code, Copilot, ...) | Đa agent | Chỉ Kiro | Đa agent | Không |
| Nặng nề | Vừa | Nhẹ | Vừa | Nặng | Rất nhẹ |
| Hợp với Claude Code | Tốt (slash command) | Tốt | Không dùng được | Dùng được | Tốt |
| Rủi ro | Phụ thuộc CLI Python/uv, template đổi theo version | Cần Node ≥ 20.19 | Khóa nhà cung cấp/IDE | Quá nhiều tài liệu so với team nhỏ | Không ép kỷ luật |

Nguồn:
- Spec Kit: https://github.com/github/spec-kit ; https://github.github.com/spec-kit/ ; https://developer.microsoft.com/blog/spec-driven-development-spec-kit/
- OpenSpec: https://github.com/Fission-AI/OpenSpec
- Kiro specs: https://kiro.dev/docs/specs/ ; https://kiro.dev/docs/specs/concepts
- BMAD-METHOD: https://github.com/bmad-code-org/BMAD-METHOD
- Claude Code subagents/hooks/skills: https://code.claude.com/docs/en/subagents ; https://code.claude.com/docs/en/features-overview
- EARS: https://alistairmavin.com/ears/ ; MADR: https://adr.github.io/madr/ ; C4: https://c4model.com/ ; cucumber-rs: https://github.com/cucumber-rs/cucumber ; tauri-specta: https://github.com/specta-rs/tauri-specta ; schemars: https://github.com/GREsau/schemars

## 2. Quyết định
**Chọn: lai "Spec Kit-shaped + OpenSpec change-flow", không bắt buộc cài CLI.**
- Từ Spec Kit: `constitution.md` làm cổng chặn, bộ 4 artifact `spec → plan → tasks → verification` cho mỗi feature, bước `analyze` (consistency check).
- Từ OpenSpec: spec đã Approved là nguồn sự thật; mọi thay đổi sau đó đi qua *change proposal* (delta ADDED/MODIFIED/REMOVED) và được merge khi archive.
- Từ Kiro: cú pháp EARS cho yêu cầu; đồ thị phụ thuộc task.
- Bỏ: BMAD (quá nặng, docs/01-pm, 02-ba đã phủ vai trò); Kiro (khóa IDE).
- Lý do: (1) team nhỏ + agent AI cần ít nghi thức; (2) docs đã có FR/US/NFR/RTM nên spec phải *tham chiếu ID*, không viết lại; (3) template là Markdown thuần, agent Claude Code đọc trực tiếp, kiểm tra bằng script CI của ta (xem 01 §9) – không phụ thuộc tool bên thứ ba; (4) có thể bật Spec Kit/OpenSpec CLI sau mà không phải đổi cấu trúc.
- Điều kiện xem lại: nếu >3 dev song song hoặc cần chuẩn hóa nhiều agent, đánh giá lại Spec Kit CLI (ADR mới).
