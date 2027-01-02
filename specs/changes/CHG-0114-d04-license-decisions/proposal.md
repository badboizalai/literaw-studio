---
id: CHG-0114
title: Chốt chính sách license và ghi xung đột độ dài LRQ1
spec: SPEC-D04
status: Draft
owner: Tech Lead
---
# CHG-0114 — Chốt chính sách license và ghi xung đột độ dài LRQ1

Ghi nhận quyết định theo ủy quyền của chủ dự án, 2027-01-02. Quyết định liên quan: DEC-135…DEC-141, DEC-181.

## Phạm vi và yêu cầu

- Chốt watermark nhẹ cho cả hết trial và bị thu hồi, không giới hạn độ phân giải hay khóa dữ liệu. Giữ `license.lic` theo DEC-135/136; cấp key thủ công qua `license-issuer` ở 1.0. API theo domain cấu hình lúc build, không grace hay hết hạn theo thời gian khi offline. Canonicalizer nhỏ viết theo schema; ưu tiên crate đã khóa và áp cổng BOM/cargo deny.
- **Chặn duyệt REQ-D04-14 / AC-D04-09.** Bố cục plan §2.5 chứa `lid16 + mh16 + nonce8 + major1 + CRC2` = 43 byte. Crockford base32 cần ceil(344/5) = 69 ký tự. Có 13 dấu phân nhóm và 5 ký tự tiền tố `LRQ1-`, tổng **87 ký tự**, vượt trần 80. Nếu mang đủ 26 chữ số base32 của `machine_hash` (130 bit) thì tổng **88 ký tự**. Giữ nguyên trần và định dạng trong Draft để chủ dự án quyết định sửa hợp đồng.
- Q-D04-06, Q-D04-08, BLK-003 và BLK-011 còn mở ở spec §10.

## Tasks và kiểm chứng

- [Tasks](../../features/SPEC-D04-license-trial-activation/tasks.md) và [ma trận kiểm chứng](../../features/SPEC-D04-license-trial-activation/verification.md).
- Kiểm tài liệu bằng `speclint check specs docs` và kiểm drift bằng `gen-contracts --locked` qua Cargo.
