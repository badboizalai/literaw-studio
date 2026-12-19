---
id: CHG-0015
title: Duyệt SPEC-P06-tone-curve (đóng câu hỏi mở Q-P06-01…06, đồng bộ mã đã merge & spec Approved, Draft→Approved)
spec: SPEC-P06-tone-curve
status: Approved
owner: Tech Lead
---
# CHG-0015 — Duyệt SPEC-P06-tone-curve (Gate S1/S2, Draft → Approved)

> Phê duyệt theo ủy quyền của Project Owner (tiền lệ `8dd2b61` / CHG-0001). Phạm vi chỉ chỉnh các tài liệu Draft thuộc `specs/features/SPEC-P06-tone-curve/`; không chỉnh bất kỳ spec Approved nào (`SPEC-P02`, `SPEC-P04`, `SPEC-P05`, `SPEC-F04`, `SPEC-F05`, `SPEC-P13`), không sửa `specs/README.md` hay `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md` (sẽ đồng bộ ở đợt sau).

## 1. Quyết định đóng câu hỏi mở (Q-P06-01…06)

| ID | Vấn đề | Quyết định (2026-12-19) | Lý do & nhất quán |
|---|---|---|---|
| **Q-P06-01** | FR-036 nhắc "R/G/B/Luma" trong khi `SPEC-P02` `params/2` chỉ có `curve.{rgb,r,g,b}` | **Không thêm `curve.luma` ở 1.0** (hoãn sang v1.x); giữ 4 kênh `curve.{rgb,r,g,b}`. | `SPEC-P02` (`params/2`) đã Approved và merge (`crates/literaw-core/src/params/mod.rs`); `SPEC-L01` và `SPEC-U03` chỉ có 4 kênh. Ghi nhận thu hẹp phạm vi FR-036 trong `verification.md` §6. |
| **Q-P06-02** | FR-034 "không đảo ngược tone (monotone)": `validate()` có từ chối `y` giảm hay chỉ khóa ở editor? | **Giữ thiết kế spec**: `validate()` chỉ kiểm tra `x` tăng nghiêm ngặt, 2..16 điểm, `[0, 1]`, **không từ chối `y` giảm**; PCHIP bảo toàn hình dạng đảm bảo dữ liệu `y` không giảm ⇒ đầu ra không giảm; editor U03 bật mặc định `monotone_lock` (tắt được). | Nhất quán với `crates/literaw-core/src/params/validate.rs` đã merge (`TC-UNIT-PARAM-004`), `REQ-P06-03/-08/-11` và `SPEC-U03` (`AC-U03-13`). |
| **Q-P06-03** | `SPEC-P02` ánh xạ cả 5 lá `curve.parametric.*` vào `edit.curve.parametric`, thiếu tooltip riêng từng slider (Hiến chương 6.1) | **Chốt 5 key riêng** `edit.curve.param_{highlights,lights,darks,shadows,splits}` cùng `edit.curve.{monotone_lock,reset_channel}` (4 trường vi/en, `tooltip_short` ≤ 80 ký tự — DEC-010). | Không sửa trực tiếp `SPEC-P02` đã Approved: thêm 7 key vào `locales/{vi,en}.json` ở `T-P06-13` và mở CHG cập nhật `x-literaw.i18n` của P02 ở `T-P06-15`. |
| **Q-P06-04** | Hằng số `λ = 0,2` (parametric) và `fade_k = 0,20` (Fade 100) là provisional | **Giữ `λ = 0,2`, `fade_k = 0,20` (`CURVE_CONSTS`) làm chuẩn triển khai v1**; chạy spike S-P06-1 (`T-P06-14`) và **đóng băng trước Beta (S8)** đồng bộ `Q-P05-13` (DRT v1 + `process_version` P13); thay đổi sau đó tăng `CURVE_IMPL_VERSION` và `NodeDesc.impl_version` N09. | Nhất quán tiền lệ `Q-P05-13` (`8dd2b61`); tách hằng số trong `CurveConsts` nên không phá API; chuyển mục đo/duyệt vào `verification.md` §3. |
| **Q-P06-05** | Thứ tự hợp thành `L_c = C_c ∘ F ∘ C_rgb ∘ P` | **Chốt `L_c = C_c ∘ F ∘ C_rgb ∘ P`** (parametric → point RGB → Fade → point kênh R/G/B). | Fade hiển thị trực tiếp trên đồ thị RGB (FR-037, `curve_sample.rgb = F ∘ C_rgb ∘ P`) và đặt trước kênh riêng để curve B/G/R nhuộm được điểm đen đã nâng (FR-036 "fade xanh"). Xác nhận thẩm mỹ trong spike S-P06-1 (`verification.md` §3). |
| **Q-P06-06** | Quy tắc đổi điểm curve `0–255` (`docs/06-research/presets_*.json`) sang `[0, 1]` | **Chốt quy tắc §7**: chia 255, làm tròn `1e-4`; trùng `x` sau làm tròn ⇒ giữ điểm sau; `> 16` điểm ⇒ lấy mẫu lại 16 điểm đều theo `REQ-P06-11`. | `SPEC-L01` (`contracts/amount-rules.md` §5 và `preset.schema.json`) đã áp dụng khớp hoàn toàn quy tắc này. |

## 2. Đồng bộ với mã đã merge (`crates/`) & các spec đã Approved

| Hạng mục | Lệch phát hiện trong Draft P06 | Sửa trong `SPEC-P06-tone-curve/` |
|---|---|---|
| Crate & kiểu tham số P02 | `curve_types.rs` import `literaw_params` (không tồn tại), dùng `i8` cho `ParametricCurve::new`; `T-P06-03` trỏ `crates/literaw-params/src/validate.rs`; nhắc "P02 v1". | Đổi sang `literaw_core::params` (`crates/literaw-core/src/params/{mod,validate}.rs`), tham số `i16` khớp `Parametric`, cập nhật tham chiếu `params/2` (`SPEC-P02` đã merge). |
| `curve.schema.json` vs CHG-007 (`DEC-092`) | `splits.x-literaw.amount` ghi `"none"` và `$defs/curve_points` chứa `x-literaw`. | Đổi `splits.x-literaw.amount` → `"discrete"`, bổ sung `"default": []` trên `rgb/r/g/b` và đồng bộ cấu trúc `$defs/curve_points` với `params.schema.json` đã sinh từ Rust. |
| Quy ước lỗi `validate.rs` (`REQ-P06-04`, `AC-P06-03`) | Ghi chung `E_INVALID_ARG{path:"/curve/<kênh>/<i>", rule}`; chưa nêu kiểm tra `splits` tăng nghiêm ngặt dù `REQ-P06-05` yêu cầu. | Đồng bộ JSON Pointer với `ParamError` đã merge (`/curve/<kênh>` cho `max_items`/`single_point`/`strictly_increasing`, `/curve/<kênh>/<i>/<0|1>` cho `Range`/`NonFinite`, `/curve/parametric/splits` cho `splits`), giữ tương thích `TC-UNIT-PARAM-004`. |
| IPC `curve_sample` (`DEC-162` / CHG-010) | `curve_types.rs` ghi `#[specta::specta]` (bị cấm, E0255); `T-P06-10` trỏ `src-tauri/src/commands.rs` và `ui/src/lib/bindings.ts` (không tồn tại). | Bỏ `#[specta::specta]`, dùng plain `#[tauri::command]` + `ipc_guard` trong `crates/literaw-app/src/ipc/{commands,mod}.rs`, đầu ra `ui/src/lib/ipc/bindings.ts` + `ipc-schema.json`; bổ sung validate trả `E_INVALID_ARG` và `Depends: T-F04-03`. |
| WGSL & `perceptual_luma` / `perceptual_luma_inv` | `curve_uniforms.wgsl` trỏ `color/drt.wgsl` (hiện `DrtParams`/`drt_t`/`drt_t_inv` đã merge tại `color/common.wgsl`) và thiếu fn `perceptual_luma` (được `SPEC-P07` gọi) cùng `perceptual_luma_inv` (được `SPEC-P09` gọi). | Cập nhật phụ thuộc `color/common.wgsl` (P05) + `color/transfer.wgsl` (P04 `T-P04-10`), bổ sung `perceptual_luma` & `perceptual_luma_inv` vào `curve_types.rs`, `curve_uniforms.wgsl`, `plan.md`, `T-P06-02` và `T-P06-07`. |
| Thứ tự topo Mega-Pass | `plan.md` vẽ N09 ghép trực tiếp với N11–N13 mà chưa tách trường hợp N10/N10D (spatial/halo) đang bật giữa N09 và N11. | Ghi rõ trong `spec.md`, `plan.md`, `T-P06-07`: chỉ fuse N09 vào Color Mega-Pass khi N10/N10D trung tính; khi N10 hoặc N10D bật thì N09 chạy pass riêng trước N10 đúng topo `N08 → N09 → N10 → N10D → N11 → N12 → N13`. |
| Đường dẫn test & User Guide | `T-P06-01` trỏ `crates/literaw-gpu/tests/curve_layout.rs` (`naga` nằm ở `literaw-core` dev-deps); `T-P06-11` trỏ `crates/literaw-golden` (chưa tồn tại); §6 & `T-P06-13` ghi `04-mau-sac-nang-cao#duong-cong`. | Đổi test layout sang `crates/literaw-core/tests/curve_layout.rs` (cùng mẫu P05), golden sang `crates/literaw-testkit/tests/curve_golden.rs`, guide sang `04-mau-sac-hsl-color-grading#duong-cong` (`docs/05-ux/user-guide/{vi,en}/04-mau-sac-hsl-color-grading.md`, khớp `locales/{vi,en}.json`). |
| Trạng thái front-matter & `tasks.md` | `spec.md`, `plan.md`, `tasks.md` ở `Draft`; `T-P06-15` ghi `Test trước: — (tài liệu)`. | Chuyển `spec.md` (`v0.2`) và `plan.md` (`v0.2`) → `Approved`; `tasks.md` → `Active` (tập hợp lệ của `speclint` cho `tasks` là `[Draft, Active, Done]`, `Approved` không hợp lệ); bổ sung test-first cho `T-P06-15`; giữ `verification.md` ở `Draft`. |

## 3. Rủi ro & theo dõi sau duyệt
- **Thu hẹp phạm vi FR-036 (`Q-P06-01`):** `curve.luma` hoãn sang v1.x; cần cập nhật ghi chú SRS ở đợt đồng bộ tài liệu nếu PO yêu cầu.
- **Đóng băng hằng số trước Beta (`Q-P06-04`, `Q-P06-05`):** `λ = 0,2` và `fade_k = 0,20` cùng thứ tự hợp thành `C_c ∘ F ∘ C_rgb ∘ P` phải qua spike S-P06-1 (`T-P06-14`) và đóng băng trước Beta (S8) đồng bộ `Q-P05-13` (DRT v1 + `process_version` P13).
- **CHG follow-up lên SPEC-P02 (`Q-P06-03`):** `T-P06-15` mở CHG cập nhật `x-literaw.i18n` cho 5 lá parametric từ `edit.curve.parametric` sang `edit.curve.param_*` và bổ sung danh mục TC mới vào `docs/08-qa/`.

## 4. Duyệt
Tech Lead (theo ủy quyền PO): Đã duyệt (2026-12-19).
