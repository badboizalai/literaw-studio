---
id: CHG-0118
title: SPEC-M05 nhận phê duyệt Segmenter theo ủy quyền của chủ dự án
spec: SPEC-M05
status: Approved
owner: Tech Lead
---
# CHG-0118 — SPEC-M05 nhận phê duyệt Segmenter theo ủy quyền của chủ dự án

Quyết định theo ủy quyền của chủ dự án, 2027-01-02. Nội dung quyết định, số đo và phần không bao gồm nằm ở [CHG-0116](../CHG-0116-m04-approve-face-models/proposal.md).

## Thay đổi

- REQ-M05-01: "`approval` Legal còn hiệu lực" thành "`approval` còn hiệu lực".
- Mục phụ thuộc "Người" và Q9: Segmenter có ONNX fp32 đạt parity và `approval` tới 2027-07-02, nên `ship: true`. Multiclass giữ `ship: false`.
- Kiểm chứng theo nhóm ảnh và Monk trước khi bật áp tự động giữ nguyên.
