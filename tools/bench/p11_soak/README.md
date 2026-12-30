# Soak P11 (TC-PERF-PYR-006)

`bash tools/bench/p11_soak/run.sh [số vòng]` chạy `open_close_soak_keeps_memory_flat` (`crates/literaw-testkit/tests/pyramid_golden.rs`):
mỗi vòng dựng pyramid, render preview L2, xuất toàn cỡ theo tile rồi đóng session; ảnh tổng hợp 24 MP và 61 MP xen kẽ.

Đạt khi RSS tăng < 5 % so với vòng 10–11 (tính riêng từng cỡ ảnh) và VRAM về mức nền ±32 MB.

Bài soak chưa được chạy lần nào (mới biên dịch và qua clippy).

Chưa đo: luồng mở/đóng của `literaw-app` (chưa nối, T-P11-20), RAM < 400 MB sau 60 s không session,
working set Windows (RSS chỉ đọc được trên Linux; trên Windows chỉ còn phép kiểm VRAM).
