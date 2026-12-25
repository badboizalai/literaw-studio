# Spike S-P07-1 (T-P07-15) — Tinh chỉnh hằng số HSL (N11) và Color Grading (N12)

Đo thực nghiệm các hằng số provisional (`HSL_CONSTS`: `hue_frac`, `lum_ev`, `gate_lo`/`gate_hi`; `GRADING_CONSTS`: `kappa`, `lum_ev`, `tau_min`, `tau_span`) trên 31 preset nghiên cứu VN/CN (`docs/06-research/presets_{vn,cn}.json`). Dùng thẳng `BandCenters`, `band_weights`, `chroma_gate`, `GradingResolved`, `zone_masks`, `skin_shift` của sản phẩm (`hsl-v1.0` / `cg-v1.1`); test đơn vị khóa `hsl_apply_with` với `HSL_CONSTS` trùng từng bit với `literaw_core::nodes::hsl::hsl_apply`.

Kết quả đo và khuyến nghị: `specs/features/SPEC-P07-hsl-color-grading/verification.md` §3.

```bash
cargo test --manifest-path spikes/hsl-tuning/Cargo.toml
# Bảng đo trên chart G1+G3 tổng hợp, hoặc trên thư mục ảnh PNG (G3/G4):
cargo run --release --manifest-path spikes/hsl-tuning/Cargo.toml -- report [thư-mục-PNG]
# Tạo gói chấm mù A/B/C cho Trend Curator + Imaging:
cargo run --release --manifest-path spikes/hsl-tuning/Cargo.toml -- blind <thư-mục-PNG> <thư-mục-ra> <seed>
```

## Kịch bản chấm mù (G3/G4, 31 preset VN/CN, 2–3 người chấm)

1. Chuẩn bị bộ ảnh chuẩn trung tính (chân dung G3 nhiều sắc da + cảnh có lá/trời G4, xuất PNG RGB sRGB chưa áp HSL/grading, cạnh dài ~2000 px). Ảnh 16 bit được hạ xuống 8 bit; PNG xám bị từ chối.
2. Chạy `blind`. Mỗi ảnh sinh 5 lượt chấm A/B/C (3 biến thể đã xáo tất định theo `seed`), ghép với các preset VN/CN hoạt động mạnh ở trục tương ứng:
   - `hue_frac`: `0,25 / 0,30 / 0,35` trên preset có dịch sắc mạnh (vd. `cn-qingcheng-01`, `vn-src-10`, `vn-nhat-01`).
   - `hsl_lum_ev`: `0,75 / 1,00 / 1,25` trên preset nâng sáng da Cam / trời Lam (vd. `vn-kem-01`, `vn-douyin-01`, `cn-lengbai-01`).
   - `kappa`: `0,12 / 0,15 / 0,18` trên preset grading đặc trưng (vd. `vn-kem-01`, `cn-hongkong-01`, `cn-meilade-01`).
   - `cg_lum_ev`: `0,35 / 0,50 / 0,65` với overlay Shadows lum `+40`, Highlights lum `−40` (vì 31 preset nghiên cứu chưa đặt `grading.*.l`).
   - `tau_min`: `0,15 / 0,22 / 0,28` với `blending = 0` và `blending = 50` trên preset grading 2 vùng (nhận diện tách vùng so với bậc thang).
3. Người điều phối giữ kín `key.csv`, chỉ phát ảnh và `scores.csv`. Trend Curator + Imaging chấm độc lập trên màn hình đã cân màu, đối chiếu mô tả look của preset và rào chắn da (DEC-037 / BR-013), điền phương án tốt nhất (`best`) và không chấp nhận (`unacceptable`).
4. Ghép `scores.csv` với `key.csv`. Quy tắc đề xuất trước khi đóng băng (trước Beta S8): giữ hằng số `hsl-v1.0` / `cg-v1.1` trừ khi một phương án khác được chọn ở ≥ 2/3 lượt và vẫn đạt cổng đơn điệu (`TC-UNIT-CG-002` ≥ 0,25) cùng cổng banding (`TC-GOLD-CG-001` ΔL* ≤ 0,5). Nếu đổi hằng số ⇒ mở CHG và tăng `HSL_IMPL_VERSION` / `CG_IMPL_VERSION`.

Giới hạn: PNG sRGB chỉ nằm trong [0, 1] (không kiểm vùng sáng HDR > 1,0); công cụ chỉ áp N11 (HSL) + N12 (Color Grading), không áp WB/tone/curve/LUT của preset.
