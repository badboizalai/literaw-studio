---
id: CHG-0113
title: Duyệt chính sách ký cho mọi kênh phát hành
spec: SPEC-D02
status: Approved
owner: Tech Lead
---
# CHG-0113 — Duyệt chính sách ký cho mọi kênh phát hành

Ghi nhận quyết định theo ủy quyền của chủ dự án, 2027-01-02. Quyết định liên quan: DEC-131, DEC-180.

## Phạm vi và yêu cầu

- Chọn provider qua biến cấu hình: Azure Trusted Signing trước, chứng chỉ OV/EV trên Azure Key Vault HSM là phương án thay thế. Thiếu chữ ký vendor thì chặn phát hành. 01_CI_CD §4 dùng toolchain ghim và OIDC.
- REQ-D02-10: rút ngoại lệ beta kín chưa ký. Theo Hiến chương Điều 12.3 và NFR-041, mọi build phân phối ngoài nhóm phát triển, kể cả beta kín, phải ký. `SIGNING_PROVIDER=none` chặn publish trên mọi kênh. Build `UNSIGNED` chỉ dùng cho phát triển cục bộ hoặc CI nội bộ, không đưa vào updater hay gửi tester.
- BLK-003/BLK-004 vẫn mở; xem cổng trước phát hành trong spec §10.

## Tasks và kiểm chứng

- [Tasks](../../features/SPEC-D02-code-signing/tasks.md) và [ma trận kiểm chứng](../../features/SPEC-D02-code-signing/verification.md).
- Kiểm tài liệu bằng `speclint check specs docs` và kiểm drift bằng `gen-contracts --locked` qua Cargo.
