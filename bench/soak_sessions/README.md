# Soak 500 session + benchmark patch path (TC-PERF-PIPE-001, -003)

Chạy:

```
cargo bench -p literaw-core --bench params
```

Bench chạy soak trước (500 lần mở/đóng `ParamStore`, Linux đọc `VmRSS` từ `/proc`), rồi
criterion đo `patch_path_slider` và `params_hash_all`. Soak panic nếu RSS tăng ≥ 5% hoặc
`ParamStore` > 1 MB.

Soak không tạo ảnh 24 MP: `EditSession` params + store không chứa cache ảnh (AC-P02-16).

## Kết quả đo (WSL2 Ubuntu 24.04, release bench profile)

| Chỉ số | Mục tiêu | Thực đo |
|---|---|---|
| Soak 500 session, tăng RSS | < 5% | +0.19% (4320 → 4328 KiB) |
| `size_of` ParamStore | ≤ 1 MB | 536 B |
| `patch_path_slider` (merge + validate + hash) | ≤ 1 ms p95 | ≈ 82 µs (trung bình, criterion) |
| `params_hash_all` | ≤ 50 µs | ≈ 16 µs (trung bình, criterion) |

Giới hạn: số là trung bình criterion, chưa phải p95, và chạy trên WSL chứ không phải máy
CI Tier B (Q-P02-05). Đo p95 trên Tier B là việc của verification.md.
