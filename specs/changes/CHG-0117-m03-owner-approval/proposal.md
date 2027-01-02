---
id: CHG-0117
title: SPEC-M03 nhận phê duyệt model theo ủy quyền của chủ dự án
spec: SPEC-M03
status: Approved
owner: Tech Lead
---
# CHG-0117 — SPEC-M03 nhận phê duyệt model theo ủy quyền của chủ dự án

Quyết định theo ủy quyền của chủ dự án, 2027-01-02. Nội dung quyết định, số đo và phần không bao gồm nằm ở [CHG-0116](../CHG-0116-m04-approve-face-models/proposal.md).

## Thay đổi

- AC-M03-01: "ship sau Legal" thành "ship sau `approval`".
- Q11: phần chấp nhận rủi ro dataset do chủ dự án, hoặc người được ủy quyền, quyết định bằng văn bản. Detector và landmark chuyển sang `ship: true`, hạn 2027-07-02.
- Phần thông báo quyền riêng tư của Q11 (DEC-026, BLK-011) **vẫn mở** và vẫn chặn bản phát hành công khai.
- Ghi nhận: feature flag `face_analysis` nêu ở Q11 chưa có trong mã. Vì vậy bản release có đủ file model sẽ chạy phân tích khuôn mặt ngay; phải có cờ hoặc kết luận quyền riêng tư trước khi phát hành.
