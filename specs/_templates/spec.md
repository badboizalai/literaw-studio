---
id: SPEC-000
title: <tên tính năng>
status: Draft            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
owner: <vai trò/tên>
refs:
  fr: [FR-000]
  us: [US-000]
  nfr: [NFR-000]
  adr: []
---
# SPEC-000 — <tên>

## 1. Bối cảnh & mục tiêu
<vì sao, ai hưởng lợi; 3–6 dòng>

## 2. Phạm vi
- Trong phạm vi:
- **Ngoài phạm vi (Out of scope):**

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-000-01 | Event | WHEN <sự kiện>, hệ thống SHALL <phản hồi> | FR-000 |
| REQ-000-02 | State | WHILE <trạng thái>, hệ thống SHALL … | |
| REQ-000-03 | Unwanted | IF <lỗi/điều kiện xấu> THEN hệ thống SHALL … | |
| REQ-000-04 | Optional | WHERE <tính năng bật>, hệ thống SHALL … | |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-000-01** (REQ-000-01)
  - Given <bối cảnh>, When <hành động>, Then <kết quả đo được>
  - Kiểm chứng: TC-UNIT-XXX-nnn / TC-GOLD-XXX-nnn

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Thời gian | | criterion | TC-PERF-… |
| RAM/VRAM | | | |
| Độ chính xác màu (ΔE2000 / SSIM) | | golden | TC-GOLD-… |

## 6. UX, i18n, tooltip, hướng dẫn
- Key i18n mới (prefix):  Tooltip key:  Mục sổ hướng dẫn:
- Rào chắn thẩm mỹ (nếu có):  A11y:

## 7. Dữ liệu & hợp đồng
- Sidecar/schema, IPC command, WGSL params liên quan (xem contracts/)

## 8. Rủi ro & phụ thuộc

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q1 — owner — hạn
