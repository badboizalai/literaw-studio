---
id: CHG-0087
title: Duyệt SPEC-M06 Heal / Clone / Xóa vật thể cổ điển
spec: SPEC-M06-heal-clone-remove
status: Approved
owner: Tech Lead
---
# CHG-0087 — Duyệt SPEC-M06 tại Gate S1/S2

Phê duyệt theo ủy quyền của chủ dự án. V1 có Heal, Clone và Remove cổ điển ở máy người dùng, phù hợp Concept §6/Q-10, Hiến chương và DEC-064. [Spec](../../features/SPEC-M06-heal-clone-remove/spec.md), [plan](../../features/SPEC-M06-heal-clone-remove/plan.md) và [tasks](../../features/SPEC-M06-heal-clone-remove/tasks.md) là cơ sở triển khai. Front matter tasks dùng `Active` theo speclint, từng task là `Todo`.

| Câu hỏi | Quyết định và lý do |
|---|---|
| Q1 | Giữ N04R sau N04N, trước N05, khớp DEC-063 và CHG-006 đã merge. Tái sử dụng registry, key và dirty propagation P02. `HealEnvelope` ở params v2, `/heal` nằm ở gốc sidecar v3 và snapshot theo DEC-160. R02 dùng lại thuật toán trên đầu vào N15. Neo chấm/nét theo EXIF nguồn để N04R vẫn trúng cache khi đổi hình học N17; handle chiếu bằng GeomMap hiện hành. |
| Q2 | V1 xử lý Remove cổ điển theo DEC-064. IPC `auto` hoặc mặc định phân giải `classic`; chỉ `classic` lưu ở Remove. Yêu cầu AI bị từ chối nguyên tử qua `E_INVALID_ARG`. Chưa có xác nhận license dataset, giữ hồ sơ model `dev_only: true`, `ship: false` ngoài lock phát hành. |
| Q3 | Hoãn Track B. Dữ liệu hợp lệ và hướng huấn luyện cần quyết định qua CHG sau 1.0; Remove cổ điển đáp ứng đường v1. |
| Q4 | Hoãn thử nghiệm ONNX/DirectML cho LaMa/MI-GAN cùng T-M06-09/10. DFT, parity và hiệu năng chưa được kiểm chứng. |
| Q5 | Giữ triển khai clean-room. Poisson và PatchMatch/exemplar chờ rà soát FTO bằng văn bản theo DEC-040/DEC-067. Giữ sau cờ, mặc định tắt cho tới khi qua FTO và cổng chất lượng. Phương án thay thế nếu cần thuộc CHG riêng. |
| Q6 | Poisson RGB tuyến tính, CPU f64 tham chiếu và GPU f32 khi đạt parity. Kiểm tra golden vùng tối. Hoãn miền log, giữ cùng không gian tuyến tính với đầu vào node. |
| Q7 | Giữ tỉ lệ patch nguồn bị dùng hơn 20 lần ≤ 5 % trên bộ kết cấu, PSNR, ngưỡng chấm mù ba retoucher và ngân sách FR-075. Định lượng lộ mẫu lặp trước khi bật mặc định. |
| Q8 | Dùng `view.before_after` (Backslash) đã đăng ký với `pre_retouch`. H/C/R theo scope Retouch. Y dùng cho chia đôi ở U04, Visualize Spots (FR-076, Could) và quét bụi hàng loạt (FR-077, Could) hoãn. |
| Q9 | Giữ trần 1 000 op/ảnh và bbox Remove ≤ 25 % diện tích ảnh nguồn. Giữ ngân sách nét chung M01, từ chối nguyên tử và gợi ý chia vùng lớn. |
| Q10 | Dùng `heal_*` và DTO F04/specta. `dev://heal-state` và hủy theo phiên phục vụ render vá với tập JobKind F04 hiện hành. `ret_blemish_apply` theo hợp đồng riêng của R02; `ret_heal_spot` trong API cũ sẽ đồng bộ thành `heal_add`. ToolKey vi/en theo DEC-007/010; bổ sung nhãn History khi triển khai. |

## Kiểm chứng và rủi ro còn mở

- Gate S1/S2 bao gồm quyết định phạm vi, thuật toán, contracts và kế hoạch test-first. [Verification](../../features/SPEC-M06-heal-clone-remove/verification.md) vẫn chờ triển khai và số đo Windows/GPU, golden và đánh giá người. Legal chưa thông qua FTO hoặc license dataset.
- FR-073/074/075, FR-076/077 và FR-090 là các yêu cầu liên quan. Giữ ngân sách NFR của spec. SRS/RTM/API, chỉ mục spec và sổ DEC được đồng bộ ở đợt riêng.
