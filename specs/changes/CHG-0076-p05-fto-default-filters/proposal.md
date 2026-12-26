---
id: CHG-0076
title: "SPEC-P05 — đưa bộ lọc chờ rà soát bằng sáng chế (guided filter, DCP, LLF) ra sau cờ feature và chuyển mặc định 1.0 theo Q-P05-06"
spec: SPEC-P05
status: Approved
owner: Tech Lead
---
# CHG-0076 — Đưa bộ lọc chờ rà soát FTO ra sau cờ và chuyển mặc định 1.0 cho SPEC-P05

## 1. Bối cảnh & quyết định
- Trong `SPEC-P05/spec.md` §9, câu hỏi mở `Q-P05-06` (đã chốt ngày 2026-12-17, liên kết `RISK-018` và `DEC-040`) quy định bản phát hành 1.0 mặc định dùng phương án thay thế không nằm trong nhóm đang chờ rà soát FTO (**dehaze theo veil luminance-percentile**, **lớp nền tone/clarity bằng bilateral grid**), còn **guided filter**, **dark channel prior (DCP)** và **local Laplacian filter (LLF)** giữ sau cờ cho tới khi Legal có xác nhận bằng văn bản.
- Hiện trạng nhánh `main` chưa tuân thủ `Q-P05-06`:
  - N08 (`ToneNode` CPU và `GuidedTone` GPU) mặc định chạy `guided` cho `tone.method = auto`.
  - N10 clarity (`presence/clarity.rs`) gọi trực tiếp `guided_coefs`.
  - `ToneMethod::Llf` chọn được không điều kiện trên CPU (`ToneNode`).
  - Chưa có cờ Cargo feature nào để tách nhóm bộ lọc này khỏi bản dựng mặc định và bản phát hành.
- Đại diện chủ sở hữu đã chốt: **thực thi đúng `Q-P05-06` như đã viết**. Thay đổi này không đưa ra bất kỳ kết luận pháp lý nào về việc bằng sáng chế có áp dụng hay không; việc giữ các bộ lọc nêu trên sau cờ là biện pháp phòng ngừa kỹ thuật cho tới khi Legal hoàn tất rà soát `RISK-018`.

## 2. Kiểm kê mã nguồn trong `crates/` và mức độ truy cập từ ứng dụng hiện tại

> Lưu ý phân biệt: `crates/literaw-color/src/dcp.rs` là bộ phân tích **DNG Camera Profile** (định dạng Adobe DNG, `SPEC-P04`), không liên quan tới Dark Channel Prior. `crates/literaw-core/src/mask/refine.rs` chỉ ghi chú thích rằng M01 dùng `JointBilateral` và không dùng guided filter.

| Nhóm kỹ thuật | Vị trí trong `crates/` | Chi tiết sử dụng | Truy cập được từ `literaw-app` hôm nay? |
|---|---|---|---|
| **Guided filter** | `crates/literaw-core/src/ops/guided.rs` (export tại `ops/mod.rs`) | `guided_coefs`, `guided_coefs_cross`, `guided_raw_ab`, `GuidedCoefGrid`, `subsample_factor` | **Chưa chạy trong pipeline render thực** (ứng dụng chưa nối `open_image` → đồ thị thực thi N08/N10, xem `T-P11-15`; `crates/literaw-app` chưa có lời gọi tới `ToneNode`, `PresenceNode`, `GuidedTone`). **Tuy nhiên**, mã được biên dịch mặc định vào cây phụ thuộc của `literaw-app`, và tham số `tone.method`, `presence.clarity` đã mở qua IPC/UI (`manifest.develop.json`). |
| **Guided filter** | `crates/literaw-core/src/nodes/tone/guided.rs`, `tone.rs`, `tone/node.rs` | `build_tone_coef_grid`, `apply_guided_tile`, `guided_radius_px`, `GuidedCoefCache`, `ToneMethodResolved::Guided`, `resolve_method(Auto \| Guided) -> Guided`, nhánh `Guided` trong `ToneNode::run_cpu` | Như trên: chưa gọi từ `literaw-app`, nhưng được biên dịch mặc định và là nhánh mặc định ngay khi N08 được nối vào scheduler. |
| **Guided filter** | `crates/literaw-core/src/nodes/presence/clarity.rs`, `presence/node.rs` | `clarity::apply` gọi `guided_coefs(ell, radius, k.clar_eps)` từ `PresenceNode::run_cpu` | Như trên: chưa gọi từ `literaw-app`, nhưng biên dịch mặc định và chạy ngay khi N10 CPU được nối. |
| **Guided filter** | `crates/literaw-gpu/src/nodes/tone.rs`, `shaders/tone/guided_coef.wgsl`, `shaders/tone/tone_apply.wgsl` | `GuidedTone`, `GuidedGrid` (dùng chung kernel nền `common/box_h.wgsl`, `common/box_v.wgsl`, `tone/luma.wgsl`) | Như trên: `literaw-app` chưa gọi `GuidedTone`, nhưng biên dịch mặc định trong `literaw-gpu`. |
| **Guided filter (test)** | `crates/literaw-core/tests/tone_guided.rs`, `crates/literaw-gpu/tests/tone_guided.rs`, `crates/literaw-core/tests/presence.rs` | Unit/parity/halo tests cho guided tone và clarity | Chỉ trong mục tiêu test. |
| **Local Laplacian (LLF)** | `crates/literaw-core/src/nodes/tone/llf.rs`, `tone.rs`, `tone/node.rs`, `ops/pyramid.rs` | `LlfConsts`, `apply_llf`, `apply_llf_tile`, `ToneMethodResolved::Llf`, nhánh `Llf` trong `ToneNode::run_cpu`; dùng hàm kim tự tháp `gaussian_pyramid`/`laplacian`/`collapse` trong `ops/pyramid.rs` (riêng kiểu `Plane` trong `ops/pyramid.rs` dùng chung ngoài LLF) | Chưa chạy trong render thực của `literaw-app`, nhưng biên dịch mặc định và `ToneMethod::Llf` hợp lệ qua `DevelopParams` / IPC / UI catalog (`/tone/method`). |
| **Local Laplacian (LLF GPU)** | Chưa có mã trong `crates/literaw-gpu/` (`T-P05-14` chưa triển khai) | — | Không có mã; `T-P05-14` chuyển sang trạng thái **Deferred** chờ xác nhận Legal. |
| **Dark Channel Prior (DCP)** | Chưa có mã hiện thực (`T-P05-17`, `T-P05-18` đang `Todo`; `PresenceNode::run_cpu` trả lỗi `"N10 CPU dehaze is unavailable"` khi `dehaze != 0`) | Chỉ mới khai báo hằng số `haze_patch_rel`, `haze_refine_r_rel`, `haze_eps`, … trong `crates/literaw-core/src/nodes/presence.rs` | Không truy cập được; `/presence/dehaze` tồn tại trong schema/UI nhưng chưa có node thực thi. |

## 3. Cờ Cargo feature được chọn
- **Tên cờ duy nhất:** `patent-review-filters`.
- **Cấu hình theo crate:**
  - `crates/literaw-gpu/Cargo.toml`: `[features] patent-review-filters = []` (tắt mặc định).
  - `crates/literaw-core/Cargo.toml`: `[features] patent-review-filters = ["literaw-gpu/patent-review-filters"]` (tắt mặc định).
  - `crates/literaw-app/Cargo.toml`: **không** bật `patent-review-filters` trong `default` và **không** bật trong bất kỳ bản dựng release/đóng gói nào.
- **Phạm vi bọc sau `#[cfg(feature = "patent-review-filters")]`:**
  - `literaw-core::ops::guided`, `literaw-core::nodes::tone::{guided, llf}`, nhánh `ToneMethodResolved::{Guided, Llf}`, nhánh clarity guided, nhánh dehaze DCP (nếu/khi hiện thực sau này), cùng các test đặc thù guided/LLF.
  - `literaw-gpu::nodes::tone::GuidedTone`, `GuidedGrid`, `shaders/tone/guided_coef.wgsl`, và `crates/literaw-gpu/tests/tone_guided.rs`.
  - Giữ ngoài cờ: kiểu dữ liệu dùng chung `Plane` (`ops/pyramid.rs`), `ToneConsts`, `ToneResolved`, `PresenceNode`, kernel nền `tone/luma.wgsl`, `common/box_{h,v}.wgsl`.
- **Rào chắn bản phát hành (CI):**
  - Mọi workflow dựng release (`release.yml`, `nightly.yml` release build, `win-nsis-smoke.yml`, `pr.yml` cổng kiểm tra release) PHẢI thất bại nếu `patent-review-filters` được kích hoạt trong bản dựng release (kiểm tra bằng `cargo tree -e features -p literaw-app` và rào chắn biên dịch `#[cfg(all(not(debug_assertions), feature = "patent-review-filters"))] compile_error!(...)` hoặc script CI kiểm tra đồ thị feature của bản release — vẫn cho phép `cargo check --all-features` ở cấu hình debug trên `pr.yml`).

## 4. Phương án thay thế mặc định cho 1.0 và tái sử dụng `JointBilateral` / `EdgeAwareSmoother`

### 4.1. Đánh giá tái sử dụng `JointBilateral` / `EdgeAwareSmoother` đã merge
- `crates/literaw-core/src/mask/refine.rs` (`EdgeAwareSmoother`, `JointBilateral`, `joint_bilateral_multi`, `joint_bilateral_quarter`) và `crates/literaw-gpu/shaders/mask/mask_refine.wgsl` hiện thực lọc **joint bilateral trực tiếp theo không gian** (`O(r²)` mỗi pixel) trên guide Oklab 3 kênh, thiết kế cho bán kính nhỏ của mask (`σ_s = 0,001·LE` ⇒ `r ≈ 12 px` ở L0, `r ≈ 3 px` ở L2).
- **Khi nào tái sử dụng được:** ở các bước làm mượt giữ biên **bán kính nhỏ hoặc trên lưới thô** (`r_px ≤ 6 px`, ví dụ làm mượt trường veil dehaze ở độ phân giải giảm, hoặc ảnh/mip nhỏ nơi `r_px ≤ 4 px`), `EdgeAwareSmoother` / `JointBilateral` đáp ứng ngân sách hiệu năng và tái sử dụng trực tiếp công thức/trọng số đã kiểm chứng ở M01/M04/M05.
- **Khi nào cần Bilateral Grid:** ở N08 tone (`r = 0,015·LE`, tức `r ≈ 22 px` @L2, `90 px` @L0) và N10 clarity (`r = 0,025·LE`, tức `r ≈ 38 px` @L2, `150 px` @L0), lọc không gian trực tiếp `O(r²)` tốn hàng nghìn phép đọc/pixel, vượt ngân sách hiệu năng `SPEC-P05 §5` (N08 `@L2 ≤ 1,5 / 4 / 12 ms`, N10 `@L2 ≤ 3 / 8 / 25 ms`). Do đó N08 và N10 clarity dùng **Bilateral Grid 3D** đúng theo `Q-P05-06`.

### 4.2. Lớp nền Tone vùng (N08 — `highlights`, `shadows`)
- **Mặc định 1.0 (`ToneMethodResolved::BilateralGrid`):** Bilateral Grid 3D trên log-luminance `ℓ` (Chen, Paris, Durand 2007):
  1. **Splat** `(ℓ, 1)` vào lưới 3D kích thước `⌈W/s_xy⌉ × ⌈H/s_xy⌉ × N_z` (bước không gian `s_xy` tỉ lệ `r_px = r_rel · LE / 2^L`, phạm vi `ℓ ∈ [-12, 10]` EV chia `N_z` ngăn theo `σ_r`).
  2. **Blur** Gaussian tách trục 3 chiều `(x, y, z)` trên lưới (chi phí hằng số theo kích thước lưới nhỏ, độc lập `r_px`).
  3. **Slice** nội suy tam tuyến tính tại `(x/s_xy, y/s_xy, z(ℓ))` để lấy lớp nền `B = sum_wℓ / sum_w`, rồi áp cùng hàm `delta_hs` / `pointwise` / `contrast_phi` (`REQ-P05-10`, `REQ-P05-11`).
- **Tương thích tile & cache (`REQ-P05-14`):** dựng lưới 3D toàn ảnh 1 lần theo mức pyramid, cắt lát theo từng tile 512² (tile khớp full-frame ΔE00 mean ≤ 0,02, max ≤ 0,2). Khi chỉ kéo slider tone → dùng lại lưới đã cache; khi dịch exposure hằng `Δ` → dịch tọa độ lát `z(ℓ)` hoặc dựng lại nhanh trong ngân sách.
- **Ngân sách & chất lượng:** đạt `TC-GOLD-TONE-003` (halo `SYN-EDGE` ≤ `ΔL* 3` tại L0 và L2), `TC-INT-PIPE-003` (≤ 0,5 ΔE00), parity GPU vs CPU MT-1 (`mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0`), và ngân sách §5 (`@L2 ≤ 1,5/4/12 ms`, VRAM ≤ 24 MB).
- **Quy tắc `resolve_method`:**
  - `ToneMethod::Auto` luôn ánh xạ sang `ToneMethodResolved::BilateralGrid` (mọi Quality, bất kể cờ bật hay tắt, đảm bảo không đổi hành vi mặc định).
  - Khi `patent-review-filters` **tắt**: `ToneMethod::Guided` và `ToneMethod::Llf` tự hạ cấp an toàn về `BilateralGrid` và ghi `tracing::warn!` (một lần) cho bản chỉnh sửa cũ có lưu giá trị này.
  - Khi `patent-review-filters` **bật**: `Guided` và `Llf` chạy nhánh tương ứng phục vụ đánh giá nội bộ.

### 4.3. Clarity (N10 — `presence.clarity`)
- **Mặc định 1.0:** thay lời gọi `guided_coefs` trong `crates/literaw-core/src/nodes/presence/clarity.rs` bằng cùng primitive **Bilateral Grid 3D** của N08 (CPU & GPU) với bán kính `r = clar_r_rel · LE / 2^L` (`0,025·LE`) và `σ_r` tương đương độ nhạy biên `clar_eps`.
- Giữ nguyên trọng số midtone `m(B_c) = exp(-B_c² / (2 · 2,5²))`, hệ số `k_c = 0,8 · c/100`, và `presence.skin_protect` (`REQ-P05-17`, giảm 50% khi `clarity > 0`, không đổi khi `< 0`).

### 4.4. Dehaze (N10 — `presence.dehaze`)
- **Mặc định 1.0 (`Q-P05-06`):** **Luminance-percentile veil** (không dùng Dark Channel Prior và không dùng guided filter tinh chỉnh transmission):
  1. Trên L3, tính `S = p99,5(Y)` (`≥ 2⁻⁸`) và ánh sáng nền `A` = trung bình RGB chuẩn hóa (`I = max(RGB, 0) / S`) trên nhóm 0,1% pixel có **luminance `Y` cao nhất** (loại pixel clip, kẹp `A_c ∈ [0,05, 1,0]`, tính f64 xác định).
  2. Ước lượng trường sương cục bộ `V(x)` từ **phân vị thấp của luminance** (ví dụ p5–p10 trên ô lưới thô tỉ lệ `ρ = 0,0075·LE`), sau đó làm mượt giữ biên trên lưới thô bằng `EdgeAwareSmoother` / `JointBilateral` (ở độ phân giải thô nơi bán kính lọc nhỏ `r_px ≤ 4`, đạt ngân sách) hoặc Bilateral Grid dùng chung với N08/N10.
  3. Khử mù (`d > 0`): `t(x) = max(1 - ω · d · V(x), t_0)`, `J_c = max((I_c - A_c)/t + A_c, 2⁻⁴ · I_c)`; thêm sương (`d < 0`): `τ = 1 + 0,5 · d`, `J_c = τ · I_c + (1 - τ) · A_c` (giữ nguyên); `RGB' = J · S`.
  4. Cache `A`, `S`, `V(x)` độc lập với `d` để kéo slider chỉ chạy `presence_apply`.

## 5. Tác động tới `params.schema.json`, bản chỉnh sửa đã lưu, golden và preset

1. **`params.schema.json` (`SPEC-P02`):**
   - **Không đổi phá vỡ schema 1.0:** giữ nguyên enum `tone.method = ["auto", "llf", "guided"]` với mặc định `"auto"` và toàn bộ trường `presence.{texture, clarity, dehaze, skin_protect}` → không cần tăng `PARAMS_SCHEMA_VERSION`.
   - Khi `patent-review-filters` tắt (mọi bản release), UI catalog (`manifest.develop.json` / `ParamMeta`) ẩn hoặc khóa tùy chọn `/tone/method` về `auto` để người dùng không thấy lựa chọn không hoạt động; giữ nguyên các key i18n `edit.basic.tone_method.*` hiện có.
2. **Bản chỉnh sửa đã lưu (sidecar `.literaw.json`):**
   - Tương thích ngược hoàn toàn: sidecar có `tone.method` mặc định hoặc `"guided"` / `"llf"` tải bình thường không lỗi; khi cờ tắt, `"guided"`/`"llf"` hạ cấp về `BilateralGrid` kèm log `warn`.
   - Khóa cache N08/N10 (`coef_grid_key`, cache key node) bổ sung nhãn thuật toán (`bilateral_grid` vs `guided` vs `llf`; `lum_veil` vs `dcp`) để tránh đụng độ cache giữa các cấu hình build.
   - Do 1.0 chưa phát hành và hệ số tone chỉ đóng băng trước Beta (`Q-P05-13`), không cần bước migration sidecar cho người dùng cuối.
3. **Golden & kiểm thử:**
   - Hiện `testdata/golden/` chưa có ảnh golden PNG nào của N08/N10 (`T-P05-25` đang `Todo`).
   - Toàn bộ cổng định lượng tổng hợp (`TC-GOLD-TONE-003` halo ≤ `ΔL* 3`, `TC-GOLD-TONE-004` `skin_protect` ≤ 55%, `TC-INT-PIPE-003` ≤ 0,5 ΔE00, `TC-INT-PIPE-005` SSIM ≥ 0,995 & ΔE00 p95 ≤ 0,5, `TC-INT-PIPE-009` tile = full) PHẢI đạt trên thuật toán mặc định mới, **không** nới lỏng ngưỡng.
   - Các test riêng cho guided/LLF (`crates/literaw-core/tests/tone_guided.rs`, `crates/literaw-gpu/tests/tone_guided.rs`) được gắn `#[cfg(feature = "patent-review-filters")]`; khi `T-P05-25` sinh bộ golden 1.0 sẽ dùng mặc định `BilateralGrid` + `LumVeil`.
4. **Preset:**
   - Thư mục `presets/` hiện trống (chỉ có `.gitkeep`); các fixture test trong `crates/literaw-preset/tests/fixtures/valid/` chỉ đặt `presence.clarity` (`-10`, `-8`) và `presence.dehaze` (`5`), không đặt `tone.method`.
   - Quy tắc trộn `Amount` (`lerp`), nhóm sao chép `CopyGroup::Tone`, và danh sách không sao chép `/tone/method` (`SPEC-U08`) không đổi. Bộ preset 1.0 khi tinh chỉnh trước Beta sẽ hiệu chỉnh trực tiếp trên đường mặc định mới.

## 6. Kế hoạch triển khai & kiểm chứng
- Bổ sung các task `T-P05-28`…`T-P05-33` vào `specs/features/SPEC-P05-wb-exposure-tone-presence/tasks.md` (các số trống kế tiếp sau `T-P05-27`), bao gồm 1 task cổng CI chặn bản release bật `patent-review-filters`.
- Đánh dấu `T-P05-14` (N08 LLF GPU) là **Deferred** phụ thuộc xác nhận bằng văn bản của Legal (`RISK-018`, `Q-P05-06`).
- Không sửa trực tiếp `SPEC-P05/spec.md` (Approved); CHG-0076 này là căn cứ thay đổi đã duyệt (`status: Approved`, `owner: Tech Lead`).
