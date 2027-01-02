---
id: CHG-0113
title: Chốt cấu hình ký và ghi xung đột beta kín
spec: SPEC-D02
status: Draft
owner: Tech Lead
---
# CHG-0113 — Chốt cấu hình ký và ghi xung đột beta kín

Ghi nhận quyết định theo ủy quyền của chủ dự án, 2027-01-02. Quyết định liên quan: DEC-131, DEC-180.

## Phạm vi và yêu cầu

- Chọn provider qua biến cấu hình: Azure Trusted Signing trước, chứng chỉ OV/EV trên Azure Key Vault HSM là phương án thay thế. Thiếu chữ ký vendor thì chặn phát hành. 01_CI_CD §4 dùng toolchain ghim và OIDC.
- REQ-D02-10: quyết định cho 30–50 tester beta kín nhận bản `UNSIGNED` xung đột với Hiến chương Điều 12.3 và NFR-041. Giữ Draft và chặn cả phát hành lẫn đưa vào updater. Bản công khai phải ký. Cần quyết định thay thế hoặc ngoại lệ hiến chương có hạn và xử lý NFR-041.
- BLK-003/BLK-004 vẫn mở; xem cổng trước phát hành trong spec §10.

## Tasks và kiểm chứng

- [Tasks](../../features/SPEC-D02-code-signing/tasks.md) và [ma trận kiểm chứng](../../features/SPEC-D02-code-signing/verification.md).
- Kiểm tài liệu bằng `speclint check specs docs` và kiểm drift bằng `gen-contracts --locked` qua Cargo.
