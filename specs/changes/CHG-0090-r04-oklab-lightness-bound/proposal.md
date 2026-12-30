---
id: CHG-0090
title: Phạm vi xấp xỉ độ sáng Oklab trong SPEC-R04
spec: SPEC-R04
status: Approved
owner: Imaging Lead
---
# CHG-0090 — Phạm vi xấp xỉ độ sáng Oklab

## Vấn đề

[Hợp đồng toán màu SPEC-R04 §1](../../features/SPEC-R04-eyes-teeth-lips/contracts/feature-color-math.md#1-ký-hiệu) và TC-UNIT-FEAT-004 của T-R04-02 yêu cầu sai số của `L* ≈ 116·L − 16` nhỏ hơn 0,6 khi C*ab ≤ 15. Đây là quan hệ giữa hai tọa độ màu đã xác định. Hai màu Rec.2020 hợp lệ có C*ab dưới 15 đã vượt ngưỡng, nên thay đổi cách tính thống kê ROI cũng không thể đáp ứng điều kiện này.

## Số đo

Đổi Oklab sang Rec.2020 tuyến tính bằng `OklabWork::to_work` rồi đo CIELAB D50 với Bradford qua `Mt0::lab(rgb, 1.0)`. Phép đo này kiểm quan hệ giữa các tọa độ trên cùng một mẫu RGB, trước DRT. Phép kiểm trần đầu ra trong §5 dùng MT-1 sau trộn và gamut mapping.

| Mẫu | L Oklab | a Oklab | b Oklab | C*ab | L* đo được | 116·L − 16 | Sai số tuyệt đối |
|---|---:|---:|---:|---:|---:|---:|---:|
| Trung tính | 0,26724138 | 0 | 0 | 0,00000385 | 15,00000038 | 15 | 0,00000038 |
| Chroma 0,044, hue 335° | 0,26724138 | 0,03987754 | −0,01859520 | 14,96570694 | 14,37560796 | 15 | **0,62439204** |
| Chroma 0,044, hue 340° | 0,65517241 | 0,04134648 | −0,01504889 | 14,96961968 | 59,39435959 | 60 | **0,60564041** |

Để tái hiện, lưu khối Rust dưới đây tạm vào `crates/literaw-retouch/tests/feature_stats.rs` rồi chạy `cargo test -p literaw-retouch --test feature_stats -- --nocapture`. Lần chạy trên Rust 1.97.0 dừng với mã 101 và thông báo `maximum error=0.62439204`.

```rust
//! SPEC-R04 CPU reference statistics and vesselness.

use literaw_color::{measure::Mt0, oklab::OklabWork};

// TC-UNIT-FEAT-004: low-chroma L* approximation over the SYN-EYE lightness range.
#[test]
#[allow(clippy::cast_possible_truncation)] // MT-0 takes f32 working pixels.
fn oklab_lightness_approximates_lab_d50() {
    let oklab = OklabWork::new().unwrap();
    let measure = Mt0::new().unwrap();
    let mut max_error = 0.0_f64;
    for (approx, chroma, hue) in [(15.0, 0.0, 0.0_f64), (15.0, 0.044, 335.0), (60.0, 0.044, 340.0)] {
        let lightness = (approx + 16.0) / 116.0;
        let (sin, cos) = hue.to_radians().sin_cos();
        let oklab_value = [lightness, chroma * cos, chroma * sin];
        let rgb = oklab.to_work(oklab_value).map(|v| v as f32);
        assert!(rgb.into_iter().all(|x| (0.0..=1.0).contains(&x)));
        let [actual, a_star, b_star] = measure.lab(rgb, 1.0);
        let c_star = a_star.hypot(b_star);
        assert!(c_star <= 15.0);
        let error = (actual - approx).abs();
        max_error = max_error.max(error);
        println!(
            "Oklab={oklab_value:?}, RGB={rgb:?}, L*={actual:.8}, C*ab={c_star:.8}, approx={approx}, error={error:.8}"
        );
    }
    assert!(max_error < 0.6, "maximum error={max_error:.8}");
}
```

## Đề xuất

- Dùng `116·L − 16` để giải thích các hằng ứng viên cho màu trung tính ở nhánh căn bậc ba của CIELAB (`Y/Y_n > 216/24389`). Bỏ cam kết sai số theo C*ab trong §1. Giữ phép đo MT-1 và toàn bộ giới hạn Lab D50 của §5.
- Sửa phần kiểm độ sáng của TC-UNIT-FEAT-004 để xác nhận quan hệ trên mẫu trung tính trong miền này và kiểm hai mẫu sắc độ bằng phép đo Lab D50. Giữ các phép thử thống kê tất định và ROI thiếu/rỗng trong cùng TC.
- Tiếp tục T-R04-02 sau khi duyệt điều kiện kiểm. Phần prepare, Frangi và spike Tier C/ISO 6400 còn chờ.

## Quyết định

Tech Lead duyệt đề xuất ngày 2026-12-30:

- `L* ≈ 116·L − 16` chỉ là cách giải thích các hằng ứng viên cho màu trung tính. Bỏ cam kết sai số theo C*ab ở §1 và trong TC-UNIT-FEAT-004.
- Mọi trần độ sáng trong §5 và các AC giữ nguyên trị số, tiếp tục kiểm bằng Lab D50 theo MT-1. Không test nào được lấy công thức xấp xỉ làm bằng chứng đạt trần.
- TC-UNIT-FEAT-004 kiểm quan hệ trên mẫu trung tính với `Y/Y_n > 216/24389`, kiểm hai mẫu sắc độ ở bảng trên bằng số đo Lab D50, và giữ các phép thử thống kê tất định và ROI thiếu hoặc rỗng.
