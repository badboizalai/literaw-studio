# 04 — RACI & vai trò

Vai trò: **PO** Product Owner (chủ dự án) · **PM** · **BA** · **TL** Tech Lead/Core Rust · **IMG** Imaging/Color Scientist · **AI** AI/Retouch Eng · **FE** Frontend/UX Eng · **QA** QA/Release Eng · **TC** Trend Curator.
R = Responsible, A = Accountable, C = Consulted, I = Informed.

| Hạng mục | PO | PM | BA | TL | IMG | AI | FE | QA | TC |
|---|---|---|---|---|---|---|---|---|---|
| Tầm nhìn, ưu tiên backlog | A | C | R | C | C | C | C | I | C |
| Kế hoạch, tiến độ, rủi ro | I | A/R | C | C | I | I | I | C | I |
| BRD/SRS/User story | A | C | R | C | C | C | C | C | C |
| Research trend & preset | C | I | C | I | R | I | I | I | R/A? → A: IMG |
| Context profile & tiêu chuẩn đẹp | A | I | C | I | R | R | C | C | R |
| Kiến trúc, ADR | C | I | I | A/R | C | C | C | C | I |
| Pipeline RAW/màu | I | I | I | A | R | I | I | C | I |
| AI & retouch engine | I | I | I | A | C | R | I | C | I |
| UI, i18n, tooltip, guide | C | I | C | C | I | I | A/R | C | I |
| Nội dung tooltip/guide | A | I | R | I | C | C | R | C | C |
| Test automation, golden image | I | I | I | C | C | C | C | A/R | I |
| CI/CD, đóng gói, ký, update | I | I | I | A | I | I | C | R | I |
| Terraform hạ tầng | I | I | I | A | I | I | I | R | I |
| Legal/license | A | R | C | C | I | C | I | C | I |
| Beta program, UAT | A | R | R | I | C | I | C | R | C |
| Go/no-go release | A | R | C | C | C | C | C | C | I |

(Ghi chú: Research trend — A: IMG, R: TC.)
