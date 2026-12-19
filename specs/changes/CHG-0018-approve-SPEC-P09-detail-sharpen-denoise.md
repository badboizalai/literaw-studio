---
id: CHG-0018
title: Duyệt SPEC-P09-detail-sharpen-denoise (đóng câu hỏi mở Q-P09-03…07, đồng bộ mã/spec, Draft → Approved)
spec: SPEC-P09-detail-sharpen-denoise
status: Approved
owner: Tech Lead
---
# CHG-0018 — Duyệt SPEC-P09-detail-sharpen-denoise (Gate S1/S2)

> Tiền lệ: `8dd2b61` (CHG-0001). Duyệt ủy quyền bởi Tech Lead thay mặt chủ dự án; **không sửa** bất kỳ spec nào đã `Approved` (`SPEC-F00`…`F06`, `SPEC-P01`…`P05`, `SPEC-P13`, `SPEC-U02`), không sửa `specs/README.md` và `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md` (đồng bộ ở lượt sau).

## 1. Quyết định đóng câu hỏi mở (`SPEC-P09` §9)

| ID | Nội dung | Quyết định chốt (2026-12-19) | Lý do & áp dụng |
|---|---|---|---|
| Q-P09-03 | Định lượng ngưỡng "không halo" của FR-050 | **Giữ đề xuất spec:** overshoot `≤ 3 ΔL*`, độ rộng vùng overshoot `≤ 3 px` mỗi bên trên cạnh bước chuẩn (0,1 → 0,4 tuyến tính, mờ Gauss σ = 1 px) ở amount 60 / radius 1,0 / detail 25 / mask 0; acutance tăng `≥ 25 %`. | Nhất quán ngưỡng halo `≤ 3 ΔL*` đã chốt cho `SPEC-P05` (Q-P05-15). Giữ `REQ-P09-09` / `AC-P09-05`; QA/Imaging xác nhận ảnh test cạnh chuẩn ở `verification.md` (`T-P09-05`/`T-P09-11`). |
| Q-P09-04 | Capture sharpening 1.0 dùng USM hay deconvolution Richardson–Lucy (PSF theo ống kính/khẩu độ)? | **Không làm deconvolution RL ở 1.0 (hoãn v1.x+).** Capture sharpening 1.0 = USM mặc định trên luma cảm nhận (`amount 40, radius 1,0, detail 25, mask 0`, `REQ-P09-11`, `DEC-020`). | Phương án bảo thủ nhất, phù hợp mục Ngoài phạm vi (§2), tránh phát sinh CSDL PSF theo ống kính/khẩu độ và giữ ngân sách GPU §5 (`≤ 10 ms` Tier B). |
| Q-P09-05 | Bộ hằng số tạm (`k_Y = 3`, `k_C = 4`, `g`, `r_detail`, `τ`, `t`) và mặc định `denoise.luma` cho chân dung (G3) | **Giữ bộ hằng trong `DenoiseConsts`/`SharpenConsts` làm giá trị tạm v1.0**, chốt và đóng băng qua spike S-P09-1 (`T-P09-12`, ghi vào `verification.md` §3; đổi hằng ⇒ tăng `DENOISE_IMPL`/`SHARPEN_IMPL`). **Mặc định `denoise.luma = 0`** cho mọi ảnh kể cả chân dung G3. | Nhất quán `SPEC-P02` `params.schema.json` và mã đã merge `crates/literaw-core/src/params/mod.rs` (`luma = 0`, `chroma = 25` cho RAW / `0` cho RGB) và Hiến chương 7.1 (giữ kết cấu da tự nhiên mặc định). |
| Q-P09-06 | Kênh báo AI denoise không khả dụng | **Dùng `dev://degraded{reason:"ai_unavailable"}`** (1 lần/session, không tạo namespace mới). `literaw-core` báo cờ fallback có kiểu; mở CHG nhỏ trên `SPEC-F04` bổ sung biến thể `DegradeReason::AiUnavailable` trước khi nối emit IPC ở `T-P09-04`. | Nhất quán `DEC-028`/`DEC-030`/`DEC-068` và cấu trúc `DevDegraded { session_id, reason }` trong `crates/literaw-app/src/ipc/events.rs`. `SPEC-F04` đã `Approved` nên không sửa trực tiếp ở PR này. |
| Q-P09-07 | Kiểu control UI cho `edit.detail.ai_denoise` (`denoise.mode`) | **Toggle "Khử nhiễu AI"** gắn key `edit.detail.ai_denoise` (tắt = `classic`, bật = `ai`, hiện slider `denoise.ai_strength` khi bật; khóa kèm `disabledReasonKey` theo `REQ-U03-28` khi thiếu model). | Khớp nhãn `locales/vi.json` ("Khử nhiễu AI") và `locales/en.json` ("AI denoise"), không cần thêm key enum phụ, khớp `SPEC-U03`. |

## 2. Sửa đồng bộ với mã đã merge và spec đã Approved

1. **Mâu thuẫn nội bộ ước lượng nhiễu (`spec.md` §5 vs `plan.md` §2.4):** §5 từng ghi `(crop 50 %, L1)` trái với `plan.md` §2.4 ("L1 không dùng vì nhiễu bị trung bình hóa") và `contracts/detail_types.rs` (`_rgb_l0_crop`) → sửa §5 thành `(crop 50 % L0, bước 2)`.
2. **Đường dẫn crate không tồn tại (`tasks.md` `T-P09-08`, `T-P09-10`):** workspace không có `crates/literaw-pipeline`; `NodeRegistry` đã merge ở `crates/literaw-core/src/graph/registry.rs` (kèm test `crates/literaw-core/tests/denoise_tca_n10d.rs`) → sửa `Files` sang `crates/literaw-core/src/graph/registry.rs`, `crates/literaw-core/tests/detail_order.rs`, `crates/literaw-core/tests/detail_preview.rs`, và `testdata/golden/detail/` ở `T-P09-11`.
3. **Halo N04N và N10D (`contracts/detail_types.rs`, `REQ-P09-13`, `plan.md` §2.7):**
   - Sửa `DenoiseConsts::HALO_PX` từ `32` → `30` để khớp tổng bán kính `2+4+8+16 = 30`, `REQ-P09-02`, `SPEC-P02` `path-to-node.md` và `crates/literaw-core/src/graph/registry.rs` (`halo_const::<30>`).
   - Chuẩn hóa halo N10D trong `REQ-P09-13` thành `max(⌈3σ⌉, 4)` px khi `mask > 0` (vì `G₁` bán kính 3 + Sobel 1 = 4 px tính song song `G_σ`) và `⌈3σ⌉` px khi `mask = 0` (thay cho công thức thừa `⌈3σ⌉ + 2`). Ghi nhận cần CHG nhỏ cho `SPEC-P02` (`registry.rs::halo_sharpen`) khi `mask > 0 ∧ radius < 4/3`.
4. **Tên kiểu & chủ sở hữu liên spec (`spec.md`, `plan.md`, `contracts/detail_types.rs`):**
   - Làm rõ `d_c` lấy từ `ColorData::wb_as_shot` (`SPEC-P01`, tính từ `cam_mul` chuẩn hóa `d_G = 1`).
   - Làm rõ `SPEC-P11` dựng pyramid L1–L4 sau N04 bằng box 2×2 tuyến tính (`Q-P03-12`, `DEC-152`, `REQ-P11-01`), thay vì gán cho `SPEC-P03`.
   - Làm rõ `Ψ⁻¹` dùng `Transfer::Srgb.decode` (`literaw-color::transfer`, `SPEC-P04`) + `DrtV1::t_inv` (`SPEC-P05`).
   - Làm rõ chú thích kiểu `literaw_core::params::{Denoise, Sharpen}` trong `contracts/detail_types.rs`.
5. **UX & i18n (`spec.md` §6, `tasks.md` `T-P09-14`, `verification.md` §4):**
   - Sửa `guide_anchor` từ `06-chi-tiet` (không tồn tại) → `03-chinh-sua-co-ban#chi-tiet-quang-hoc` (khớp toàn bộ key `edit.detail.*` hiện có trong `locales/vi.json` và `locales/en.json`).
   - Sửa tham chiếu loupe 1:1 nhúng → nút "Xem 100 %" (`edit.detail.view_100`, `SPEC-U03`; loupe 1:1 nhúng hoãn v1.x).
   - Bổ sung `T-P09-08` (trước đây bị bỏ sót khi còn Blocked) vào danh sách `Depends` của `T-P09-14`.

## 3. Chuyển trạng thái & tệp đã cập nhật
- `specs/features/SPEC-P09-detail-sharpen-denoise/spec.md`: `status: Draft → Approved`, `version: 0.2 → 0.3`.
- `specs/features/SPEC-P09-detail-sharpen-denoise/plan.md`: `status: Draft → Approved`, `version: 0.1 → 0.2`.
- `specs/features/SPEC-P09-detail-sharpen-denoise/tasks.md`: giữ `status: Draft` theo quy tắc `speclint` (`tasks: [Draft, Active, Done]`, chuyển `Active` khi bắt đầu hiện thực); toàn bộ `T-P09-01`…`T-P09-14` có `Depends` hợp lệ, `Files`, `Routing` (kèm `effort`), `Test trước`, `Trạng thái: Todo`.
- `specs/features/SPEC-P09-detail-sharpen-denoise/verification.md`: cập nhật §4, §6 (đóng `Q-P09-03`…`07`, chuyển hạng mục đo/CHG theo dõi vào §6).
- `specs/features/SPEC-P09-detail-sharpen-denoise/contracts/detail_types.rs`: `HALO_PX = 30`, làm rõ `ColorData::wb_as_shot` và kiểu `Denoise`/`Sharpen`.

## 4. Rủi ro & hạng mục theo dõi (không chặn phê duyệt S1/S2)
- **CHG theo dõi `SPEC-F04`:** `crates/literaw-app/src/ipc/events.rs::DegradeReason` hiện chỉ gồm `GpuLost | CpuFallback | LowMemory | GpuSwitch`; cần CHG bổ sung `AiUnavailable` trước khi `T-P09-04` nối phát event IPC `dev://degraded`.
- **CHG theo dõi `SPEC-P02`:** `crates/literaw-core/src/graph/registry.rs::halo_sharpen` hiện trả `⌈3σ⌉`; khi `mask > 0 ∧ radius < 4/3` (vd. `radius = 0,5` hay `1,0`), `Sobel(G₁)` cần halo `4 px` để tránh seam tile (`T-P09-08`).
- **Hằng số tạm S-P09-1 (`T-P09-12`):** `k_Y`, `k_C`, `g`, `h`, `r`, `τ`, `t` và `LEVEL_NOISE_FACTOR` vẫn là tạm v1.0; phải đóng băng trước Beta và ghi kết quả vào `verification.md` §3.
- **Chroma blotch thô > 30 px ở ISO 12800:** nếu `TC-GOLD-DET-001` không đạt giảm 90 % std sắc độ, cần CHG trên `SPEC-P02` để tăng halo N04N lên 62 px (thang 5).
