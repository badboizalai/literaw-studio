---
id: SPEC-G00
title: Good fixture
status: Draft
version: 0.1
owner: QA
refs:
  fr: [FR-001]
  us: [US-001]
  nfr: [NFR-004]
  adr: [ADR-001]
---
# SPEC-G00 — Good fixture

## 1. Bối cảnh & mục tiêu
Nội dung. Xem [ghi chú](../../repo/docs/note.md).

## 2. Phạm vi
- Trong phạm vi: x
- **Ngoài phạm vi (Out of scope):** y

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-G00-01 | Event | WHEN a file is opened, the system SHALL show it | FR-001 |
| REQ-G00-02 | State | WHILE busy, the system SHALL show progress | FR-001 |
| REQ-G00-03 | Unwanted | IF the file is corrupt THEN the system SHALL report an error | FR-001 |
| REQ-G00-04 | Optional | WHERE GPU is present, the system SHALL use it | NFR-004 |
| REQ-G00-05 | Ubiquitous | The system SHALL be offline-first | ADR-001 |
| REQ-G00-05 | Ubiquitous | The system SHALL be fast | ADR-001 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-G00-01** (REQ-G00-01, 02, 03)
  - Given a, When b, Then c
  - Kiểm chứng: TC-UNIT-GOOD-001, TC-INT-GOOD-002
- **AC-G00-02** (REQ-G00-04, REQ-G00-05)
  - Given a, When b, Then c
  - Kiểm chứng: TC-UNIT-GOOD-003

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Thời gian | 1 s | time | TC-PERF-GOOD-001 |

## 6. UX, i18n, tooltip, hướng dẫn
- n/a

## 7. Dữ liệu & hợp đồng
- none

## 8. Rủi ro & phụ thuộc
- RISK-001 `FR-999` inside code is ignored.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q1 — done