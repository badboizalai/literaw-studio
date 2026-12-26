# libraw-oracle (dev-only, báo cáo, không gate)

So demosaic của LiteRAW (CPU) với LibRaw `dcraw_process` (AHD cho Bayer, 3-pass cho X-Trans)
trên bộ G2 và ghi báo cáo HTML (Q-P03-03, Q-P03-08). Không nằm trong binary phát hành.

```
cargo run --release -p libraw-oracle -- testdata/raw/g2 -o target/libraw-oracle.html
```

- Đo trên crop giữa ≤ 1728×1152, bỏ viền 16 px và pixel clip.
- Hệ số mỗi kênh (LibRaw → LiteRAW) được fit bình phương tối thiểu trước khi đo, nên khác biệt
  black/white/WB không tính vào PSNR/ΔE.
- ΔE00 dùng `cam_xyz` của file; file không có ma trận thì để trống.
- Đây là so hai thuật toán khác nhau, không phải chuẩn chất lượng (gate chất lượng: AC-P03-03).
