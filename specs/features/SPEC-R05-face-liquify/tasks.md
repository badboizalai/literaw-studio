---
id: TASKS-R05
spec: SPEC-R05
status: Active
---
# Tasks — SPEC-R05 (Liquify theo khuôn mặt)

Routing SDD §7.2: toán warp/WGSL = Sonnet high (Opus nếu fail 2 lần); spike so sánh thuật toán = Opus high; IPC/sidecar/UI = Sonnet medium; test từ AC, fixture tổng hợp, i18n = Haiku; BAP, duyệt golden, ngưỡng = human. **DoD chung:** test trước (TC-ID trong comment); `cargo fmt`, `clippy -D warnings`; không `unwrap()`; CPU f64/f32 là tham chiếu cho GPU (Constitution 4.2); không log landmark/toạ độ/đường dẫn; không ảnh người chưa release trong repo; cập nhật tasks/RTM/verification; không sửa spec Approved. **Chặn bởi:** M03 (`FaceSet`, `regions.rs`), P10 (`GeomMap::oriented_to_source`), M04/M05 (mask `person` — có fallback), P02/P11 (N15 trong executor chung T-P11-19), P13 (`sidecar/3.json`, `FaceRef`), R01 (IPC retouch nền T-R01-10), R06 (`limit` T-R06-05), U04 (`CanvasToolHost` T-U04-05, canvas T-U04-13). Các task toán lõi bắt đầu ngay với landmark từ `canonical_face_model`.

```mermaid
flowchart LR
  01-->02-->03
  01-->03
  03-->04
  03-->05
  03-->06
  04-->07
  05-->07
  06-->07
  07-->08-->09-->11
  07-->10-->11
```

## T-R05-01 — Kiểu tham số, schema, trần (contracts → code)
- **Refs:** REQ-R05-01, REQ-R05-04, REQ-R05-17, contracts/liquify_types.rs, contracts/liquify.schema.json
- **Depends:** T-P02-07, T-R01-01
- **Files:** `crates/literaw-retouch/src/liquify/{mod,params,caps}.rs`, `crates/literaw-retouch/tests/liquify_params.rs`, `tools/gen-contracts/src/main.rs`, `specs/features/SPEC-R05-face-liquify/contracts/liquify.schema.json` (bản sinh)
- **Mô tả:** Chuyển `LiquifyFaceParams` (`Default` đặt `protect_lines = true`), `LiquifyManualParams`, `LiquifyMetrics`, `ImageLiquifyMetrics`, `Caps`, `abs_caps`, `LEVEL_CAPS`, `WarpUniforms` (bytemuck 48 B) thành code (serde + schemars); đăng ký `gen-contracts` xuất schema; validate khoảng, `face_ref` (`sidecar/3.json`), kích thước `data` (≤ 1 MiB).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-LIQ-001 (round-trip serde; `Default::default().protect_lines == true`; schema sinh = contract; ngoài khoảng/thiếu `face_ref`/mặt mới `bboxNorm: null`/`data` > 1 MiB bị từ chối; không trường landmark; `size_of::<WarpUniforms>() == 48`)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] `cargo run -p gen-contracts && git diff --exit-code` sạch
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #647)

## T-R05-02 — Spike: MLS similarity vs rigid vs TPS, mật độ lưới, ε
- **Refs:** REQ-R05-05, REQ-R05-06, plan §6, Q9
- **Depends:** T-R05-01, T-M03-03
- **Files:** `spikes/r05-mls/`, `specs/features/SPEC-R05-face-liquify/verification.md` (chỉ mục báo cáo spike)
- **Mô tả:** So sánh trên 30 mặt canonical/SYN + ảnh có release: năng lượng uốn trường, gợn giữa neo, ảnh lưới không gập, thời gian giải CPU; đánh giá mode (`Similarity`/`Rigid`/TPS), mật độ lưới (33²/65²/129²) và ε; xác nhận cấu hình khởi đầu hoặc đề xuất CHG nếu cần đổi.
- **Routing:** model=opus · effort=high · agent=spec-writer (Sonnet hiện thực mã spike)
- **Test trước:** Kiểm thử tái lập trên 30 mặt canonical + lưới ô vuông (đo năng lượng uốn, min/max det J, sai số khả nghịch, thời gian p95)
- **DoD:**
  - [x] Báo cáo trong verification.md §3
  - [x] Cấu hình được xác nhận: CHG-0093 (duyệt 2026-12-30) đổi sang TPS làm trơn, giữ 65²
- **Trạng thái:** Done (PR #650) — thời gian giải trên máy Tier B thật thuộc T-R05-07; ảnh có release chờ BLK-002

## T-R05-03 — Hệ mặt, landmark phái sinh, mô hình 9 slider, TPS ngược + falloff (CPU)
- **Refs:** REQ-R05-02, REQ-R05-03, REQ-R05-04, REQ-R05-05, warp-math.md §1–2, liquify-models.md §2–3
- **Depends:** T-R05-01, T-R05-02, T-M03-03, T-P10-08
- **Files:** `crates/literaw-retouch/src/liquify/{frame,models,tps,spline,field}.rs`, `crates/literaw-retouch/tests/liquify_mls.rs`, `crates/literaw-testkit/tests/fixtures/syn_face/`
- **Mô tả:** Hệ mặt từ `regions.rs` M03 + `GeomMap::oriented_to_source` P10; quy tắc landmark phái sinh đối chiếu `NME34`; `d_i(t)` cho 9 slider; neo tự động + 24 neo elip; TPS làm trơn ngược f64 trên lưới 65² (CHG-0093); falloff C¹; ánh xạ thuận bằng nghịch đảo số của trường B-spline cho 478 landmark.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-LIQ-002 (hệ mặt roll 0°/25°/−40° + `GeomMap::oriented_to_source`; điểm phái sinh khớp `NME34`; tập điểm đúng; tuyến tính), TC-UNIT-LIQ-003 (trần tuyệt đối ±5 % trên 50 mặt canonical biến thể; tổ hợp sau `scale_to_caps` trong mọi trần), TC-UNIT-LIQ-004 (d = 0 ⇒ u ≡ 0; falloff C¹ tại r = 1)
- **DoD:**
  - [ ] Code + test xanh; bench giải lưới ≤ 3 ms CPU Tier B
  - [x] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Partial (PR #654, PR #678) — CHG-0093 đã áp dụng; TC-UNIT-LIQ-002, TC-UNIT-LIQ-003, TC-UNIT-LIQ-004 xanh; ngân sách giải lưới ≤ 3 ms chưa kiểm được trên CPU Tier B (T-R05-07)

## T-R05-04 — Chống gập (Jacobian), Procrustes id_drift, λ, scale_to_caps + kiểm chứng ngưỡng nhận diện
- **Refs:** REQ-R05-07, REQ-R05-08, REQ-R05-10, warp-math.md §4–5, liquify-models.md §5, Q2
- **Depends:** T-R05-03
- **Files:** `crates/literaw-retouch/src/liquify/{fold,identity,caps}.rs`, `crates/literaw-retouch/tests/liquify_guard.rs`
- **Mô tả:** det J từ đạo hàm B-spline trên lưới 257²; λ_fold, λ_id (nhị phân 10 bước); `asym_pct`; `scale_to_caps` dạng đóng + kiểm nhị phân; chạy đánh giá offline tương quan `id_drift` với đánh giá "nhận ra người" và ghi kết quả kiểm chứng ngưỡng vào `verification.md`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-LIQ-006 (tổ hợp cực đoan ⇒ det J ∈ [0,25;4], `limited ∋ fold`), TC-UNIT-LIQ-007 (`id_drift` ≤ 0,05; bất biến similarity ≤ 1e-4), TC-UNIT-LIQ-008 (`scale_to_caps` tối đại với `disp_max_pct` theo IOD, tham số trunc về 0)
- **DoD:**
  - [x] Code + test xanh (proptest ≥ 1000 tổ hợp)
  - [x] fmt, clippy -D warnings
  - [ ] Báo cáo đánh giá ngưỡng nhận diện trong verification.md §3
- **Trạng thái:** Partial (PR #658, PR #678) — kiểm gập 257² và trần tuyệt đối cho tổ hợp theo CHG-0093; TC-UNIT-LIQ-006, TC-UNIT-LIQ-007, TC-UNIT-LIQ-008 xanh. Tìm λ_fold khoảng 47–50 ms/mặt, vượt 3 ms (T-R05-07 đo lại); tương quan `id_drift` với đánh giá "nhận ra người" chờ ảnh có release (BLK-002) và BAP T-R05-11

## T-R05-05 — Đoạn thẳng nền: phát hiện, độ cong, protect_lines
- **Refs:** REQ-R05-12, REQ-R05-13, REQ-R05-14, warp-math.md §7
- **Depends:** T-R05-03, T-M04-06
- **Files:** `crates/literaw-retouch/src/liquify/lines.rs`, `crates/literaw-retouch/tests/liquify_lines.rs`, `crates/literaw-testkit/tests/fixtures/syn_lines/`
- **Mô tả:** Canny + Hough xác suất (clean-room từ bài báo hoặc crate license sạch qua `cargo deny check`; không mã LSD AGPL), loại `MaskClass::Person` (có fallback loại vùng mặt/cổ hình học khi thiếu mask `person`), gộp cộng tuyến, cache theo ảnh; bend qua ánh xạ thuận; ω và nhân trường trước kiểm Jacobian.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-LIQ-009 (SYN-LINES: bend > 2 px khi tắt, ≤ 1 px khi bật; đường trên người bị loại cả khi có và khi thiếu mask `person`; phát hiện ≤ 40 ms)
- **DoD:**
  - [ ] Code + test xanh; `cargo deny check` nếu thêm crate
  - [x] fmt, clippy -D warnings
  - [x] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #678) — TC-UNIT-LIQ-009 đạt trên cảnh chấp nhận với neo CHG-0098. Các ca mở rộng và thời gian trên WSL ở verification.md §3.4, Tier B và TC-GOLD-LIQ-002 còn chờ.

## T-R05-06 — Liquify tay: lưới U_m, dab, codec, giới hạn
- **Refs:** REQ-R05-16, REQ-R05-17, REQ-R05-18, warp-math.md §6
- **Depends:** T-R05-03
- **Files:** `crates/literaw-retouch/src/liquify/manual.rs`, `crates/literaw-retouch/tests/liquify_manual.rs`
- **Mô tả:** Push/Pucker/Bloat/Reconstruct trên `U_m` (đúng quy ước dấu ngược `b = v + U_m`); kẹp biên độ `0,15·cạnh ngắn`; kiểm Jacobian cục bộ mỗi dab; codec `f16q64+zstd+base64url` (≤ 1 MiB, cảnh báo 0,75 MiB); kết hợp `b_faces ∘ b_manual`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-LIQ-010 (round-trip ≤ 1/64 px; dấu Push/Pucker/Bloat đúng; Reconstruct giảm ≥ 95 %; kẹp; det J trong [0,25;4])
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #662)

## T-R05-07 — WGSL warp (B-spline + Lanczos2 chống ringing) + dab GPU + N15 + tile + parity
- **Refs:** REQ-R05-06, REQ-R05-18, REQ-R05-19, REQ-R05-20, REQ-R05-21
- **Depends:** T-R05-04, T-R05-05, T-R05-06, T-P11-19
- **Files:** `crates/literaw-gpu/shaders/retouch/{warp.wgsl,manual_dab.wgsl}`, `crates/literaw-gpu/src/nodes/{retouch_liquify,mod}.rs`, `crates/literaw-core/src/nodes/retouch/liquify.rs`, `crates/literaw-core/src/graph/develop.rs`, `crates/literaw-gpu/tests/warp_parity.rs`, `crates/literaw-retouch/benches/liquify.rs`
- **Mô tả:** Prefilter B-spline (CPU), shader lấy mẫu Lanczos2 kẹp chống ringing / bilinear; danh sách mặt theo tile (≤ 16/tile); halo `⌈max‖u‖⌉ + 3 px`; gắn R05 cuối N15 trong executor dùng chung; parity CPU/GPU 3 adapter-class; khả nghịch.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-LIQ-005 (24MP vs 61MP ≤ 0,2 điểm %; gradient không nhảy), TC-UNIT-LIQ-011 (trường GPU ≤ 0,02 px; khả nghịch ≤ 0,3 px; bit-identical), TC-PERF-LIQ-001, TC-PERF-LIQ-002
- **DoD:**
  - [x] Code + test xanh (CPU + WGSL trên Vulkan llvmpipe); probe hiệu năng đã chạy trên WSL (đo ngân sách §5 trên Tier A/B/C thật còn mở)
  - [x] fmt, clippy -D warnings; `size_of::<WarpUniforms>() == 48`
  - [x] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #699) — CHG-0102, WGSL warp/dab, N15/halo và parity Vulkan llvmpipe xanh; parity 3 lớp adapter phần cứng và đo ngân sách §5 trên Tier A/B/C thật ghi nhận mở ở verification.md §3.7

## T-R05-08 — Số đo + IPC (`ret_layer_upsert`, `ret_get_metrics`, `ret_liquify_brush_*`, `ret_liquify_overlay`), không auto, xác nhận sync, riêng tư
- **Refs:** REQ-R05-09, REQ-R05-11, REQ-R05-15, REQ-R05-22, REQ-R05-23, REQ-R05-26
- **Depends:** T-R05-07, T-R01-10, T-R06-05, T-M03-10
- **Files:** `crates/literaw-retouch/src/liquify/metrics.rs`, `crates/literaw-app/src/ipc/{retouch_skin,retouch_liquify,commands,version}.rs`, `crates/literaw-app/src/session/`, `crates/literaw-app/tests/retouch_liquify_ipc.rs`, `crates/literaw-app/capabilities/main.json`, `tools/gen-contracts/`, `specs/features/SPEC-F04-typed-ipc/contracts/ipc-schema.json`, `ui/src/lib/ipc/{bindings.ts,client.ts,bootstrap.test.ts}`
- **Mô tả:** `LiquifyMetrics` (với `disp_max_pct` theo IOD, `embed_sim: None` ở v1) + `ImageLiquifyMetrics`; `ret_apply_auto` bỏ qua liquify; hook xác nhận cho sync U08 / nguồn ngoài chỉnh tay; `ret_liquify_brush_{begin,append,end,cancel}` (1 History/nét) và `ret_liquify_overlay` (sau warp, không đổi `paramsVersion`); mặt không hợp lệ/unbound; tăng minor IPC + sinh hợp đồng F04; log chỉ số lượng/thời gian.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-LIQ-001 (sidecar/log/mạng), TC-INT-LIQ-002 (metrics + `scale_to_caps` qua R06 mock), TC-INT-LIQ-003 (auto không tạo; xác nhận), TC-INT-LIQ-004 (mặt không hợp lệ/unbound), TC-INT-LIQ-006 (`embed_sim: None` ở v1 + trait mock không lưu đĩa/log)
- **DoD:**
  - [x] Code + test xanh; `cargo run -p gen-contracts && git diff --exit-code` và `capability-audit` sạch
  - [x] fmt, clippy -D warnings
  - [x] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #763)

## T-R05-09 — UI `LiquifyPanel.svelte` + cọ tay + mở rộng `LandmarkOverlay.svelte` + i18n/tooltip/guide vi/en
- **Refs:** REQ-R05-11, REQ-R05-16, REQ-R05-22, REQ-R05-25, spec §6, Q3, Q6
- **Depends:** T-R05-08, T-M03-11, T-U04-05, T-U04-13
- **Files:** `ui/src/lib/panels/retouch/{LiquifyPanel.svelte,LiquifyPanel.test.ts,LandmarkOverlay.svelte,ConfirmFaceChange.svelte}`, `ui/src/lib/canvas/tools/LiquifyBrushTool.ts`, `ui/e2e/retouch/liquify.spec.ts`, `locales/{vi,en}.json`, `docs/05-ux/user-guide/{vi,en}/07-tao-dang-khuon-mat-va-co-the.md`, catalog help và i18n sinh
- **Mô tả:** 9 slider theo mặt chọn (tái dùng `FacePicker` M03, ẩn `forehead`), vạch trần ngữ cảnh + "lực cản", nhãn "đã giới hạn" (giá trị hiệu lực), đặt lại; công cụ cọ 4 chế độ (`KeyL`, `[`/`]`) + kích thước/áp lực trên `CanvasToolHost`; mở rộng `LandmarkOverlay.svelte` vẽ điểm điều khiển + elip sau warp; hộp thoại xác nhận; thêm tool-leaf mới ở `retouch.liquify.*`, chuỗi ở `common.liquify.*` + `common.history.*`, cập nhật `tooltip_long` thang mới và guide `#liquify-mat` (vi/en).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-LIQ-002 (xác nhận sync), TC-E2E-LIQ-003 (60 FPS, undo từng nét), TC-E2E-LIQ-004 (overlay sau warp), TC-E2E-LIQ-006 (i18n/schema F05/a11y)
- **DoD:**
  - [ ] `pnpm check`, `pnpm test`, `pnpm e2e` (phần liên quan trên CI), `pnpm i18n:check` xanh
  - [ ] Không chuỗi hardcode; ngân sách JS shell ban đầu giữ ≤ 250 KB gzip (nạp panel lười nếu cần)
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #778) — còn mở: hộp thoại xác nhận chưa có nơi gọi, trần ngữ cảnh mới có ở mắt, số đo liquify chờ T-R05-12 (verification.md §4)

## T-R05-10 — Golden (trần, đường nền, warp, tile) + bias Monk
- **Refs:** REQ-R05-04, REQ-R05-13, REQ-R05-19, REQ-R05-20, REQ-R05-24
- **Depends:** T-R05-07, T-M04-15
- **Files:** `crates/literaw-testkit/tests/{liquify_golden,liquify_monk}.rs`, `crates/literaw-testkit/tests/fixtures/{syn_face,syn_lines}/`, `docs/08-qa/reports/monk-r05.md`
- **Mô tả:** Golden 50 mặt (trần), G3 nền kiến trúc (recall đoạn ≥ 0,9), G3 warp level 3, tile vs full; báo cáo bias 4 nhóm Monk (CI95, "không đủ dữ liệu" khi n < 30). Golden mới qua PR riêng, người duyệt.
- **Routing:** model=haiku · effort=medium · agent=test-writer (golden do human duyệt)
- **Test trước:** TC-GOLD-LIQ-001, TC-GOLD-LIQ-002, TC-GOLD-LIQ-003, TC-GOLD-LIQ-004, TC-GOLD-LIQ-005, TC-INT-LIQ-005, TC-E2E-LIQ-001
- **DoD:**
  - [ ] Golden duyệt bởi Imaging Lead
  - [ ] Báo cáo bias trong verification.md
- **Trạng thái:** Todo

## T-R05-11 — BAP (tự nhiên, nhận ra người) + hiệu chỉnh trần level
- **Refs:** REQ-R05-24, spec §6.1, Q2, Q7, Q11
- **Depends:** T-R05-08, T-R05-09, T-R05-10
- **Files:** `docs/08-qa/reports/bap-r05.md` (báo cáo)
- **Mô tả:** BAP §4.3 với biến thể mặc định ngữ cảnh / ×1,5 / tham chiếu; câu "nhận ra người" (kể cả mặt nghiêng 30–45°); đánh giá `LEVEL_CAPS` và ngưỡng `id_drift` level — ghi kết quả và mở CHG nếu cần thay đổi hằng số/trần đã khóa.
- **Routing:** model=human · effort=high · agent=Trend Curator + UX + QA
- **Test trước:** TC-E2E-LIQ-005 (panel ≥ 30 người, tiêu chí Concept §4.3, theo nhóm Monk)
- **DoD:**
  - [ ] Báo cáo BAP theo nhóm Monk
  - [ ] Ghi kết quả gate và liên kết golden được duyệt (mở CHG nếu đề xuất sửa `LEVEL_CAPS`)
- **Trạng thái:** Todo

## T-R05-12 — Chạy liquify mặt và liquify tay trong N15
- **Refs:** [CHG-0095](../../changes/CHG-0095-v1-executor-full-chain/proposal.md), REQ-R05-06, REQ-R05-20, contracts/liquify_types.rs, contracts/warp-math.md
- **Depends:** T-R04-11, T-R05-05, T-R05-06, T-R05-07, T-R05-08
- **Files:** `crates/literaw-core/src/{graph/develop.rs,nodes/retouch/**}`, `crates/literaw-app/src/export/develop.rs`, `crates/literaw-gpu/src/develop.rs`, `crates/literaw-core/tests/develop_chain.rs`, `crates/literaw-app/tests/{open_image_ipc,export_job}.rs`
- **Mô tả:** Nối lớp mặt và lưới liquify tay từ T-R05-07/08, cùng face_ref/landmark/lưới được duyệt, hình học nguồn và đường nền. Dùng warp N15, halo theo độ dời và cùng giới hạn Jacobian/nhận diện ở cả hai đường; giữ thứ tự với lớp màu và N17.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-LIQ-011, TC-GOLD-LIQ-004 và TC-INT-PIPE-010 qua executor preview + export. Ca dịch chuyển mặt, cọ tay và protect_lines có đường nền qua biên tile và crop lệch; đo biến dạng, đường nền và parity với giới hạn giữ nguyên. Thêm ca sidecar mặt không bind và ca warp trung tính.
- **DoD:** Các test đỏ trước khi nối và xanh sau khi nối. Đạt mục Nghiệm thu chung của CHG-0095, fmt/clippy/test xanh và ghi kết quả thực đo vào verification.
- **Trạng thái:** Todo
