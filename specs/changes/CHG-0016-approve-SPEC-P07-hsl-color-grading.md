---
id: CHG-0016
title: Duyệt SPEC-P07-hsl-color-grading (đóng câu hỏi mở, đồng bộ hợp đồng, Draft → Approved)
spec: SPEC-P07-hsl-color-grading
status: Approved
owner: Tech Lead
---
# CHG-0016 — Duyệt SPEC-P07-hsl-color-grading (Gate S1/S2)

> Tiền lệ: commit `8dd2b61` (`CHG-0001`). Được duyệt thay mặt chủ dự án theo ủy quyền. Phạm vi chỉ sửa đặc tả Draft `specs/features/SPEC-P07-hsl-color-grading/` (không sửa spec đã `Approved`, không sửa `specs/README.md` hay `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md` — đồng bộ ở đợt sau).

## 1. Quyết định đóng câu hỏi mở (`spec.md` §9)
- **`Q-P07-01` (Dải da đánh giá vs `ops::skin` P05):** Giữ mục tiêu đánh giá **DEC-037(1)** (CIELAB D50 `h_ab` 42–55°, tâm 48°, C* 18–28) cho `REQ-P07-09`, `AC-P07-06` và API `skin_shift`; tại N11, P07 gọi nguyên `vibsat_apply` của `SPEC-P05` (Approved, hiện dùng `SkinBand` v1 Oklab tâm 58° ±22° theo `Q-P05-09` / `CHG-013` đã merge trong `crates/literaw-core/src/nodes/presence.rs` và `crates/literaw-gpu/shaders/color/common.wgsl`). Việc hợp nhất `ops::skin` của P05 sang `protect_weight` (`DEC-037(2)` / `DEC-058`, do `SPEC-P08` sở hữu) được theo dõi là CHG hậu kỳ trên P05 sau khi `SPEC-P08` triển khai (không sửa spec P05 Approved). Ghi nhận `TC-UNIT-CURVE-010/-015` trong `docs/08-qa/02_UNIT_TEST_PLAN.md` đã bỏ thang cũ `15–35°`; đối chiếu bổ sung DEC-037(1) cho `TC-UNIT-CURVE-010` giao cho `T-P07-16` / `verification.md` §6.
- **`Q-P07-02`, `Q-P07-03`:** Đã đóng từ trước bởi `CHG-007` (`DEC-092` `look.skin_protect_scope {lut, color_stack}` tại `REQ-P02-43`/`REQ-P08-30`; `DEC-059` `amount: "lerp_polar"` tại `REQ-P02-42`).
- **`Q-P07-04` (Hằng số provisional HSL & Grading):** Chấp nhận các hằng v1.0 hiện tại làm baseline thực thi (`HSL_CONSTS`: `hue_frac = 0.3`, `lum_ev = 1.0`, `gate_lo = 0.01`, `gate_hi = 0.04`; `GRADING_CONSTS`: `kappa = 0.15`, `lum_ev = 0.5`, `tau_min = 0.1`, `tau_span = 0.2`) với `HSL_IMPL_VERSION = "hsl-v1.0"` và `CG_IMPL_VERSION = "cg-v1.0"`. Tinh chỉnh qua spike `S-P07-1` (`T-P07-15`), cổng property đơn điệu `TC-UNIT-CG-002` (`T-P07-07`) và banding `TC-GOLD-CG-001` (`T-P07-09`) chuyển sang hạng mục đo trong `verification.md` §3/§6 và **đóng băng trước Beta (S8)**; nếu đổi ⇒ mở CHG và tăng `impl_version` (khớp lộ trình `process_version` của `Q-P05-13`).
- **`Q-P07-05` (Tooltip trục h/s/l bánh xe màu):** Giữ `x-literaw.i18n = null` trên `grading_wheel.{h, s, l}` trong `SPEC-P02` `params.schema.json` và dùng tooltip key cha `edit.grading.{shadows, midtones, highlights, global}` (khớp Approved `SPEC-P02` `path-to-node.md` §3 và `crates/literaw-core/src/params/mod.rs`). Không thêm 3 tool-leaf `edit.grading.wheel_*` vào schema P02; nhãn trục ngắn cho ô nhập số (nếu UI cần) do `SPEC-U03` tự quản lý.
- **`Q-P07-06` (Quy tắc phân bổ TAT `w ≥ 0,1`):** Chấp nhận `REQ-P07-11` với ngưỡng `w_k ≥ 0,1`, dịch `round(d·w_k / max_j w_j)`, kẹp `[−100, 100]`, và làm rõ biên xám `max_j w_j < 0,1 ⇒ patch rỗng` (tránh chia cho 0). UX xác nhận cảm giác kéo ở bước E2E/UAT (`verification.md` §6).

## 2. Đồng bộ nhất quán với mã đã merge & spec đã Approved
1. **Kiểu tham số Rust (`contracts/hsl_types.rs` vs `crates/literaw-core/src/params/mod.rs`):**
   - Sửa `use literaw_params::{Grading, GradingWheel, Hsl, HslBand}` → `use literaw_core::params::{Grading, Hsl, HslBand, Wheel}` (không tồn tại crate `literaw-params`; struct trong `params/2` là `Wheel`).
   - Sửa kiểu `vibrance`, `saturation`, `blending`, `balance` từ `i8` → `i16` cho khớp `DevelopParams` và `Grading`.
   - Làm rõ `HslParamsGpu.vibsat` liên kết với `VibSatParams` (32 B) + `SkinBand` trong `crates/literaw-gpu/shaders/color/common.wgsl` (`SPEC-P05`).
2. **Schema (`contracts/hsl_grading.schema.json` vs Approved `SPEC-P02` `params.schema.json`):**
   - Đổi `grading_wheel.{h, s, l}` `x-literaw.i18n` từ `edit.grading.wheel_*` sang `null` (`Q-P07-05`) để khớp 100 % với `SPEC-P02` `params/2`.
3. **Topo & Oklab (`spec.md`, `plan.md`, `contracts/hsl_uniforms.wgsl`):**
   - Cập nhật `REQ-P07-10`, `spec.md` §8 và `plan.md` §2.1 theo `NodeRegistry` (`crates/literaw-core/src/graph/registry.rs`, `DEC-055`/`CHG-005`): `N09 → [N10, N10D] → N11 → N12 → N13`, `dev_color_sample` bỏ qua cả N10/N10D.
   - Trỏ rõ CPU Oklab tới `literaw_color::oklab::OklabWork` (`T-P04-05` đã merge) và WGSL tới `color/oklab.wgsl` (`T-P04-10`) + `color/common.wgsl` (`SPEC-P05`).
   - Gỡ tên sản phẩm bên thứ ba trong mô tả quy ước vòng sắc HSV (`REQ-P07-13`, `hsl_types.rs` — Hiến chương 9.3).
4. **Đường dẫn IPC & quy ước `tauri-specta` (`spec.md` §7, `plan.md` §2.1, `tasks.md` `T-P07-10`/`T-P07-11`):**
   - Sửa đường dẫn không tồn tại `src-tauri/src/commands.rs` → `crates/literaw-app/src/ipc/commands.rs` và `crates/literaw-app/src/ipc/mod.rs` (`collect_commands!`, plain `#[tauri::command]`, `ipc_guard_with_request`, không `#[specta::specta]` theo `DEC-162` / `CHG-010`).
5. **i18n & Guide anchor (`spec.md` §6, `tasks.md` `T-P07-15`, `verification.md` §4):**
   - Sửa file/anchor hướng dẫn không tồn tại `docs/05-ux/guide/04-mau-sac-nang-cao.md` (`#phoi-mau`) → `docs/05-ux/user-guide/{vi,en}/04-mau-sac-hsl-color-grading.md` (`#hsl`, `#color-grading`, khớp `locales/vi.json`, `locales/en.json`, `DEC-102`).
   - Bỏ `edit.grading.wheel_*` khỏi danh sách key mới cần thêm (`Q-P07-05`); giữ `edit.hsl.tat` và `edit.grading.link_preview`.
6. **`tasks.md` & trạng thái vòng đời:**
   - Bổ sung phụ thuộc chính xác còn thiếu (`T-P04-10` cho `T-P07-05`, `T-P06-07` cho `T-P07-09`, `T-F04-03` cho `T-P07-10`, `T-P02-24` cho `T-P07-12`), thêm `crates/literaw-core/src/nodes/mod.rs` vào `T-P07-01`, thêm mục test-first kiểm chứng cho `T-P07-16`, xác nhận toàn bộ `T-P07-01..16` đều có `Depends` hợp lệ, `Files`, `Routing` (`model` + `effort`), `Test trước` và `Trạng thái: Todo`.
   - Cập nhật trạng thái: `spec.md` `Draft → Approved` (`v0.3`), `plan.md` `Draft → Approved` (`v0.2`), `tasks.md` `Draft → Active` (trạng thái duyệt/sẵn sàng chạy theo `tools/speclint/speclint.rules.yaml`), `contracts/*` ghi `Status: Approved`.

## 3. Rủi ro còn mở (chuyển sang `verification.md` §6)
1. **Song song hai band da trước khi `SPEC-P08` triển khai (`Q-P07-01` / `DEC-058`):** `SPEC-P05` (Approved) dùng Oklab `SkinBand` v1 (58° ±22°) trong `vibsat_apply`, trong khi `DEC-058` yêu cầu hợp nhất sang `protect_weight` (Lab D50, `SPEC-P08`). Theo dõi bằng CHG hậu kỳ trên P05 sau P08.
2. **Cận đơn điệu Lum grading (`Q-P07-04`, `plan.md` §2.9):** Chưa chứng minh giải tích chặt cho tổ hợp cực đoan (`l_s = +100, l_h = −100`, `λ_L = 0,5`, `τ_min = 0,1`); cổng `TC-UNIT-CG-002` (`T-P07-07`) và spike `S-P07-1` (`T-P07-15`) sẽ xác minh trước Beta.
3. **Điểm gãy C⁰ của `m_m⁰ = max(0, 1 − m_s⁰ − m_h⁰)` khi Blending cao (`plan.md` §2.7):** Kiểm bằng `TC-GOLD-CG-001` (banding) ở `T-P07-09`; phương án dự phòng softplus nếu phát hiện gợn.
