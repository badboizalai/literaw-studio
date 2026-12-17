---
id: TASKS-M01
spec: SPEC-M01
status: Draft
---
# Tasks — SPEC-M01 (Mask engine & điều chỉnh cục bộ)

Routing SDD §7.2: toán mask/WGSL/raster dab/feather = Sonnet high (Opus nếu fail 2 lần); kiểu/codec/IPC/History/UI = Sonnet medium; test từ AC, fixture, i18n = Haiku; duyệt golden, quyết định FTO = human. **DoD chung:** test trước (TC-ID trong comment); `cargo fmt`, `clippy -D warnings`; không `unwrap()`; CPU f32 là tham chiếu cho mọi kernel GPU (Constitution 4.2); không chuỗi hardcode; cập nhật tasks/RTM/verification; không sửa spec Approved. **Phụ thuộc chặn:** P02 (N14, cache, phong bì mask), P10 (`GeomMap`), P11 (pyramid/tile), P13 (sidecar/History), P05/P09 (kernel), F04/F05.

```mermaid
flowchart LR
  01-->02-->03
  01-->04-->05-->06
  04-->07
  05-->08
  06-->08-->09-->10
  03-->10
  10-->11-->12
  09-->13
  12-->14
  13-->15
  14-->15-->16
```

## T-M01-01 — Kiểu `Mask`/`Component`/`LocalAdjust` + validate + giới hạn + schema sinh tự động
- **Refs:** REQ-M01-01, REQ-M01-16, AC-M01-01, contracts/mask_types.rs, contracts/mask.schema.json, IMP-MSK-001
- **Depends:** T-P02-01, T-P02-02
- **Files (phạm vi được sửa):** `crates/literaw-core/src/params/mask.rs`, `crates/literaw-core/tests/mask_params.rs`, `contracts/generated/mask.schema.json`
- **Mô tả:** Kiểu serde/schemars theo contract; validate (khoảng, NaN, `lo ≤ hi`, giới hạn 32/15/4096/2000, id pattern) trả lỗi có `path`; schema sinh bằng `gen-contracts`, CI diff với contract.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-MASK-001 (proptest: mọi mask hợp lệ round-trip serde; mọi vi phạm → `InvalidArg` đúng path; 33 mask/16 thành phần bị từ chối)
- **DoD:**
  - [ ] Code + test xanh · [ ] fmt/clippy · [ ] schema diff = 0 · [ ] RTM + verification cập nhật · [ ] Không sửa spec Approved
- **Trạng thái:** Todo

## T-M01-02 — Codec nét `lrs1` + RDP + `zst1` raster + fuzz
- **Refs:** REQ-M01-17, REQ-M01-18, AC-M01-13, contracts/stroke-encoding.md
- **Depends:** T-M01-01
- **Files (phạm vi được sửa):** `crates/literaw-core/src/mask/stroke_codec.rs`, `crates/literaw-core/tests/stroke_codec.rs`, `fuzz/fuzz_targets/stroke_decode.rs`
- **Mô tả:** Mã hóa/giải mã theo contract (varint ngắn nhất, kiểm tràn, giới hạn), RDP 0,25 px, đo payload; raster `zst1` có giới hạn giải nén; test vector cố định.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-MASK-012 (round-trip byte-identical, sai số ≤ 1/65535, 200×150 điểm ≤ 100 KiB, đầu vào hỏng → lỗi không panic)
- **DoD:**
  - [ ] Code + test xanh · [ ] fuzz 10 phút 0 panic · [ ] `#![forbid(unsafe_code)]` · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M01-03 — Đại số kết hợp + chuỗi refine/feather/invert/opacity (CPU tham chiếu)
- **Refs:** REQ-M01-10, REQ-M01-11, REQ-M01-12, AC-M01-08, AC-M01-09
- **Depends:** T-M01-02
- **Files (phạm vi được sửa):** `crates/literaw-pipeline/src/mask/{combine,refine,feather}.rs`, `crates/literaw-pipeline/tests/mask_combine.rs`
- **Mô tả:** `combine`, contrast, `EdgeAwareSmoother` (guided filter mặc định, sau trait), feather Gauss σ chuẩn hóa ℓ với chọn level k (σ_k ≥ 4 px) + nội suy bicubic; blur tại chỗ khi σ nhỏ.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-MASK-009 (proptest đại số), TC-UNIT-MASK-010 (độ rộng 10–90 % = 2,563σ ± 5 %; level k vs L0 |Δα| p99 ≤ 2/255)
- **DoD:**
  - [ ] Code + test xanh · [ ] fmt/clippy · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M01-04 — Thành phần analytic: linear, radial, luminance, color + khung O qua `GeomMap`
- **Refs:** REQ-M01-02, REQ-M01-04, REQ-M01-05, REQ-M01-06, REQ-M01-07, AC-M01-02, AC-M01-03, AC-M01-04, AC-M01-05, IMP-MSK-003, IMP-MSK-004
- **Depends:** T-M01-01, T-P10-08
- **Files (phạm vi được sửa):** `crates/literaw-pipeline/src/mask/{analytic,coord}.rs`, `crates/literaw-pipeline/tests/mask_analytic.rs`
- **Mô tả:** Công thức đúng spec, đơn vị ℓ đẳng hướng, AA 1 px theo level; `CoordMap` bọc `GeomMap` S→O; Oklab L clamp; eyedropper trung bình 5×5.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-MASK-002 (tâm radial qua orientation 6 + méo ≤ 0,5 px), TC-UNIT-MASK-003, TC-UNIT-MASK-004, TC-UNIT-MASK-005
- **DoD:**
  - [ ] Code + test xanh · [ ] fmt/clippy · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M01-05 — `StrokeRasterizer` CPU: dab theo cung, profile cos, flow/density/pressure/erase + spike S-M01-2
- **Refs:** REQ-M01-08, AC-M01-06, IMP-MSK-002
- **Depends:** T-M01-04
- **Files (phạm vi được sửa):** `crates/literaw-pipeline/src/mask/stroke.rs`, `crates/literaw-pipeline/tests/mask_stroke.rs`, `crates/literaw-pipeline/benches/mask_stroke.rs`
- **Mô tả:** Catmull-Rom centripetal, dab ở khung O độc lập level, tích lũy trong nét + trần density, gộp add/erase theo thứ tự; raster R16; dirty rect.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-MASK-006 (α tâm nét theo công thức ± 1/1024; L2 vs L0 p99 ≤ 2/255), TC-UNIT-MASK-007 (erase, thứ tự nét, tất định)
- **DoD:**
  - [ ] Code + test xanh · [ ] bench báo cáo cho spike · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M01-06 — Auto Mask bám biên (guide trung tính)
- **Refs:** REQ-M01-09, AC-M01-07
- **Depends:** T-M01-05, T-M04-08
- **Files (phạm vi được sửa):** `crates/literaw-pipeline/src/mask/auto_mask.rs`, `crates/literaw-pipeline/tests/mask_auto.rs`
- **Mô tả:** `c_ref` lấy tại tâm dab từ guide L2; trọng số màu + biên; guide qua trait `GuideSource` (biến đổi trung tính A01 như A04 của M04).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-MASK-008 (biên đỏ/xanh: α phía xanh ≤ 0,05; đổi develop → raster không đổi)
- **DoD:**
  - [ ] Code + test xanh · [ ] fmt/clippy · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M01-07 — Thành phần `ai` qua `MaskSource` + trạng thái pending/unavailable
- **Refs:** REQ-M01-13, AC-M01-10
- **Depends:** T-M01-04, T-M04-09
- **Files (phạm vi được sửa):** `crates/literaw-pipeline/src/mask/ai_ref.rs`, `crates/literaw-pipeline/tests/mask_ai_ref.rs`
- **Mô tả:** Bọc `mask_at` của M04/M05; plane vắng → α = 0 + cờ; không chặn render; vẽ lại khi `ai://mask-ready`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-MASK-003 (mock MaskSource: None → khung đúng hạn, cờ; Some → áp)
- **DoD:**
  - [ ] Code + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M01-08 — WGSL: analytic + raster dab (bin tile) + feather + parity CPU
- **Refs:** REQ-M01-03, REQ-M01-19, REQ-M01-20, AC-M01-15
- **Depends:** T-M01-05, T-M01-06
- **Files (phạm vi được sửa):** `crates/literaw-gpu/src/kernels/mask/{mask_analytic,mask_dabs,mask_feather}.wgsl`, `crates/literaw-gpu/src/kernels/mask/mod.rs`, `crates/literaw-gpu/tests/mask_parity.rs`
- **Mô tả:** Shader theo hợp đồng `MaskGpuParams`/`DabGpu`; thứ tự duyệt cố định (không atomic); cache `NodeCache` hạng mask theo khóa REQ-M01-19.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-INT-MASK-007 (200 cấu hình proptest: |Δα| ≤ 1/1024 trên dGPU/iGPU/WARP-llvmpipe; bit-identical 2 lần)
- **DoD:**
  - [ ] Code + test xanh · [ ] naga offset test struct · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M01-09 — N14: áp tuần tự ≤ 32 mask với `LocalAdjust` (CPU + WGSL)
- **Refs:** REQ-M01-14, AC-M01-11, IMP-MSK-005
- **Depends:** T-M01-08, T-P05-16, T-P02-10
- **Files (phạm vi được sửa):** `crates/literaw-pipeline/src/nodes/n14_local.rs`, `crates/literaw-gpu/src/kernels/n14_local.wgsl`, `crates/literaw-pipeline/tests/n14_local.rs`
- **Mô tả:** `I ← I + α(F(I) − I)` tuần tự; ánh xạ tham số → kernel P05/P07/P09 (Q9); halo N14 = max halo kernel + feather tại chỗ; neutral = identity.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-MASK-011 (adjust trung tính và α ≡ 0 → bit-identical), TC-GOLD-MASK-006
- **DoD:**
  - [ ] Code + test xanh · [ ] golden do Imaging Lead duyệt · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M01-10 — IPC `mask_*` + nét streaming + History + autosave
- **Refs:** REQ-M01-15, REQ-M01-16, REQ-M01-18, AC-M01-12, AC-M01-13, contracts/ipc-mask.md
- **Depends:** T-M01-09, T-M01-03, T-P13-10, T-F04-04
- **Files (phạm vi được sửa):** `crates/literaw-app/src/commands/mask.rs`, `crates/literaw-app/tests/ipc_mask.rs`, `ui/src/lib/ipc/bindings.ts` (sinh)
- **Mô tả:** Command theo contract; 1 entry History/nét; coalesce handle; ngân sách nét + `mask_merge_strokes`; event `dev://mask-state`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-MASK-001 (nguyên tử), TC-INT-MASK-004 (undo theo nét, coalesce), TC-INT-MASK-005 (ngân sách, gộp nét, IoU ≥ 0,99)
- **DoD:**
  - [ ] Code + test xanh · [ ] bindings diff = 0 · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M01-11 — Cache/invalidation: kéo slider toàn cục không rasterize lại
- **Refs:** REQ-M01-19, AC-M01-14
- **Depends:** T-M01-10
- **Files (phạm vi được sửa):** `crates/literaw-pipeline/src/mask/cache.rs`, `crates/literaw-pipeline/tests/mask_cache.rs`
- **Mô tả:** Khóa `blake3(mask_geom_hash ‖ level ‖ tile ‖ guide_ctx)`; range không cache; span đếm rasterize.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-MASK-006 (50 lần kéo exposure → span raster = 0; thêm dab → vùng bẩn ≤ bbox + halo)
- **DoD:**
  - [ ] Code + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M01-12 — UI bảng Mask + công cụ canvas (handle, cọ, con trỏ) + spike áp lực bút S-M01-1
- **Refs:** REQ-M01-21, REQ-M01-23, AC-M01-16, AC-M01-17, IMP-MSK-007
- **Depends:** T-M01-10
- **Files (phạm vi được sửa):** `ui/src/lib/develop/mask/**`, `ui/src/lib/develop/mask/__tests__/**`
- **Mô tả:** Danh sách mask (thêm/đổi tên/nhân bản/xóa/sắp xếp), Thêm/Trừ/Giao, handle linear/radial (bàn phím), cọ (`[`/`]`, Alt erase), overlay O; Pointer Events `pressure` (spike, Q7).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-MASK-002 (luồng bàn phím), Vitest component cho handle/overlay
- **DoD:**
  - [ ] Code + test xanh (`pnpm test`) · [ ] i18n vi+en, tooltip · [ ] a11y (focus, aria) · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M01-13 — Overlay engine (red/bw/color_on_bw) + `literaw://mask/…`
- **Refs:** REQ-M01-21, AC-M01-16
- **Depends:** T-M01-09
- **Files (phạm vi được sửa):** `crates/literaw-gpu/src/kernels/mask/overlay.wgsl`, `crates/literaw-app/src/protocol/mask_overlay.rs`, `crates/literaw-app/tests/mask_overlay.rs`
- **Mô tả:** Ghép overlay sau N18 chỉ cho preview; không ảnh hưởng export; URL R8 PNG theo `paramsVersion`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-MASK-008 (xám = round(255α) ± 1; export byte-identical khi bật/tắt overlay)
- **DoD:**
  - [ ] Code + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M01-14 — i18n vi/en + tooltip 4 trường + mục sổ hướng dẫn mask
- **Refs:** REQ-M01-23, REQ-M01-22, AC-M01-17
- **Depends:** T-M01-12
- **Files (phạm vi được sửa):** `locales/vi.json`, `locales/en.json`, `docs/05-ux/user-guide/vi/05-mask-chinh-cuc-bo.md`, `docs/05-ux/user-guide/en/05-masks.md`
- **Mô tả:** Key ở spec §6; tooltip ≤ 80 ký tự; mục `#cong-thuc-mask`, `#gop-net`, zones.
- **Routing:** model=haiku · effort=low · agent=i18n-translator (Opus review thuật ngữ)
- **Test trước:** `pnpm i18n:check` (key-parity), TC-E2E-003 (tooltip vi/en)
- **DoD:**
  - [ ] vi+en đủ key · [ ] tooltip ≤ 80 · [ ] guide anchor tồn tại · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M01-15 — Golden + perf ma trận tier (tile vs toàn khung, preview vs export)
- **Refs:** REQ-M01-12, REQ-M01-20, AC-M01-09, AC-M01-11, AC-M01-15, AC-M01-17
- **Depends:** T-M01-13, T-M01-14
- **Files (phạm vi được sửa):** `crates/literaw-golden/tests/mask_*.rs`, `crates/literaw-pipeline/benches/n14.rs`, `testdata/golden/mask/**`
- **Mô tả:** TC-GOLD-MASK-001…007, TC-PERF-MASK-001…006 trên Tier A/B/C (BLK-007); baseline perf CI.
- **Routing:** model=sonnet · effort=medium · agent=test-writer; golden: human (Imaging Lead duyệt)
- **Test trước:** TC-GOLD-MASK-005, TC-GOLD-MASK-007, TC-PERF-MASK-001
- **DoD:**
  - [ ] Golden duyệt bởi người · [ ] Benchmark trong budget hoặc ghi ngoại lệ · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M01-16 — Tổng hợp verification + đề xuất cập nhật tài liệu (02_PIPELINE N14, mask_envelope P02)
- **Refs:** AC-M01-01, AC-M01-17
- **Depends:** T-M01-15
- **Files (phạm vi được sửa):** `specs/features/SPEC-M01-mask-engine/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Điền ma trận AC, số đo, ngoại lệ; liệt kê thay đổi tài liệu cần CHG/DEC (Q1, Q4, Q5).
- **Routing:** model=sonnet · effort=low · agent=reviewer
- **Test trước:** — (tổng hợp; kiểm `speclint check` xanh)
- **DoD:**
  - [ ] verification đầy đủ · [ ] RTM cập nhật · [ ] speclint 0 lỗi
- **Trạng thái:** Todo
