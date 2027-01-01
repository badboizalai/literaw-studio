---
id: CHG-0102
title: Làm trơn trường Liquify tại biên elip
spec: SPEC-R05
status: Approved
owner: Imaging Lead
---
# CHG-0102 — Làm trơn trường Liquify tại biên elip

## Vấn đề

AC-R05-04 yêu cầu trường có đạo hàm liên tục tại biên elip và dịch chuyển bằng 0 ngoài elip. Contract §3 yêu cầu trường áp lên ảnh là B-spline lập phương đều, nội suy đúng giá trị tại mọi nút. [SPEC-R05](../../features/SPEC-R05-face-liquify/spec.md), [warp-math.md](../../features/SPEC-R05-face-liquify/contracts/warp-math.md)

Trong mỗi ô lưới, mỗi thành phần của trường là một đa thức bậc tối đa 3 theo từng trục. Nếu đa thức bằng 0 trên phần mở bên ngoài elip của một ô cắt qua biên, nó bằng 0 trong cả ô. Nhưng phép đo dưới đây tìm thấy nút trong elip `(62, 24)` có dịch chuyển 0,01699289 px, trong cùng ô với nút ngoài elip `(63, 23)`. Nội suy đúng giá trị tại nút trong ô này mâu thuẫn với trường bằng 0 ở phần ngoài.

Nếu đặt trường về 0 bằng nhánh tại biên, trường tham chiếu hiện tại bị gián đoạn vì giá trị trên biên khác 0. Muốn nối trơn C¹ với 0 trên cung elip ngay trong ô, đa thức phía trong phải có bình phương phương trình elip làm nhân tử. Nhân tử này có bậc 4 theo mỗi trục, vượt bậc 3 của ô lưới.

## Số đo

CPU tham chiếu `FieldSpline` trên 50 mặt SYN-FACE của repo, với `eye_size = 50` và yaw tối đa 15°. Thử cùng hình học tại 6000×4000 và 9504×6336. Quét 3600 góc mỗi mặt và độ phân giải với bước 0,1°. Đo đạo hàm hướng bán kính bằng sai phân một phía từ `r = 0,9999` tới `r = 1`.

| Chỉ số | Ngưỡng | Cực đại |
|---|---:|---:|
| Độ dịch chuyển tại `r = 1` | ≤ 0,0001 px | 0,00356539 px |
| Độ dịch chuyển ngoài elip, đo tại `r = 1,0001` | 0 px | 0,00352767 px |
| Độ lớn đạo hàm hướng bán kính tại biên | ≤ 0,0001 px/px | 0,00027684 px/px |
| Độ nhảy gradient ở giao điểm ô nội bộ | ≤ 0,02 px/px | 0,00000329 px/px |
| Chênh lệch % đổi độ rộng mắt trái giữa 24 MP và 61 MP | ≤ 0,2 điểm % | 0,00000043 điểm % |

Tái lập bằng `cargo test -p literaw-retouch --bench liquify -- --ignored --nocapture`. Ca TC-UNIT-LIQ-005 được chạy riêng vì trường tham chiếu hiện tại trượt điều kiện biên.

## Đề xuất

Giữ lưới và prefilter B-spline hiện có. Định nghĩa trường áp lên ảnh bằng tích của spline và một trọng số bậc năm chuyển tiếp C² từ 1 về 0 trong dải phía trong sát biên elip. Thử `1 − 1/32 ≤ r ≤ 1`, tương ứng một bước lưới theo bán kính chuẩn hóa. Quy định nội suy đúng nút ở miền trọng số bằng 1 và cho phép trọng số giảm giá trị nút trong dải chuyển tiếp.

Đo thử trọng số này trên cùng 50 mặt, hai độ phân giải và 3600 góc bằng bản sao tạm của probe (không có trong repo). Cột "Tổ hợp mạnh" đặt `eye_size`, `jaw_vline`, `nose_length`, `mouth_size`, `smile` = 100 và `face_width`, `chin` = −100, chưa qua `scale_to_caps` hay λ:

| Chỉ số | Ngưỡng | `eye_size = 50` | Tổ hợp mạnh |
|---|---:|---:|---:|
| Dịch chuyển tại và ngoài biên | ≤ 0,0001 px / 0 px | 0 | 0 |
| Đạo hàm hướng bán kính tại biên | ≤ 0,0001 px/px | < 0,00000001 | 0,00000015 |
| Độ nhảy gradient ở giao điểm ô nội bộ | ≤ 0,02 px/px | 0,00000329 | 0,00005179 |
| Chênh lệch 24 MP và 61 MP | ≤ 0,2 điểm % | 0,00000043 | 0,00000088 |
| Phần dịch chuyển bị bỏ trong dải | — | 0,0063 px | 0,234 px |
| Gradient thêm vào do trọng số | — | 0,00028 px/px | 0,0088 px/px |

Chưa đo ảnh hưởng của trọng số tới det J, `protect_lines` và parity GPU.

CPU và WGSL dùng cùng trường đã nhân trọng số. Tính det J, nghịch đảo số, đo độ cong nền, chặn theo tile và halo từ trường đó. Chạy lại các kiểm tra trần slider, biên, nghịch đảo, parity và ngân sách hiện hành trước khi nối render.

## Quyết định

Tech Lead duyệt ngày 2027-01-01 theo ủy quyền của chủ dự án:

- Dùng trọng số bậc năm C² trên dải `1 − 1/32 ≤ r ≤ 1`. Nội suy đúng nút áp dụng ở miền trọng số bằng 1.
- CPU, WGSL, det J, nghịch đảo số, `protect_lines`, số đo và export dùng cùng một trường đã nhân trọng số.
- Mọi ngưỡng AC, trần slider và ngân sách giữ nguyên. Đo lại det J, `protect_lines`, trần slider và nghịch đảo trên trường mới trước khi viết WGSL. Nếu một ngưỡng không đạt thì báo lại, không đổi ngưỡng.
