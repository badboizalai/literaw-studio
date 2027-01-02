---
id: CHG-0115
title: Duyệt thiết kế Terraform và cổng triển khai
spec: SPEC-D05
status: Approved
owner: Tech Lead
---
# CHG-0115 — Duyệt thiết kế Terraform và cổng triển khai

Ghi nhận quyết định theo ủy quyền của chủ dự án, 2027-01-02. Quyết định liên quan: DEC-141…DEC-143, DEC-182.

## Phạm vi và yêu cầu

- Roots dev, staging, prod và bootstrap theo DEC-142. Phiên bản Terraform `~> 1.10` dùng nội bộ. CI chỉ kiểm fmt, validate, tflint, trivy và plan với quyền chỉ đọc; người vận hành tự chạy apply ngoài CI sau khi người khác duyệt hash plan.
- Vùng cấu hình qua biến, Sentry mặc định EU; QA cấu hình scrub thủ công và ghi checklist khi provider thiếu cờ. Hostname theo 04_INFRA.
- Điều kiện BUSL-1.1, vị trí dữ liệu, BLK-003 và BLK-011 vẫn là cổng mở ở spec §10. Cần artefact thực của D03/D04 trước khi triển khai các Worker tương ứng.

## Tasks và kiểm chứng

- [Tasks](../../features/SPEC-D05-terraform-infra/tasks.md) và [ma trận kiểm chứng](../../features/SPEC-D05-terraform-infra/verification.md).
- Kiểm tài liệu bằng `speclint check specs docs` và kiểm drift bằng `gen-contracts --locked` qua Cargo.
