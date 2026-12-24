# Spike S-P06-1 (T-P06-14) — λ, b và thứ tự hợp thành của tone curve

Dùng thẳng `CurveResolved`, Π và DRT của sản phẩm; test khóa thứ tự `C∘F∘G∘P` trùng từng bit với `CurveResolved::bake`. Kết quả và kết luận: `specs/features/SPEC-P06-tone-curve/verification.md` §3.

```bash
cargo test --manifest-path spikes/curve-tuning/Cargo.toml
# Bảng số trên chart tổng hợp, hoặc trên PNG trong một thư mục:
cargo run --release --manifest-path spikes/curve-tuning/Cargo.toml -- report [thư-mục-PNG]
# Gói chấm mù A/B/C:
cargo run --release --manifest-path spikes/curve-tuning/Cargo.toml -- blind <thư-mục-PNG> <thư-mục-ra> <seed>
```

## Kịch bản chấm mù (10 ảnh, 3 người)

1. Xuất 10 ảnh trung tính sang PNG RGB sRGB (chưa áp curve), cạnh dài khoảng 2000 px. Ảnh 16 bit được hạ xuống 8 bit; PNG xám bị từ chối.
2. Chạy `blind`. Mỗi ảnh có 3 lượt, mỗi lượt 3 biến thể đã xáo; mỗi ảnh dùng một preset VN/CN kế tiếp:
   - `lambda`: Shadows +60, Highlights −60 với λ = 0,15 / 0,20 / 0,24.
   - `fade`: lift 60 với fade_k = 0,15 / 0,20 / 0,25.
   - `order`: lift 50 + curve B neo (0; 0) với `C∘F∘G∘P` / `F∘C∘G∘P` / `F∘G∘C∘P`.
3. Người tổ chức giữ `key.csv`, chỉ phát ảnh và `scores.csv`. Ba người chấm độc lập trên màn hình đã cân, cùng điều kiện xem, ghi biến thể tốt nhất và biến thể không chấp nhận được.
4. Ghép `scores.csv` với `key.csv`. Đề xuất: giữ giá trị v1 trừ khi một phương án khác được chọn ở ≥ 2/3 số lượt (20/30); Imaging quyết định cuối.

Giới hạn: PNG đã là ảnh hiển thị nên vùng sáng HDR trên 1,0 không được kiểm; chỉ áp phần `curve` của preset, không áp WB/tone/HSL/grading.
