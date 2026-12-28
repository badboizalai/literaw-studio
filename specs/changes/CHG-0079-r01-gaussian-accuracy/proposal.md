---
id: CHG-0079
title: Chốt sai số và bộ lọc Gaussian dải thô của R01
spec: SPEC-R01
status: Approved
owner: Imaging Lead
---
# CHG-0079 — Sai số Gaussian dải thô của R01

## Vấn đề

[Hợp đồng da §3](../../features/SPEC-R01-skin-smoothing/contracts/skin-common.md) yêu cầu IIR bậc 3 Young–van Vliet (1995) khi σ > 4 và sai số năng lượng đáp ứng xung ≤ 1%. [Kế hoạch §6](../../features/SPEC-R01-skin-smoothing/plan.md) yêu cầu kiểm tra σ = 200 px (mặt rộng 2500 px). Công thức hệ số và quy đổi σ sang q đã công bố cho bộ lọc 1995 xác định một đáp ứng vượt ngưỡng, kể cả trong vùng trong ảnh với mặt nạ toàn 1.

## Đo đối chứng ở σ = 200 px

Xung đơn vị trên lưới 8192 × 8192, tích lũy f64. Do đáp ứng tách được theo hai trục, tính tích của các phép đo 1D. Chuẩn G là Gaussian rời rạc chuẩn hóa, giữ tới ±8σ mỗi trục. Gọi H là đáp ứng cần đo và E(X) = Σ X². Hai cột ghi sai khác năng lượng `|E(H)/E(G) − 1|` và năng lượng phần dư `E(H − G)/E(G)`.

| Phương pháp | Sai khác năng lượng | Năng lượng phần dư |
|---|---:|---:|
| Young–van Vliet 1995, công thức đã công bố | **56,0578%** | **10,7719%** |
| Young–van Vliet 1995, đối chiếu thêm với chuẩn hữu hạn ±3σ | **54,3998%** | **10,3939%** |
| Tháp trung bình 2×2, xung tại góc ô giảm mẫu (0, 0) | **6,2549%** | **9,4478%** |
| Cùng tháp, xung tại (63, 63) gần tâm ô | **6,2549%** | 0,2463% |
| Van Vliet–Young–Verbeek 1998, bậc 3, khớp phương sai | **1,3724%** | 0,0352% |
| Van Vliet–Young–Verbeek 1998, bậc 4, khớp phương sai | 0,4644% | 0,0031% |

- **IIR 1995.** Dùng q = 0,98711σ − 0,96330 và công thức của tác giả. Lọc xuôi rồi ngược trên từng trục. Năng lượng 2D là 3,104672212 × 10⁻⁶, so với 1,989436789 × 10⁻⁶ của Gaussian chuẩn. Tích phân phổ theo Parseval với 8192 tần số/trục cho 3,104672213 × 10⁻⁶, xác nhận sai khác đến từ hàm truyền. Công thức công bố cũng vượt 1% tại σ = 4,01 (8,4684%) và σ = 80 (7,0950%). [Bài báo 1995](https://doi.org/10.1016/0165-1684(95)00020-E) · [Công thức hệ số và truy hồi, phương trình 98–101](https://repository.tudelft.nl/file/File_54afc9f9-943f-4dcd-99c1-6347f262e2c7#page=59).
- **Tháp.** Bảy lần trung bình 2×2 cho σ/128 = 1,5625. Lọc tách trục bán kính 5 ở mức thô rồi nâng mẫu song tuyến tính theo tâm pixel. Mọi vị trí xung trong cùng ô 128² cho tín hiệu mức thô giống nhau. Với hai xung cách nhau 127 px trên cả hai trục, hai đáp ứng chuẩn khác nhau. Bất đẳng thức tam giác cho cận dưới khoảng 9,13% năng lượng phần dư cho ít nhất một trong hai xung đối với phương án chỉ dùng mức thô này.
- **IIR 1998.** Dùng các cực công bố, chọn q sao cho phương sai đáp ứng xung bằng σ² rồi đo bằng cùng phép tích phân phổ. Kết quả là số đo bộ lọc vô hạn trên xung, trước khi xét cách xử lý biên và chi phí ROI. [Bài báo 1998](https://doi.org/10.1109/ICPR.1998.711192) · [Phương trình cực và phương sai 45–47](https://www.ipol.im/pub/art/2013/87/article_lr.pdf#page=15).

## Đề xuất chờ duyệt

- Giữ ngưỡng 1% và ghi công thức sai khác năng lượng trong hợp đồng. Báo thêm năng lượng phần dư trên các pha xung để phát hiện lệch tâm do giảm mẫu.
- Thử IIR 1998 bậc 4 cho dải thô CPU, kiểm toàn dải σ và biên ảnh. Với đường GPU, thử mức giảm mẫu nông hơn hoặc giữ thông tin vị trí trong ô thô, rồi xác nhận parity và ngân sách ở T-R01-08.
- Tiếp tục T-R01-02 sau khi chốt thuật toán và chỉ số. Các ngưỡng tái hợp, rò mặt nạ và ổn định dải đa phân giải vẫn theo AC-R01-02.

## Phê duyệt

Tech Lead (chủ dự án ủy quyền), 2026-12-28.

- Dải thô CPU, σ_px > 4: Van Vliet–Young–Verbeek 1998 bậc 4, q khớp phương sai σ². Thay cho Young–van Vliet 1995.
- Giữ ngưỡng ≤ 1% ở mọi σ dùng tới, cho **cả hai** chỉ số `|E(H)/E(G) − 1|` và `E(H − G)/E(G)`.
- Đường GPU để T-R01-08 chốt với cùng hai chỉ số, đo trên nhiều pha xung; giảm mẫu nông hơn nếu cần.
- Đã tính lại độc lập ở σ = 200 px: 1995 lệch 56,058% (σ thực 165,3); 1998 bậc 4 lệch 0,464%, phần dư 0,0031%.
