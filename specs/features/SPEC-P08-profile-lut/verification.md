---
id: VER-P08
spec: SPEC-P08
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-P08

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-P08-01 | REQ-P08-01, -02 | TC-UNIT-PRESET-016, TC-UNIT-PRESET-017, TC-UNIT-PRF-001 | Đạt một phần (6/6 `cube`, Linux cục bộ; fuzz `cube_parse` T-P08-03: 571 s, 63 185 045 lần chạy, 0 crash/OOM (Linux, RSS ≤ 512 MB); `hald_parse` chờ T-P08-11; mã `E_INVALID_ARG` qua IPC ở T-P08-12) | `cargo test -p literaw-io --test cube` |
| AC-P08-02 | REQ-P08-03, -14 | TC-UNIT-PRF-002 | Đạt ở lớp parser (5/5 ca Hald, Linux). PNG RGB 8/16-bit L = 4/8/12 cho N = 16/64/65; TIFF RGB 8/16-bit giữ đúng mã kênh; TIFF RGB 8-bit tách kênh được ghép đúng thứ tự. Ảnh hỏng trả lỗi Hald. Kết quả áp Hald và bản chuyển sang `.cube` lệch ≤ 1e-6; dữ liệu LUT sau ghi và đọc lại trùng từng bit. Kiểm tra 100 LUT ngẫu nhiên nằm trong bộ `cube`. Nối parser vào IPC ở T-P08-12. | `cargo test -p literaw-io --test hald`; `cargo test -p literaw-io --test cube` |
| AC-P08-03 | REQ-P08-04, -05 | TC-UNIT-PRESET-018, TC-UNIT-PRF-003 | Đạt (CPU: 6/6 `lut_tetra`; CPU vs GPU, 10⁵ điểm × 11 LUT, N 3D tới 65: max 2,4e-7, T-P08-08; Linux cục bộ, llvmpipe) | `cargo test -p literaw-color --test lut_tetra`; `cargo test -p literaw-gpu --test look_parity` |
| AC-P08-04 | REQ-P08-06, -07 | TC-UNIT-PRF-004 | Đạt (4/4 `look_encode`, Linux cục bộ. T-P08-17 chạy LUT Scene Log và Rec.709 γ 2,4 qua executor. Đổi mã hóa hoặc dữ liệu LUT dưới cùng ID cập nhật preview) | `cargo test -p literaw-core --test look_encode`, `cargo test -p literaw-core --test develop_chain n13_` |
| AC-P08-05 | REQ-P08-08 | TC-UNIT-PRF-005 | Đạt (7/7 ca TC-UNIT-PRF-005 trong `look_apply`, Linux; Amount 0/50/100/200 và chuỗi hai LUT) | `cargo test -p literaw-core --test look_apply` (10/10 cả bộ) |
| AC-P08-06 | REQ-P08-09 | TC-UNIT-PRF-006 | Đạt (5/5 `skin_protect`, Linux cục bộ; GPU parity ≤ 1e-5 chạy khi có adapter wgpu) | `cargo test -p literaw-color --test skin_protect` |
| AC-P08-07 | REQ-P08-10 | TC-GOLD-PRF-001 | Đạt một phần (45 mảng da tổng hợp thay G3; SYN-LOOK: Δh trung bình 10,8° → 4,1° @60 → 0,5° @100, mọi mảng ≤ 8° @60, mảng w ≥ 0,99 ≤ 1° @100; nền bit-identical; chưa có G3 + mask da; xem §6) | `cargo test -p literaw-testkit --test look_golden` |
| AC-P08-08 | REQ-P08-11, -12 | TC-INT-PRF-001, TC-INT-PIPE-010 | Đạt. T-P08-17 chạy DNG qua LibRaw, preview CPU L2 cuối đúng generation và xuất PNG thật. Film sim, LUT nhập và cả chuỗi cho ΔE00 p95 ≤ 0,6823, mean ≤ 0,5178, SSIM ≥ 0,99798. Amount 0 trùng ảnh chỉ grading từng byte. Xóa LUT nhập vẫn áp film sim, phát đúng một sự kiện `/look/lut_id` và giữ ID trong sidecar. Xuất lại sau khi đóng phiên trùng từng byte. Executor áp N13 sau grading, trước N14. Đảo thứ tự hai LUT đổi ảnh. Sai khác với tham chiếu CPU là 0 LSB ở preview 8-bit và export 16-bit. Tile 512², 1024² và cả khung sai khác 0 LSB trên llvmpipe Vulkan. | `cargo test -p literaw-app --test open_image_ipc n13_`, `cargo test -p literaw-core --test develop_chain n13_` |
| AC-P08-09 | REQ-P08-13 | TC-INT-PRF-002 | Đạt (thư viện, T-P08-09); IPC cube đạt (T-P08-12); Hald chờ T-P08-11 | `cargo test -p literaw-core --test lut_library` 2/2; `cargo test -p literaw-app --test look_ipc` 3/3 |
| AC-P08-10 | REQ-P08-15, -16 | TC-INT-PIPE-006, TC-INT-PIPE-019, TC-GOLD-PRF-002 | Đạt một phần (T-P08-08, chart tổng hợp, llvmpipe: MT-1 mean ≤ 0,021, p95 ≤ 0,095, max 0,71; NaN/±Inf hữu hạn; T-P08-13: hồi quy golden LUT-SET, đồng nhất ≤ 0,2, không LUT bit-identical, TC-INT-PIPE-019; Windows RTX 5070 Ti/Vulkan đạt parity; đích tái dùng cho kết quả bit-identical trong kiểm thử trên Linux và Windows; còn chờ colour-science, G1/G2/G4/G7 thật, iGPU, SYN-CC so baseline P04) | `cargo test -p literaw-gpu --test look_parity` 8/8 trên mỗi hệ; `cargo test -p literaw-testkit --test look_golden` 4/4 (1 ignored) |
| AC-P08-11 | REQ-P08-17 | TC-PERF-PRF-001 | Đạt một phần (bench chạy được; import `.cube` 65³ p95 34 ms ≤ 200 ms, parse p95 22 ms, Linux cục bộ. GPU N13 vượt ngân sách Tier B trên WSL cục bộ: 33³ L2 7,45 ms (≤ 1), 33³ L0 115,9 ms (≤ 10), 65³ L2 8,18 ms (≤ 1), 65³ L0 119,3 ms (≤ 10); upload 65³ 1,02 ms ≤ 20. **dGPU (Windows 2026-12-30, mã benchmark tại `e2681022`; NVIDIA GeForce RTX 5070 Ti, Vulkan, driver 621.24, Tier A, GPU timestamp + tái dùng đích `Rgba16Float` qua `MegaPass::encode_into`), p95:** 33³ L2 **0,050 ms** (≤ 0,4, đạt), 65³ L2 **0,053 ms** (≤ 0,4, đạt), 33³ L0 **0,670 ms** (≤ 4, đạt; wall-clock tái dùng đích ~1,01 ms; trước sửa 6,704 ms do `MegaPass::encode` cấp phát/giải phóng texture đích 192 MB mỗi lần gọi ~4,87 ms p95 trên WDDM/Vulkan và bench đo wall-clock với nguồn `Rgba32Float`), 65³ L0 **0,671 ms** (≤ 4, đạt; wall-clock ~1,02 ms; trước sửa 6,600 ms), upload 65³ **1,167 ms** (≤ 20, đạt); import 65³ 47,1 ms, parse 24,4 ms (≤ 200). iGPU và thời gian kéo slider đến frame còn chờ đo. Đường tái dùng texture đích hiện có caller trong benchmark và kiểm thử) | `cargo bench -p literaw-io --bench cube`; `cargo bench -p literaw-gpu --bench look -- --noplot` (`LITERAW_BENCH_TIER=A` trên Windows) → `target/bench/look-{io,gpu}.json` |
| AC-P08-12 | REQ-P08-30 | TC-GOLD-PRF-001 (mở rộng `color_stack`), TC-UNIT-PARAM-008, TC-UNIT-PRF-008, TC-INT-PIPE-010 | Đạt một phần (TC-UNIT-PARAM-008 1/1; TC-UNIT-PRF-008 3/3 `look_apply` + parity GPU llvmpipe 3/3 MT-1 mean ≤ 0,008, max ≤ 0,048; TC-GOLD-PRF-001 `color_stack` 45 mảng da tổng hợp thay G3: HSL+grading+SYN-LOOK Δh trung bình 12,1° → 4,3° @60 (max 7,84° ≤ 8°; `lut` @60 max 10,48°) → 0,55° @100, mảng w ≥ 0,99 ≤ 1° @100, nền bit-identical, `lut` bit-identical AC-P08-07; chưa có G3 + mask da). T-P08-17 kiểm tra `color_stack` ở Amount 65 và skin protect 60 qua N13. Plane SkinAll tổng hợp thay đổi trọng số và khóa cache khi đã có dữ liệu A04. | `cargo test -p literaw-core --test look_apply`; `cargo test -p literaw-core look_skin_protect_scope`; `cargo test -p literaw-gpu --test look_parity`; `cargo test -p literaw-testkit --test look_golden`, `cargo test -p literaw-core n13_` |
| (contract) | uniform layout | TC-UNIT-PRF-007 | Đạt (3/3 `look_layout`, Linux cục bộ; schema `LutRecord` chưa so với contract) | `cargo test -p literaw-gpu --test look_layout` |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| N13 LUT 33³ @L0 24MP (A/B/C) | 4 / 10 / 40 ms | 0,670 ms p95 GPU timestamp (65³: 0,671; wall-clock tái dùng đích: 1,01 / 1,02 ms) | RTX 5070 Ti, Vulkan, Windows 2026-12-30 | **A đạt**; B, C chưa đo |
| N13 @L2 | 0,4 / 1 / 4 ms | 33³ 0,050 · 65³ 0,053 ms p95 (GPU timestamp) | RTX 5070 Ti, Vulkan, Windows 2026-12-30 | A đạt; B, C chưa đo |
| Kéo Amount → frame p95 | 16 / 33 / 60 ms | | | |
| Nhập 65³ · upload | ≤ 200 ms · ≤ 20 ms | 47,1 ms · 1,167 ms p95 | Windows 2026-12-30, RTX 5070 Ti | Đạt |
| Parity | ≤ 1e-5/kênh; MT-1 mean ≤ 0,1 · p95 ≤ 0,5 | tra LUT 2,4e-7; MT-1 mean 0,020 · p95 0,094 · max 0,71 (xem §6) | llvmpipe (WSL) | Đạt (GPU thật: dòng dưới) |
| Parity GPU thật | như trên | `look_parity` 8/8 (ngưỡng trong test đạt; gồm `encode_into` tái dùng đích); MT-1 xấu nhất mean 0,020 · p95 0,094 · max 0,71 | RTX 5070 Ti, Vulkan, Windows 2026-12-30 | Đạt |
| Fuzz 1 h | 0 crash / OOM | | | |

## 3. Golden/Ảnh
- TC-GOLD-PRF-001 (G3 × SYN-LOOK, Δh ≤ 8° @60) + TC-GOLD-PRF-002 (G7 LUT-SET) — người duyệt Imaging: ___
- Spike S-P08-1 (resample 129→65, Q-P08-01 đã chốt native tới 65³ theo DEC-060): ΔE = ___ ; VRAM đo trên GPU thật = ___

## 4. i18n / Tooltip / Guide / A11y
- [x] vi/en `edit.profile.*` mới (`film_sim`, `lut_import`, `lut_remove`, `lut_input_space` + options, `lut_missing`), `edit.hsl.skin_protect_scope`, `common.error.lut_invalid/hald_invalid` (T-P08-15; `pnpm i18n:check` 0 lỗi)  - [x] tooltip (gồm cập nhật `edit.hsl.skin_protect` bỏ tên nền tảng theo DEC-096 và cập nhật `edit.profile.lut_amount`)  - [ ] guide `05-look-va-lut`  - [ ] danh sách LUT điều hướng bàn phím

## 5. Hiến chương
- [ ] Điều 2.3, 4.1–4.4, 8.1 (asset), 9 (clean-room), 12.1 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-P08-01…08 đã đóng ở `CHG-0017` (2026-12-19).
- Theo dõi thực thi / CHG tiếp theo: (1) CHG nhỏ mở rộng `DegradeReason::LutMissing` + `path?: Option<String>` vào SPEC-F04 (`CHG-0048`, Review); (2) Spike S-P08-1 đo ΔE resample 129→65 & VRAM; (3) Bản nháp `CHG-0068` (hợp nhất `SkinBand` v1 P05 → `protect_weight`, DEC-058, sau `IMP-COL-008`) và `CHG-0069` (đồng bộ `03_COLOR_SCIENCE` §4 / `IMP-COL-004` / `05_API_CONTRACTS.md` §8) đã tạo ở T-P08-15, chờ duyệt.
- Parity N13 (T-P08-08): ngưỡng 1e-5/kênh áp cho phép tra LUT (REQ-P08-05) và cho cả N13 với một LUT, đo ở hiển thị tuyến tính (max 1,5e-6). Chuỗi hai LUT khác `input_space` lệch tới 2,8e-4 ở vài pixel vì mã hóa lại kênh ≈ 0 sang γ 2,4/log khuếch đại sai số làm tròn f32; ở đó cổng là MT-1 (REQ-P08-15), đo max 0,26.
- Contract `look_uniforms.wgsl` (T-P08-08): bản cũ gọi `look_apply` hai lần, tức Amount áp từng LUT, trái REQ-P08-11 và plan §2.8. Bản mới đặt cả hai LUT trong một bind group và áp Amount/skin một lần cho cả chuỗi; `lut1d` có thêm 6 số đầu là miền của shaper (plan §2.5). `spec.md` không đổi.
- Golden N13 (T-P08-13): (1) Cổng Δh ≤ 8° @60 phụ thuộc độ mạnh của look; spec không định lượng "teal-orange mạnh". SYN-LOOK hiện tại dịch hue da tối đa 22,5° khi P = 0 (@60: max 7,2°). Cùng công thức, mạnh hơn: max 32° → 9,3° @60; mạnh gấp đôi: max 118° → 21° @60 (không đạt). Imaging cần xác nhận mức này. (2) Test golden đặt ở `literaw-testkit` (không có crate `literaw-golden`, CHG-0028). (3) `tc_gold_prf_002_colour_science` đang `ignore`: `tools/ref/colour_lut.py` chưa chạy lần nào (môi trường worker không cho tải colour-science). (4) Quan sát: LUT HDR ra > 1 đi qua giải mã DRT (kẹp ở không gian inset) có thể cho kênh khác âm (đỏ 1,35 → lục working ≈ −2,5); hữu hạn, cần Imaging xem.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Imaging: ___  Legal: ___  PM: ___
