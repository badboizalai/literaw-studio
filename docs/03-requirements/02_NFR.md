# 02 — Yêu cầu phi chức năng (NFR)

| Mục | Nội dung |
|---|---|
| Mục đích | Chỉ tiêu đo lường được về hiệu năng, bộ nhớ, nền tảng, độ tin cậy, màu, bảo mật, riêng tư, tiếp cận, bản địa hóa, bảo trì. |
| Phạm vi | Toàn bộ sản phẩm; mỗi NFR có mục tiêu số, cách đo và loại test |
| Chủ sở hữu | BA/Product + Tech Lead + QA |
| Trạng thái | Draft v0.1 |
| Liên kết liên quan | 01_SRS_FUNCTIONAL.md, 04_RTM.md, ../08-qa/ |

## Định nghĩa phân cấp GPU và cấu hình tham chiếu
| Tier | GPU tham chiếu | RAM | Ổ đĩa | Dùng cho |
|---|---|---|---|---|
| Tier A (cao) | RTX 3060 / RX 6600 trở lên, VRAM ≥ 8 GB | 16 GB | NVMe SSD | Mục tiêu hiệu năng tốt nhất; AI mask/denoise nhanh |
| Tier B (trung — **chuẩn đo benchmark**) | GTX 1650 / RTX 2050 / Intel Arc A380 / Iris Xe 96EU / Radeon 680M, VRAM ≥ 4 GB (hoặc shared) | 16 GB (min 8 GB) | SATA/NVMe SSD | Mọi chỉ tiêu mặc định trừ khi ghi khác |
| Tier C (thấp) | iGPU cũ (HD 620), WARP/CPU | 8 GB | SSD/HDD | Chạy được ở "Chất lượng preview: Low"; không cam kết SLA hiệu năng; AI tắt mặc định |

**Cấu hình tối thiểu:** Windows 10 22H2+/11 64-bit, GPU hỗ trợ DirectX 12 (FL 11_0+), RAM 8 GB, 2 GB ổ trống (+ cache). **Khuyến nghị:** 16 GB RAM, GPU Tier B trở lên, SSD NVMe.

**Đo lường:** p95 trên ≥ 30 lần chạy; bộ ảnh chuẩn (xem 08-qa) gồm RAF X-Trans 26/40MP, ARW 24/61MP, CR3 45MP, NEF 45MP; màn hình 1080p–1440p.

## Danh mục NFR (67 mục)
Ưu tiên M/S như SRS; cột "Test" là tiền tố loại test (TC-UNIT/INT/E2E/PERF/GOLD).

### Hiệu năng (Performance)

| ID | Yêu cầu | Mục tiêu đo được | Cách đo/kiểm chứng | Ưu tiên | Test |
|---|---|---|---|---|---|
| NFR-001 | Mở RAW 24MP đến preview đầu tiên | < 1,5 s (p95), GPU tầm trung (Tier B), SSD NVMe | Benchmark criterion + log thời gian từ chọn file đến frame đầu | M | TC-PERF |
| NFR-002 | Mở RAW 61MP đến preview đầu tiên | < 2,5 s (p95), Tier B | Benchmark trên bộ 20 file 61MP | M | TC-PERF |
| NFR-003 | Hiển thị JPEG nhúng | < 300 ms (p95) | Benchmark | M | TC-PERF |
| NFR-004 | Độ trễ slider đến cập nhật preview | ≤ 33 ms (p95) Tier B, ≤ 60 ms Tier C (iGPU), ≤ 16 ms Tier A — preview fit-screen 24MP (DEC-023) | Đo từ sự kiện input đến frame present (timestamp) | M | TC-PERF |
| NFR-005 | Zoom 1:1 và pan | Tile đầu tiên ≤ 200 ms; pan ≥ 55 FPS | Benchmark UI | M | TC-PERF |
| NFR-006 | Xuất 100 ảnh 24MP JPEG q90 2048px | ≤ 6 phút trên Tier B; ≤ 3 phút trên Tier A | Benchmark e2e, mô tả cấu hình | M | TC-PERF |
| NFR-007 | Xuất 1 ảnh 61MP full-size TIFF 16-bit | ≤ 8 s trên Tier B | Benchmark | S | TC-PERF |
| NFR-008 | Cuộn lưới 5.000 thumbnail | ≥ 55 FPS; thumbnail đầu < 1 s | Benchmark UI | M | TC-PERF |
| NFR-009 | Khởi động ứng dụng đến cửa sổ tương tác | < 3 s cold, < 1,5 s warm | Đo thời gian từ process start đến first-interactive | M | TC-PERF |
| NFR-010 | Mịn da high-pass trên ảnh 24MP | ≤ 80 ms cập nhật preview, ≤ 1,5 s render đầy đủ | Benchmark | S | TC-PERF |
| NFR-011 | AI mask (subject/person parts) | < 2 s/ảnh 24MP trên Tier B (DirectML); < 8 s CPU | Benchmark ONNX | S | TC-PERF |
| NFR-012 | Batch retouch 100 ảnh (profile mặc định) | ≤ 15 phút Tier B | Benchmark | S | TC-PERF |
| NFR-013 | Sync setting 200 ảnh | < 3 s (ghi sidecar) | Benchmark | M | TC-PERF |
| NFR-014 | Chuyển ngôn ngữ | ≤ 200 ms | Đo UI | M | TC-PERF |

### Bộ nhớ & tài nguyên (Memory)

| ID | Yêu cầu | Mục tiêu đo được | Cách đo/kiểm chứng | Ưu tiên | Test |
|---|---|---|---|---|---|
| NFR-015 | RAM khi rảnh sau khi mở app | < 400 MB working set (không ảnh mở) | Đo bằng Performance Counter sau 60 s idle | M | TC-PERF |
| NFR-016 | RAM khi chỉnh ảnh 24MP | < 1,5 GB | Đo peak working set khi chỉnh 10 phút | M | TC-PERF |
| NFR-017 | RAM khi chỉnh ảnh 61MP | < 2,5 GB | Đo peak working set | M | TC-PERF |
| NFR-018 | VRAM | ≤ 1,5 GB ở 24MP, ≤ 3 GB ở 61MP; tự giảm chất lượng preview khi thiếu | Đo wgpu | S | TC-PERF |
| NFR-019 | Không rò rỉ bộ nhớ | Tăng < 5% sau 500 lần mở/đóng ảnh | Soak test | M | TC-PERF |
| NFR-020 | Dung lượng cache mặc định | ≤ 5 GB, người dùng đặt được 1–50 GB | Kiểm thử cài đặt | S | TC-INT |
| NFR-021 | Kích thước cài đặt | Installer ≤ 150 MB (chưa gồm model AI); model AI tải riêng ≤ 600 MB tổng | Đo artifact CI | S | TC-PERF |

### Phần cứng & nền tảng (Platform)

| ID | Yêu cầu | Mục tiêu đo được | Cách đo/kiểm chứng | Ưu tiên | Test |
|---|---|---|---|---|---|
| NFR-022 | Hệ điều hành | Windows 10 22H2+ và Windows 11, 64-bit | Ma trận test E2E | M | TC-E2E |
| NFR-023 | GPU tối thiểu | GPU DX12 FL 11_0+ (WARP fallback cảnh báo chậm) | Test trên máy mẫu | M | TC-E2E |
| NFR-024 | RAM | Tối thiểu 8 GB, khuyến nghị 16 GB | Test với máy 8GB | M | TC-PERF |
| NFR-025 | Phân cấp GPU | Tier A (RTX 3060/RX 6600+), Tier B (GTX 1650/Intel Arc/Iris Xe/Radeon 680M), Tier C (iGPU cũ/WARP) | Bảng tương thích, tự phát hiện | M | TC-PERF |
| NFR-026 | Màn hình | Hỗ trợ 100–200% DPI scaling, 1366×768 trở lên | Test UI | M | TC-E2E |
| NFR-027 | Hệ thống file | Hỗ trợ đường dẫn Unicode (tiếng Việt có dấu), > 260 ký tự, ổ mạng và USB | Test integration | M | TC-INT |
| NFR-028 | Cài đặt | NSIS installer, không yêu cầu admin (per-user), gỡ sạch | Test CI VM | M | TC-E2E |

### Độ tin cậy (Reliability)

| ID | Yêu cầu | Mục tiêu đo được | Cách đo/kiểm chứng | Ưu tiên | Test |
|---|---|---|---|---|---|
| NFR-029 | Không mất dữ liệu | Ảnh gốc không bao giờ bị sửa/ghi đè; sidecar ghi nguyên tử | Kiểm thử fault injection | M | TC-INT |
| NFR-030 | Autosave | Debounce 1 s (max-wait 2 s); mất tối đa 2 s thao tác khi đang kéo liên tục, ≤ 1 s sau khi dừng; không WAL ở MVP (Q-P13-01/02) | Test kill -9 | M | TC-INT |
| NFR-031 | Crash-free sessions | ≥ 99,5% (beta), ≥ 99,8% (1.0) | Sentry release health | M | TC-E2E |
| NFR-032 | File lỗi | Không crash khi gặp file RAW hỏng (fuzz 10.000 mẫu) | cargo-fuzz | M | TC-UNIT |
| NFR-033 | GPU lost/driver reset | Phục hồi trong < 3 s, không mất chỉnh sửa | Test mô phỏng device lost | S | TC-INT |
| NFR-034 | Kết quả xuất xác định | Cùng ảnh+setting+phiên bản → cùng pixel (±1 LSB giữa GPU) | Golden test | M | TC-GOLD |

### Độ chính xác màu (Color accuracy)

| ID | Yêu cầu | Mục tiêu đo được | Cách đo/kiểm chứng | Ưu tiên | Test |
|---|---|---|---|---|---|
| NFR-035 | Chính xác màu so với tham chiếu | Với ColorChecker 24 (MT-0, Lab tham chiếu chart, D50/D65 & StdA), profile vn_neutral đạt ΔE2000 mean ≤ 3.0, max ≤ 6.0; camera_matrix báo cáo (mục tiêu mean ≤ 4.0, max ≤ 9.0); darktable chỉ là tham chiếu phụ (Q-P04-02, REQ-P04-18) | Golden-image ΔE2000 | M | TC-GOLD |
| NFR-036 | Độ khớp preset .xmp | ΔE2000 trung bình ≤ 3 so với Lightroom export cùng preset (tham số được hỗ trợ) | Golden test với bộ ảnh tham chiếu | S | TC-GOLD |
| NFR-037 | Độ chính xác LUT | ΔE2000 ≤ 0,5 so với tham chiếu CPU | Unit test | M | TC-UNIT |
| NFR-038 | Độ sâu bit | Pipeline float32 (16-bit half cho lưu trữ trung gian); không banding rõ ở gradient | Test gradient | M | TC-GOLD |
| NFR-039 | Độ giống cấu trúc | SSIM ≥ 0,98 giữa preview và export cùng setting | Golden test | M | TC-GOLD |

### Bảo mật (Security)

| ID | Yêu cầu | Mục tiêu đo được | Cách đo/kiểm chứng | Ưu tiên | Test |
|---|---|---|---|---|---|
| NFR-040 | Cô lập xử lý file | Parser RAW chạy trong thread riêng ở MVP, process riêng (`literaw-decoder`, ADR-014) ở v1.1 (Q-P01-03, DEC-018); ASLR/DEP; fuzz LibRaw | Fuzz + review | M | TC-UNIT |
| NFR-041 | Ký số | Installer và update được ký (Authenticode + minisign/ed25519) | Kiểm tra CI | M | TC-E2E |
| NFR-042 | License | Chữ ký ed25519; không lưu thông tin thẻ; dữ liệu license tối thiểu | Review | M | TC-INT |
| NFR-043 | Phụ thuộc | cargo-audit/cargo-deny không lỗ hổng mức cao khi release | CI gate | M | TC-INT |
| NFR-044 | Webview | CSP chặt, không tải script từ ngoài, IPC allowlist | Review + test | M | TC-INT |
| NFR-045 | Model AI | Chỉ tải model có hash đã ký; kiểm tra license thương mại | Quy trình release | M | TC-INT |

### Quyền riêng tư (Privacy)

| ID | Yêu cầu | Mục tiêu đo được | Cách đo/kiểm chứng | Ưu tiên | Test |
|---|---|---|---|---|---|
| NFR-046 | Offline-first | Mọi tính năng chỉnh ảnh hoạt động hoàn toàn offline; không gửi ảnh lên server | Test mạng bị chặn | M | TC-E2E |
| NFR-047 | Opt-in telemetry | Mặc định không gửi gì; payload minh bạch | Kiểm tra gói mạng | M | TC-E2E |
| NFR-048 | Không thu PII | Không gửi đường dẫn file, tên file, nội dung ảnh, ảnh khuôn mặt; ẩn danh | Review payload | M | TC-INT |
| NFR-049 | Nhận diện khuôn mặt cục bộ | Embedding khuôn mặt không rời máy, lưu mã hóa cục bộ, xóa được | Review + test | M | TC-INT |
| NFR-050 | Tuân thủ | Luật 91/2025/QH15 + NĐ 356/2025 và GDPR cơ bản; chính sách rõ ràng | Review pháp lý | M | TC-INT |

### Khả dụng/Tiếp cận (Accessibility & Usability)

| ID | Yêu cầu | Mục tiêu đo được | Cách đo/kiểm chứng | Ưu tiên | Test |
|---|---|---|---|---|---|
| NFR-051 | Bàn phím | Mọi chức năng điều hướng được bằng bàn phím; focus ring rõ | Kiểm tra thủ công + axe | M | TC-E2E |
| NFR-052 | Tương phản | Văn bản WCAG AA (≥ 4,5:1), theme tối và sáng | Công cụ kiểm tra | M | TC-E2E |
| NFR-053 | Cỡ chữ | 100–150% không vỡ layout; tối thiểu 12 px | Test visual | M | TC-E2E |
| NFR-054 | Đọc màn hình | Control chính có aria-label; chạy được với NVDA ở mức cơ bản | Test thủ công | S | TC-E2E |
| NFR-055 | Dễ học | Người mới hoàn thành tác vụ "mở → preset → xuất" ≤ 3 phút lần đầu (n ≥ 10) | Usability test | M | TC-E2E |
| NFR-056 | Phủ tooltip/hướng dẫn | 100% control Tier 1–2 có tooltip ngắn+dài; ≥ 90% có bài guide | Script đối chiếu keys | M | TC-UNIT |

### Bản địa hóa (Localization)

| ID | Yêu cầu | Mục tiêu đo được | Cách đo/kiểm chứng | Ưu tiên | Test |
|---|---|---|---|---|---|
| NFR-057 | Độ phủ chuỗi | 100% chuỗi UI có vi và en; 0 chuỗi hardcode | CI lint | M | TC-UNIT |
| NFR-058 | Mở rộng văn bản | UI chịu được +40% độ dài (en→vi) và +30% (zh); không bị cắt | Pseudo-locale + screenshot | M | TC-E2E |
| NFR-059 | Dấu tiếng Việt | Hiển thị đúng 100% ký tự Unicode vi (NFC), kể cả tổ hợp dấu | Test font | M | TC-E2E |
| NFR-060 | Chất lượng dịch | Rà soát bởi người bản ngữ; sai thuật ngữ < 2% | Review + glossary check | S | TC-E2E |

### Bảo trì & hỗ trợ (Maintainability & Supportability)

| ID | Yêu cầu | Mục tiêu đo được | Cách đo/kiểm chứng | Ưu tiên | Test |
|---|---|---|---|---|---|
| NFR-061 | Độ phủ test | Core ≥ 80% line, shader/logic màu ≥ 70% có golden test | cargo-llvm-cov | M | TC-UNIT |
| NFR-062 | Chất lượng code | clippy -D warnings, rustfmt, ESLint, svelte-check = 0 lỗi | CI gate | M | TC-UNIT |
| NFR-063 | Tài liệu | Mỗi crate có README + ADR cho quyết định lớn | Review | S | TC-INT |
| NFR-064 | Kiến trúc module | Module retouch/AI độc lập, thêm model không sửa core | Review kiến trúc | S | TC-INT |
| NFR-065 | Nhật ký | Log xoay vòng, mức cấu hình được, gói chẩn đoán 1 nhấn | Test | M | TC-INT |
| NFR-066 | Tương thích sidecar | Sidecar versioned, đọc ngược ≥ 2 phiên bản chính | Test migration | M | TC-INT |
| NFR-067 | Cập nhật an toàn | Update atomic, rollback ≤ 1 phiên bản | Test E2E | S | TC-E2E |

## Ghi chú về cam kết
- Các chỉ tiêu hiệu năng là **mục tiêu thiết kế** (design targets) cần xác nhận bằng benchmark ở Phase 1 (RISK về hiệu năng được theo dõi trong 01-pm); nếu Tier B không đạt, ưu tiên giảm chất lượng preview thay vì giảm tính năng.
- Mọi thay đổi chỉ tiêu cần ghi ADR.
