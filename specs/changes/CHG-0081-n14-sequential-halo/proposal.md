---
id: CHG-0081
title: "SPEC-M01 — Tính halo N14 theo chuỗi mask"
spec: SPEC-M01
status: Approved
owner: Imaging Lead
---
# CHG-0081 — Tính halo N14 theo chuỗi mask

## Vấn đề

T-M01-09 và SPEC-M01 plan §2.2 lấy halo N14 theo bán kính lớn nhất của một kernel, cộng phần feather tại chỗ theo mô tả của task. REQ-M01-14 áp mỗi mask lên ảnh đã qua các mask trước. Một kernel bán kính `r₂` có thể đọc điểm cách tâm `r₂` đã được kernel bán kính `r₁` tính từ nguồn cách tâm `r₁ + r₂`. Lặp lại qua các mask chồng lấp làm vùng phụ thuộc nguồn tăng dần ngay cả khi feather bằng 0. REQ-M01-20 và DEC-045 yêu cầu export theo tile khớp toàn khung với ΔE00 max ≤ 0,1 khi chỉ có điều chỉnh cục bộ.

## Đo trên kernel P09

Dùng `SharpenResolved::apply_cpu_with` và độ sáng cảm nhận của N10D, ở L0 với amount 100, radius 1,0 px, detail 25, mask (ngưỡng biên sharpen) 0. Mỗi mask N14 có α = 1, feather = 0 và chỉ bật sharpness. Một hàng xám Rec.2020 tuyến tính đại diện cho ảnh có các hàng giống nhau. Hai ảnh có cùng giá trị 0,18 trong toàn vùng tile mở rộng. Một ảnh vẫn phẳng bên kia biên, ảnh kia nhảy lên 0,65 tại cột đầu tiên nằm ngoài halo 16 px. Bán kính kernel là 3 px. P11 làm tròn `roundup16(3)` thành 16 px.

So sánh lõi tile bên trái với render toàn khung bằng MT-1 (DRT v1 → Lab D50) và CIEDE2000. Hai chiều rộng lõi 512 và 1024 cho cùng số đo.

| Số mask sharpen | ΔE00 max, halo 16 px | Halo cộng dồn sau làm tròn | ΔE00 max, halo cộng dồn |
|---:|---:|---:|---:|
| 1 | 0 | 16 px | 0 |
| 2 | 0 | 16 px | 0 |
| 4 | 0 | 16 px | 0 |
| 8 | 0 | 32 px | 0 |
| 16 | 0,00815875 | 48 px | 0 |
| 32 | **12,45646856** | 96 px | **0** |

Ở pixel cuối lõi sau 32 mask, ảnh bước sáng có L* = 62,79482 và ảnh phẳng có L* = 49,41786. Tile nhận cùng dữ liệu nên phải trả cùng một giá trị cho cả hai. Trong miền L* của ảnh export, ΔE00 ≤ 0,1 buộc sai lệch L* ≤ 0,175 vì hệ số trọng số sáng S_L ≤ 1,75. Hai khoảng dung sai rời nhau. Do đó một tile chỉ đọc halo 16 px không thể đạt ngưỡng cho cả hai ảnh, bất kể thuật toán điền biên. Đường đối chứng dùng halo cộng dồn khớp từng bit với toàn khung cho mọi hàng trong bảng.

### Tái hiện

Tạm lưu đoạn Rust dưới đây vào `crates/literaw-core/tests/n14_local.rs` rồi chạy `cargo test -p literaw-core --test n14_local -- --nocapture`. Kiểm tra halo cộng dồn đi qua các assert bit-identical. Assert cuối tái hiện lỗi của halo lớn nhất với mã thoát 101.

```rust
use literaw_color::curvespace::{perceptual_luma, perceptual_luma_inv};
use literaw_color::drt::DRT_V1;
use literaw_color::measure::{Mt0, delta_e_2000};
use literaw_core::nodes::sharpen::SharpenResolved;
use literaw_core::tiles::roundup16;

fn render(row: &[[f32; 3]], masks: usize) -> Vec<[f32; 3]> {
    let mut out = row.to_vec();
    let sharpen = SharpenResolved::from_params(100, 1.0, 25, 0, 0).unwrap();
    for _ in 0..masks {
        sharpen.apply_cpu_with(
            &mut out,
            row.len(),
            1,
            |rgb| perceptual_luma(&DRT_V1, rgb),
            |luma| perceptual_luma_inv(&DRT_V1, luma),
        );
    }
    out
}

// TC-GOLD-MASK-007: diagnostic for the N14 tile halo rule.
#[test]
fn max_halo_diagnostic() {
    let metric = Mt0::new().unwrap();
    let de = |a, b| delta_e_2000(metric.mt1(a), metric.mt1(b));
    let mut worst = 0.0_f64;
    let max_halo = roundup16(3) as usize;
    for edge in [512, 1024] {
        let mut step = vec![[0.18; 3]; edge + 128];
        step[edge + max_halo..].fill([0.65; 3]);
        let flat = vec![[0.18; 3]; step.len()];
        assert_eq!(step[..edge + max_halo], flat[..edge + max_halo]);
        for masks in [1, 2, 4, 8, 16, 32] {
            let full = render(&step, masks);
            let flat = render(&flat, masks);
            let max_de = |tile: &[[f32; 3]]| {
                tile[..edge]
                    .iter()
                    .copied()
                    .zip(full.iter().copied())
                    .map(|(a, b)| de(a, b))
                    .fold(0.0_f64, f64::max)
            };
            let rounded_max = max_de(&render(&step[..edge + max_halo], masks));
            let sum_halo = roundup16(3 * u32::try_from(masks).unwrap()) as usize;
            let summed = render(&step[..edge + sum_halo], masks);
            for (a, b) in summed[..edge].iter().zip(&full) {
                assert_eq!(a.map(f32::to_bits), b.map(f32::to_bits));
            }
            let separation = max_de(&flat);
            let seam = edge - 1;
            worst = worst.max(rounded_max);
            eprintln!(
                "tile={edge} masks={masks} max={rounded_max:.8} sum={:.8} separation={separation:.8} L* at seam={:.8}/{:.8}",
                max_de(&summed),
                metric.mt1(full[seam])[0],
                metric.mt1(flat[seam])[0]
            );
        }
    }
    assert!(
        worst <= 0.1,
        "rounded max halo exceeds ΔE00 <= 0.1: {worst}"
    );
}
```

## Thay đổi đề xuất

1. Khai báo halo đầu vào của N14 theo chuỗi phụ thuộc đang chạy ở level/chất lượng hiện tại. Với các tầng tuần tự, cộng bán kính phụ thuộc không gian của từng tầng đọc ảnh đã chỉnh. Khi có nhánh độc lập, lấy đường phụ thuộc dài nhất, kể cả refine và feather tại chỗ của α. Alpha phụ thuộc đầu vào N14 nên chỉ cộng dọc đường từ alpha đến lõi đầu ra. Feather lấy từ pass toàn ảnh và điều chỉnh từng pixel có bán kính cục bộ bằng 0.
2. Đưa halo đã tính của N14 vào TilePlanner trước bước làm tròn 16 px. CPU và WGSL có thể chạy từng mask nặng theo nhiều lượt và cắt vùng hợp lệ dần. Nếu chọn trao đổi dữ liệu biên giữa các lượt, mỗi lượt phải lấy halo từ ảnh trung gian đã tính đủ. Chỉ gộp trong một lượt khi các phụ thuộc của lượt có thể được cấp đầy đủ.
3. Bổ sung vào kiểm thử tile của M01 một cặp ảnh có bước sáng ngoài halo đơn lẻ và nhiều mask chồng lấp. Kiểm tra cả tile 512 và 1024, giới hạn ΔE00 gốc và sự lặp lại bit-identical. Đo tài nguyên và thời gian cho các chuỗi nặng ở T-M01-15 trước khi chọn cách chạy GPU.

Đề xuất thuộc phạm vi SPEC-M01. Giữ giới hạn bốn mask nặng ở interactive và áp đầy đủ theo thứ tự ở settled/export. Phép đo chỉ dùng sharpen, không có pass toàn cục. Chờ Imaging Lead và Tech Lead duyệt trước khi tiếp tục T-M01-09.

## Phê duyệt

Tech Lead (chủ dự án ủy quyền), 2026-12-28.

- Duyệt cả ba thay đổi. Halo N14 = tổng bán kính dọc đường phụ thuộc dài nhất, làm tròn 16 px sau khi cộng; giữ ngưỡng ΔE00 ≤ 0,1.
- Mask không chạy kernel không gian góp bán kính 0, nên ảnh thường gặp không tốn thêm halo.
- Bản CPU tham chiếu làm trong T-M01-09; cách chạy GPU cho chuỗi nặng chọn sau phép đo ở T-M01-15.
