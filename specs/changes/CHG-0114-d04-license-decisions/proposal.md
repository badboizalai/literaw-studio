---
id: CHG-0114
title: Duyệt chính sách license và bố cục LRQ1
spec: SPEC-D04
status: Approved
owner: Tech Lead
---
# CHG-0114 — Duyệt chính sách license và bố cục LRQ1

Ghi nhận quyết định theo ủy quyền của chủ dự án, 2027-01-02. Quyết định liên quan: DEC-135…DEC-141, DEC-181.

## Phạm vi và yêu cầu

- Chốt watermark nhẹ cho cả hết trial và bị thu hồi, không giới hạn độ phân giải hay khóa dữ liệu. Giữ `license.lic` theo DEC-135/136; cấp key thủ công qua `license-issuer` ở 1.0. API theo domain cấu hình lúc build, không grace hay hết hạn theo thời gian khi offline. Canonicalizer nhỏ viết theo schema; ưu tiên crate đã khóa và áp cổng BOM/cargo deny.
- REQ-D04-14 / AC-D04-09: trần 96 ký tự. Bố cục LRQ1 giữ 128 bit `lid` + 130 bit `machine_hash` + 64 bit `nonce` + 8 bit `app_major` + 16 bit CRC. 346 bit cần 70 ký tự Crockford base32, chia 14 nhóm 5, dùng 13 dấu phân nhóm và tiền tố `LRQ1-` dài 5 ký tự. Tổng cố định **88 ký tự**.
- Q-D04-06, Q-D04-08, BLK-003 và BLK-011 còn mở ở spec §10.

## Tasks và kiểm chứng

- [Tasks](../../features/SPEC-D04-license-trial-activation/tasks.md) và [ma trận kiểm chứng](../../features/SPEC-D04-license-trial-activation/verification.md).
- Kiểm tài liệu bằng `speclint check specs docs` và kiểm drift bằng `gen-contracts --locked` qua Cargo.
