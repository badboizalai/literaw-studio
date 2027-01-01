---
id: CHG-0101
title: "SPEC-L03 — Footprint hạt phim theo đáp ứng resample"
spec: SPEC-L03
status: Approved
owner: Imaging Lead + Tech Lead
---
# CHG-0101 — Footprint hạt phim theo đáp ứng resample

## Lý do

Công thức cố định ở [hợp đồng toán §6](../../features/SPEC-L03-effects/contracts/effects-math.md) vượt ngưỡng của [AC-L03-04](../../features/SPEC-L03-effects/spec.md) ngay trên CPU tham chiếu. Với khung V 8256 × 5504 và size 40, ô lớn nhất có cạnh `c = 3,7541` px L0, hai ô còn lại có cạnh 1,8771 và 0,9385 px. L0 giữ ba octave. Preview L2 có `p = 4`, chỉ giữ octave đầu rồi chuẩn hóa trọng số về 1 và áp `κ = 0,9385`. Mỗi điểm lấy một mẫu của octave đầu tại tâm footprint. Trung bình vùng 4 × 4 của L0 làm giảm phương sai ngay trong từng octave. Ở export 50%, `p = 2` giữ hai octave đầu với `κ = 1`, sau đó đáp ứng Lanczos-3 của N17 quyết định lượng hạt còn lại.

Các bước trên đã cố định theo REQ-L03-08 và REQ-L03-22. Bản WGSL đạt parity với CPU sẽ tái lập độ lệch đo được.

## Đo lặp lại

```sh
cargo test -p literaw-testkit --test effects_golden -- --nocapture
```

TC-GOLD-FX-002 dùng xám phẳng `Ψ(Y) = 0,5`, grain 60/40/60, seed 0, FastHash `b3:0123456789abcdef0123456789abcdef`. Lấy vùng 1024 × 1024 bắt đầu tại (3072, 2048) trong khung 45,44 MP, dùng gốc toàn ảnh để tính hạt. Preview fit-screen lấy L2 với khung đích 2064 × 1376 và bilinear N17. Export 50% dùng N16 với footprint 2 rồi qua Lanczos-3 N17. Tham chiếu lấy trung bình vùng trên RGB tuyến tính của N16 L0 rồi đổi sang Ψ để đo. Bỏ 8 pixel biên mỗi phía ở kích thước đích. Kết quả chạy CPU trên WSL:

| So sánh | σ thực tế | σ L0 area cùng kích thước | Sai lệch | Cổng |
|---|---:|---:|---:|---:|
| Preview L2 | 0,056480 | 0,039331 | +43,60% | ±10% |
| Export 50% | 0,057033 | 0,051580 | +10,57% | ±10% |

Phổ preview cao hơn **2,35 / 2,82 / 4,29 dB** trong các dải (0, 1/8], (1/8, 1/4] và (1/4, 1/2] chu kỳ mỗi pixel đầu ra. Phép đo cộng năng lượng periodogram cửa sổ Hann 32 mẫu theo cả hai trục. Giới hạn là 1,5 dB mỗi dải.

## Đề xuất

- Ở footprint 1, dùng trường hạt chuẩn L0 với seed tất định và tọa độ V. Với footprint lớn hơn 1, thay phép cắt octave, chuẩn hóa lại và nhân κ bằng quy tắc lọc theo footprint thực tế. Cập nhật REQ-L03-08 và hợp đồng toán §6 sau khi phương án được duyệt.
- Dùng trung bình phần RGB tuyến tính do hạt thêm vào tại các vị trí L0 làm tham chiếu preview. Với export 50%, hiệu chỉnh bộ lọc grain trước resize theo đáp ứng Lanczos-3 của N17 để khớp phương sai của tham chiếu area-average. Áp lọc ở N16 trước khi N17 resize.
- Nghiệm thu theo giới hạn AC-L03-03 và AC-L03-04. Trước khi chốt quy tắc mới, đo σ và phổ của CPU tham chiếu trên toàn fixture 45 MP rồi xác minh lại bằng WGSL, N17 và preview Tier B. Tăng `impl_version` N16 theo Q1 khi đổi công thức.

## Quyết định

Tech Lead duyệt ngày 2027-01-01 theo ủy quyền của chủ dự án. Ngưỡng của AC-L03-03 và AC-L03-04 giữ nguyên; công thức mới chỉ được chốt khi CPU tham chiếu đạt cả hai trên fixture 45 MP. Preview và export dùng cùng một quy tắc theo footprint. Bằng chứng hiện tại là kiểm chứng cục bộ N16/N17 trên CPU.
