---
id: CHG-0098
title: Giữ đường thẳng nền bằng điểm neo thay cho dải trọng số trong SPEC-R05
spec: SPEC-R05
status: Approved
owner: Imaging Lead
---
# CHG-0098 — `protect_lines` với trường TPS

Tech Lead duyệt ngày 2026-12-31. Số đo dưới đây được ghi khi trình duyệt.

## Vấn đề
Sau CHG-0093, `protect_lines` không đạt REQ-R05-14 và AC-R05-09 trên SYN-LINES (`face_width` −100, đường cách viền mặt 0,05·W, export 6000×4000):

| Đo trên trường áp lên ảnh | Yêu cầu | Thực đo |
|---|---:|---:|
| Độ cong lớn nhất khi bật | ≤ 1 px | 2,63 px |
| Mức giảm % đổi độ rộng mặt khi bật | ≤ 20 % | 56,5 % |
| λ_eff khi bật | — | 0,437 (gập) |

Nguyên nhân: dải ω ép trường về 0 trong khoảng 0,02·W đến 0,04·W quanh đường, trong khi ngay ngoài dải trường TPS còn dịch cỡ 0,05·W. Trường phải giảm nhanh hơn 1 px/px nên gập, và λ_fold thu nhỏ cả mặt. Dải này cũng chỉ rộng khoảng một ô lưới (0,034·W), nên B-spline còn dao động trên đường.

Test trước CHG-0093 kiểm det J chỉ tại nút và đo độ cong bằng nội suy song tuyến, không phải trường B-spline áp lên ảnh. Trường MLS khi đó cũng yếu hơn ở ngoài mặt: đường 0,05·W cong 26 px khi tắt bảo vệ, nay là 54 px.

## Số đo các phương án
Cùng cảnh, cùng bộ giữ hình học. Cột cong là lớn nhất trên 4 đường nền.

| Phương án | λ_eff | Cong (px) | % đổi rộng mặt (tắt: −9,76) |
|---|---:|---:|---:|
| ω, bán kính 0,04·W (hiện tại) | 0,437 | 2,63 | −4,24 |
| ω, bán kính 0,06·W | 0,578 | 2,53 | −5,65 |
| ω, bán kính 0,08·W | 0,457 | 0,21 | −4,51 |
| Neo trên đường, cách 0,05·W, kèm ω | 1,000 | 1,33 | −9,73 |
| Neo trên đường, cách 0,05·W, không ω | 1,000 | 0,30 | −9,73 |
| Neo trên đường, cách 0,03·W, không ω | 1,000 | 0,26 | −9,73 |

Trong các bán kính ω đã đo (0,02–0,10·W), không bán kính nào đạt cả hai yêu cầu.

## Đề xuất
Thay phép nhân `1 − ω` bằng điểm neo (`d = 0`) đặt trên các đoạn thẳng nền, cách nhau 0,05·W, trong elip r < 0,95 và ngoài vùng người. TPS tự chuyển tiếp mượt giữa mặt và đường. Giữ nguyên ngưỡng 1 px và 20 %.

Cần sửa REQ-R05-14, `warp-math.md` §7, `apply_protect_lines` và `protect_weight`.

## Rủi ro
- Trong cảnh này số điểm điều khiển tăng lên 256 (cách 0,05·W) hoặc 313 (cách 0,03·W). Thời gian giải tăng theo; chưa đo. Ngân sách 3 ms đã sát với trường không có neo thêm.
- Mới đo một mặt chính diện và một slider. Cần đo thêm mặt nghiêng, tổ hợp slider và đường đi sát viền mặt hơn 0,05·W.

## Quyết định

Tech Lead duyệt ngày 2026-12-31. Dùng điểm neo có dịch bằng 0 cách nhau 0,05·W trên đoạn thẳng nền, ở r < 0,95 và ngoài vùng người, trong cùng hệ TPS với các điểm điều khiển mặt. Quyết định này thay công thức dải ω của REQ-R05-14. Giữ ngưỡng cong ≤ 1 px và mất hiệu ứng đổi rộng mặt ≤ 20 %.

Bật lại test chấp nhận SYN-LINES. Đo bổ sung yaw 15–30°, tổ hợp slider và đường sát mặt hơn 0,05·W, ghi cả các trường hợp không đạt trong [verification.md](../../features/SPEC-R05-face-liquify/verification.md). Chỉ giới hạn số neo nếu phép đo thời gian giải cho thấy cần thiết.
