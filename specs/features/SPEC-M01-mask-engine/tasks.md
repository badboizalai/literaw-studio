---
id: TASKS-M01
spec: SPEC-M01
status: Active
---
# Tasks — SPEC-M01 (Mask engine & điều chỉnh cục bộ)

Routing SDD §7.2: toán mask/WGSL/raster dab/feather = Sonnet high (Opus nếu fail 2 lần); kiểu/codec/IPC/History/UI = Sonnet medium; test từ AC, fixture, i18n = Haiku; duyệt golden, quyết định FTO = human. **DoD chung:** test trước (TC-ID trong comment); `cargo fmt`, `clippy -D warnings`; không `unwrap()`; CPU f32 là tham chiếu cho mọi kernel GPU (Constitution 4.2); không chuỗi hardcode; cập nhật tasks/RTM/verification; không sửa spec Approved. **Bố cục crate (CHG-0028, theo code đã merge):** không có crate `literaw-pipeline` — CPU tham chiếu/node ở `literaw-core` (`src/mask/`, `src/nodes/`), shader ở `literaw-gpu/shaders/<nhóm>/` + `literaw-gpu/src/nodes/`, IPC ở `literaw-app/src/ipc/`, golden dùng `literaw-testkit::golden` (T-P02-12). **Phụ thuộc chặn:** P02 (N14, cache, phong bì mask), P10 (`GeomMap`), P11 (pyramid/tile), P13 (sidecar/History), P05/P09 (kernel), F04/F05.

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
- **Files (phạm vi được sửa):** `crates/literaw-core/src/params/mask.rs`, `crates/literaw-core/src/params/mod.rs` (khai báo module), `crates/literaw-core/tests/mask_params.rs`, `tools/gen-contracts/src/{main,mask}.rs`, `specs/features/SPEC-M01-mask-engine/contracts/mask.schema.json` (sinh)
- **Mô tả:** Kiểu serde/schemars theo contract; validate (khoảng, NaN, `lo ≤ hi`, giới hạn 32/15/4096/2000, id pattern) trả lỗi có `path`; schema sinh bằng `gen-contracts` vào `contracts/mask.schema.json`, CI diff = 0; không sửa `$defs/mask_envelope` của P02 — test khẳng định mọi mask hợp lệ theo M01 cũng hợp lệ theo `mask_envelope` (CHG-0028 Q1); tài liệu vẫn lưu `masks: Vec<Value>` (giữ trường lạ).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-MASK-001 (proptest: mọi mask hợp lệ round-trip serde; mọi vi phạm → `InvalidArg` đúng path; 33 mask/16 thành phần bị từ chối)
- **DoD:**
  - [x] Code + test xanh · [x] fmt/clippy · [x] schema diff = 0 · [x] RTM + verification cập nhật · [x] Spec Approved chỉ sửa qua CHG-0031
- **Trạng thái:** Done (PR #176)

## T-M01-02 — Codec nét `lrs1` + RDP + `zst1` raster + fuzz
- **Refs:** REQ-M01-17, REQ-M01-18, AC-M01-13, contracts/stroke-encoding.md
- **Depends:** T-M01-01
- **Files (phạm vi được sửa):** `crates/literaw-core/src/mask/{mod,stroke_codec}.rs`, `crates/literaw-core/src/lib.rs` (khai báo module), `crates/literaw-core/tests/stroke_codec.rs`, `fuzz/fuzz_targets/stroke_decode.rs`
- **Mô tả:** Mã hóa/giải mã theo contract (varint ngắn nhất, kiểm tràn, giới hạn), RDP 0,25 px, đo payload; raster `zst1` có giới hạn giải nén; test vector cố định.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-MASK-012 (round-trip byte-identical, sai số ≤ 1/65535, 200×150 điểm ≤ 100 KiB, đầu vào hỏng → lỗi không panic)
- **DoD:**
  - [x] Code + test xanh · [x] fuzz 10 phút 0 panic · [x] `#![forbid(unsafe_code)]` · [x] RTM + verification
- **Trạng thái:** Done (PR #185)

## T-M01-03 — Đại số kết hợp + chuỗi refine/feather/invert/opacity (CPU tham chiếu)
- **Refs:** REQ-M01-10, REQ-M01-11, REQ-M01-12, AC-M01-08, AC-M01-09
- **Depends:** T-M01-02
- **Files (phạm vi được sửa):** `crates/literaw-core/src/mask/{combine,refine,feather}.rs`, `crates/literaw-core/tests/mask_combine.rs`
- **Mô tả:** `combine`, contrast, `EdgeAwareSmoother` (mặc định joint bilateral trên guide trung tính, sau trait; **không** guided filter — DEC-067, Q6), feather Gauss σ chuẩn hóa ℓ với chọn level k (σ_k ≥ 4 px) + nội suy bicubic; blur tại chỗ khi σ nhỏ.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-MASK-009 (proptest đại số), TC-UNIT-MASK-010 (độ rộng 10–90 % = 2,563σ ± 5 %; level k vs L0 |Δα| p99 ≤ 2/255)
- **DoD:**
  - [x] Code + test xanh · [x] fmt/clippy · [x] verification (04_RTM.md không có dòng theo task)
- **Trạng thái:** Done (PR #208)

## T-M01-04 — Thành phần analytic: linear, radial, luminance, color + khung O qua `GeomMap`
- **Refs:** REQ-M01-02, REQ-M01-04, REQ-M01-05, REQ-M01-06, REQ-M01-07, AC-M01-02, AC-M01-03, AC-M01-04, AC-M01-05, IMP-MSK-003, IMP-MSK-004
- **Depends:** T-M01-01, T-P10-08
- **Files (phạm vi được sửa):** `crates/literaw-core/src/mask/{analytic,coord}.rs`, `crates/literaw-core/tests/mask_analytic.rs`
- **Mô tả:** Công thức đúng spec, đơn vị ℓ đẳng hướng, AA 1 px theo level; `CoordMap` bọc `GeomMap` S→O; Oklab L clamp; eyedropper trung bình 5×5.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-MASK-002 (tâm radial qua orientation 6 + méo ≤ 0,5 px), TC-UNIT-MASK-003, TC-UNIT-MASK-004, TC-UNIT-MASK-005
- **DoD:**
  - [x] Code + test xanh · [x] fmt/clippy · [x] verification (04_RTM.md không có dòng theo task)
- **Trạng thái:** Done (PR #223; preset zones REQ-M01-22 chưa có bảng nguồn — xem PR)

## T-M01-05 — `StrokeRasterizer` CPU: dab theo cung, profile cos, flow/density/pressure/erase + spike S-M01-2
- **Refs:** REQ-M01-08, AC-M01-06, IMP-MSK-002
- **Depends:** T-M01-04
- **Files (phạm vi được sửa):** `crates/literaw-core/src/mask/stroke.rs`, `crates/literaw-core/tests/mask_stroke.rs`, `crates/literaw-core/benches/mask_stroke.rs`, `crates/literaw-core/Cargo.toml` (khai báo bench)
- **Mô tả:** Catmull-Rom centripetal, dab ở khung O độc lập level, tích lũy trong nét + trần density, gộp add/erase theo thứ tự, bắt đầu từ `A₀ = raster` nếu thành phần đã Gộp nét (REQ-M01-18); raster R16; dirty rect.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-MASK-006 (α tâm nét theo công thức ± 1/1024; L2 vs L0 p99 ≤ 2/255), TC-UNIT-MASK-007 (erase, thứ tự nét, tất định)
- **DoD:**
  - [x] Code + test xanh · [x] bench báo cáo cho spike · [x] verification (04_RTM.md không có dòng theo task)
- **Trạng thái:** Done (PR #266)

## T-M01-06 — Auto Mask bám biên (guide trung tính)
- **Refs:** REQ-M01-09, AC-M01-07
- **Depends:** T-M01-05, T-M04-08
- **Files (phạm vi được sửa):** `crates/literaw-core/src/mask/auto_mask.rs`, `crates/literaw-core/tests/mask_auto.rs`
- **Mô tả:** `c_ref` lấy tại tâm dab từ guide L2; trọng số màu + biên; guide qua trait `GuideSource` (biến đổi trung tính A01 như A04 của M04).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-MASK-008 (biên đỏ/xanh: α phía xanh ≤ 0,05; đổi develop → raster không đổi)
- **DoD:**
  - [x] Code + test xanh · [x] fmt/clippy · [x] verification (04_RTM.md không có dòng theo task)
- **Trạng thái:** Done (PR #498)

## T-M01-07 — Thành phần `ai` qua `MaskSource` + trạng thái pending/unavailable
- **Refs:** REQ-M01-13, AC-M01-10
- **Depends:** T-M01-04, T-M04-09
- **Files (phạm vi được sửa):** `crates/literaw-core/src/mask/ai_ref.rs`, `crates/literaw-core/tests/mask_ai_ref.rs`
- **Mô tả:** Bọc `mask_at` của M04/M05; plane vắng → α = 0 + cờ; không chặn render; vẽ lại khi `job://done{kind:"ai.mask"}` (DEC-068).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-MASK-003 (mock MaskSource: None → khung đúng hạn, cờ; Some → áp)
- **DoD:**
  - [x] Code + test xanh · [x] verification (04_RTM.md không có dòng theo task)
- **Trạng thái:** Done (PR #713)

## T-M01-08 — WGSL: analytic + raster dab (bin tile) + feather + parity CPU
- **Refs:** REQ-M01-03, REQ-M01-19, REQ-M01-20, AC-M01-15
- **Depends:** T-M01-05, T-M01-06
- **Files (phạm vi được sửa):** `crates/literaw-gpu/shaders/mask/{mask_analytic,mask_dabs,mask_feather}.wgsl`, `crates/literaw-gpu/src/nodes/mask.rs`, `crates/literaw-gpu/src/nodes/mod.rs` (khai báo), `crates/literaw-gpu/tests/mask_parity.rs`, `crates/literaw-gpu/tests/mask_layout.rs`
- **Mô tả:** Shader theo hợp đồng `MaskGpuParams`/`DabGpu`; thứ tự duyệt cố định (không atomic); cache `NodeCache` nhóm ưu tiên "mask atlas (A04/N14)" theo khóa REQ-M01-19.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-INT-MASK-007 (200 cấu hình proptest: |Δα| ≤ 1/1024 trên dGPU/iGPU/WARP-llvmpipe; bit-identical 2 lần)
- **DoD:**
  - [ ] Code + test xanh · [ ] naga offset test struct · [ ] RTM + verification
- **Trạng thái:** Done (PR #526)

## T-M01-09 — N14: áp tuần tự ≤ 32 mask với `LocalAdjust` (CPU + WGSL)
- **Refs:** REQ-M01-14, AC-M01-11, IMP-MSK-005
- **Depends:** T-M01-08, T-P05-16, T-P02-10
- **Files (phạm vi được sửa):** `crates/literaw-core/src/nodes/local.rs`, `crates/literaw-core/src/nodes/mod.rs` (khai báo), `crates/literaw-gpu/shaders/local/n14_local.wgsl`, `crates/literaw-gpu/src/nodes/local.rs`, `crates/literaw-core/tests/n14_local.rs`
- **Mô tả:** `I ← I + α(F(I) − I)` tuần tự; ánh xạ tham số → hàm thuần P05/P07/P09 (Q9; dehaze dùng airlight toàn cục 1/8 — DEC-045); `interactive` chỉ áp đủ điều chỉnh nặng cho 4 mask đầu (REQ-M01-14); halo N14 = tổng bán kính dọc đường phụ thuộc dài nhất, làm tròn 16 px sau khi cộng (CHG-0081); WGSL chạy chuỗi mask chỉ có điều chỉnh từng pixel, chuỗi có điều chỉnh nặng dùng CPU tham chiếu tới khi đo ở T-M01-15; neutral = identity.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-MASK-011 (adjust trung tính và α ≡ 0 → bit-identical), TC-GOLD-MASK-006, TC-GOLD-MASK-007 (halo cộng dồn, CHG-0081)
- **DoD:**
  - [x] Code + test xanh · [ ] golden do Imaging Lead duyệt (G1/G2, T-M01-15) · [x] RTM + verification
- **Trạng thái:** Done (PR #542)

## T-M01-10 — IPC `mask_*` + nét streaming + History + autosave
- **Refs:** REQ-M01-15, REQ-M01-16, REQ-M01-18, AC-M01-12, AC-M01-13, contracts/ipc-mask.md
- **Depends:** T-M01-09, T-M01-03, T-P13-10, T-F04-04
- **Files (phạm vi được sửa):** `crates/literaw-app/src/ipc/{mask,mod,events}.rs`, `crates/literaw-app/src/session/edit_session.rs`, `crates/literaw-app/tests/ipc_mask.rs`, `ui/src/lib/ipc/bindings.ts` (sinh), `specs/features/SPEC-F04-typed-ipc/contracts/ipc-schema.json` (sinh), `specs/changes/CHG-nnnn-f04-mask-state-event.md`
- **Mô tả:** Command theo contract; 1 entry History/nét; coalesce handle; ngân sách nét + `mask_merge_strokes`; event `dev://mask-state` (đăng ký vào F04 `events.md` qua CHG cộng thêm — F04 Approved, không sửa trực tiếp; mở CHG rồi dừng chờ duyệt nếu chưa có).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-MASK-001 (nguyên tử), TC-INT-MASK-004 (undo theo nét, coalesce), TC-INT-MASK-005 (ngân sách, gộp nét, IoU ≥ 0,99)
- **DoD:**
  - [x] Code + test xanh · [x] bindings diff = 0 · [ ] RTM + verification
- **Trạng thái:** Done (PR #563)

## T-M01-11 — Cache/invalidation: kéo slider toàn cục không rasterize lại
- **Refs:** REQ-M01-19, AC-M01-14
- **Depends:** T-M01-10
- **Files (phạm vi được sửa):** `crates/literaw-core/src/mask/cache.rs`, `crates/literaw-core/tests/mask_cache.rs`
- **Mô tả:** Khóa `blake3(mask_geom_hash ‖ level ‖ tile ‖ guide_ctx)`; range không cache; span đếm rasterize.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-MASK-006 (50 lần kéo exposure → span raster = 0; thêm dab → vùng bẩn ≤ bbox + halo)
- **DoD:**
  - [x] Code + test xanh · [ ] RTM + verification
- **Trạng thái:** Done (PR #590)

## T-M01-12 — UI bảng Mask + công cụ canvas (handle, cọ, con trỏ) + spike áp lực bút S-M01-1
- **Refs:** REQ-M01-21, REQ-M01-23, AC-M01-16, AC-M01-17, IMP-MSK-007
- **Depends:** T-M01-10
- **Files (phạm vi được sửa):** `ui/src/lib/develop/mask/**`, `ui/src/lib/develop/mask/__tests__/**`
- **Mô tả:** Danh sách mask (thêm/đổi tên/nhân bản/xóa/sắp xếp), Thêm/Trừ/Giao, handle linear/radial (bàn phím), cọ (`[`/`]`, Alt erase), nút/phím `O` overlay đăng ký `ShortcutRegistry` phạm vi `edit`/`retouch` (Q12); Pointer Events `pressure` (spike, Q7 — không có áp lực ⇒ `pressure = 1`).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-MASK-002 (luồng bàn phím), Vitest component cho handle/overlay
- **DoD:**
  - [ ] Code + test xanh (`pnpm test`) · [ ] i18n vi+en, tooltip · [ ] a11y (focus, aria) · [ ] RTM + verification
- **Trạng thái:** Partial (PR #604)

## T-M01-13 — Dữ liệu overlay α R8 + chế độ (red/bw/color_on_bw) + `literaw://mask/…`
- **Refs:** REQ-M01-21, AC-M01-16
- **Depends:** T-M01-09
- **Files (phạm vi được sửa):** `crates/literaw-app/src/ipc/mask_overlay.rs`, `crates/literaw-app/src/ipc/mod.rs` (khai báo), `crates/literaw-app/tests/mask_overlay.rs`
- **Mô tả:** Xuất α R8 PNG của mask đang chọn qua `literaw://mask/{sessionId}/{maskId}?v=` (F04 `binary-frames.md` §4) + trạng thái chế độ overlay (`mask_set_overlay`); việc ghép lên canvas thuộc U04 (DEC-100, Q10); không ảnh hưởng export.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-MASK-008 (xám = round(255α) ± 1; export byte-identical khi bật/tắt overlay)
- **DoD:**
  - [x] Code + test xanh · [ ] RTM + verification
- **Trạng thái:** Done (PR #587)

## T-M01-14 — i18n vi/en + tooltip 4 trường + mục sổ hướng dẫn mask
- **Refs:** REQ-M01-23, REQ-M01-22, AC-M01-17
- **Depends:** T-M01-12
- **Files (phạm vi được sửa):** `locales/vi.json`, `locales/en.json`, `docs/05-ux/user-guide/vi/05-mask-chinh-cuc-bo.md`, `docs/05-ux/user-guide/en/05-mask-chinh-cuc-bo.md`
- **Mô tả:** Key ở spec §6 (`edit.mask.*`, `edit.mask_adjust.*` tool-leaf 4 trường; `common.mask.*` chuỗi trạng thái; `common.history.mask_*`); tooltip ≤ 80 ký tự; mục `#cong-thuc-mask`, `#gop-net`, zones.
- **Routing:** model=haiku · effort=low · agent=i18n-translator (Opus review thuật ngữ)
- **Test trước:** `pnpm i18n:check` (key-parity), TC-E2E-003 (tooltip vi/en)
- **DoD:**
  - [x] vi+en đủ key · [x] tooltip ≤ 80 · [x] guide anchor tồn tại · [x] verification (RTM tổng hợp ở T-M01-16)
- **Trạng thái:** Done

## T-M01-15 — Golden + perf ma trận tier (tile vs toàn khung, preview vs export)
- **Refs:** REQ-M01-12, REQ-M01-20, AC-M01-09, AC-M01-11, AC-M01-15, AC-M01-17
- **Depends:** T-M01-13, T-M01-14
- **Files (phạm vi được sửa):** `crates/literaw-core/tests/mask_golden.rs`, `crates/literaw-core/benches/n14.rs`, `crates/literaw-core/Cargo.toml` (khai báo bench)
- **Mô tả:** TC-GOLD-MASK-001…007 qua `literaw-testkit::golden` (fingerprint + ΔE2000; fixture tổng hợp sinh bằng code, ảnh G1/G2 theo BLK-002), TC-PERF-MASK-001…006 trên Tier A/B/C (BLK-007); baseline perf CI; đo lại giới hạn 4 mask nặng ở `interactive` (Q9).
- **Routing:** model=sonnet · effort=medium · agent=test-writer; golden: human (Imaging Lead duyệt)
- **Test trước:** TC-GOLD-MASK-005, TC-GOLD-MASK-007, TC-PERF-MASK-001
- **DoD:**
  - [ ] Golden duyệt bởi người · [x] Benchmark trong budget hoặc ghi ngoại lệ · [x] RTM + verification
- **Trạng thái:** Done (PR #633)

## T-M01-16 — Tổng hợp verification + đề xuất cập nhật tài liệu (02_PIPELINE N14, mask_envelope P02)
- **Refs:** AC-M01-01, AC-M01-17
- **Depends:** T-M01-15
- **Files (phạm vi được sửa):** `specs/features/SPEC-M01-mask-engine/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Điền ma trận AC, số đo, ngoại lệ; liệt kê ghi chú cần đồng bộ vào 02_IMAGE_PIPELINE N14 (Q1 kết hợp trong mask, Q4 raster R16 theo level/tile) cho đợt sync tài liệu; DEC-061/062 đã có (Q1/Q5, CHG-0028).
- **Routing:** model=sonnet · effort=low · agent=reviewer
- **Test trước:** — (tổng hợp; kiểm `speclint check` xanh)
- **DoD:**
  - [ ] verification đầy đủ · [ ] RTM cập nhật · [ ] speclint 0 lỗi
- **Trạng thái:** Done (PR #640)

## T-M01-17 — Cấp mask và LocalAdjust cho N14 ở cả hai đường
- **Refs:** [CHG-0095](../../changes/CHG-0095-v1-executor-full-chain/proposal.md), REQ-M01-14, REQ-M01-17, REQ-M01-20, contracts/mask_types.rs
- **Depends:** T-P08-17, T-M01-07, T-M01-09, T-M01-11, T-M04-09, T-M05-05
- **Files:** `crates/literaw-core/src/{graph/develop.rs,nodes/local.rs,mask/**,analysis/mask_refine.rs}`, `crates/literaw-app/src/session/open.rs`, `crates/literaw-app/src/export/develop.rs`, `crates/literaw-gpu/src/develop.rs`, `crates/literaw-core/tests/develop_chain.rs`, `crates/literaw-app/tests/{open_image_ipc,export_job}.rs`
- **Mô tả:** Nối LocalNode/LocalPlan với danh sách mask từ snapshot. Cấp GeomMap S↔O, guide trung tính, hình/raster cọ, luma/color từ N13 chưa chỉnh cục bộ, plane từ A04 và dữ liệu noise/dehaze cho LocalAdjust khi cần. Giữ thứ tự danh sách, tính halo cộng dồn theo CHG-0081 và khóa alpha theo thế hệ hình học/guide/plane phù hợp. Dùng trạng thái pending/unavailable đã có, resolve plane cho ảnh đã đóng bằng cache hoặc phân tích cho phép.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-MASK-003, TC-GOLD-MASK-007 và TC-INT-PIPE-010 qua executor preview + export. Kiểm linear/radial, brush/erase, luma/color và plane AI fixture, hai mask chồng nhau có local clarity/dehaze ở biên tile, có crop/quay. Mỗi edit làm đổi vùng alpha đúng; so preview với export từ sidecar, kiểm thêm ca plane đến muộn và ca disabled/neutral.
- **DoD:** Các test đỏ trước khi nối và xanh sau khi nối. Đạt mục Nghiệm thu chung của CHG-0095, fmt/clippy/test xanh và ghi kết quả thực đo vào verification.
- **Trạng thái:** Done (PR #687)
