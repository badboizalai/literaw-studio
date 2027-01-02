---
id: TASKS-P11
spec: SPEC-P11
status: Active
---
# Tasks — SPEC-P11

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết trước và xanh (`cargo nextest run -p literaw-core -p literaw-gpu -p literaw-app`); golden `cargo test -p literaw-golden` không regenerate; `cargo fmt`, `clippy -D warnings` sạch; không `unwrap()` sản phẩm; span có `sessionId` không có đường dẫn; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`.

Đồ thị: `01 → {02, 03, 06}`; `02 → 04 → 05`; `03 → {07, 09}`; `06 → {07, 08}`; `07 → 10`; `{05, 09} → 11 → 12 → 13`; `{11, 08} → 14`; `{05, 04} → 15`; `{10, 13, 14, 15} → 16 → 17`.
IMP liên quan: IMP-PIPE-006, IMP-PIPE-007, IMP-PIPE-009, IMP-PIPE-010.

Vị trí mã theo `01_REPO_STRUCTURE` và mã đã merge: kiểu/thuật toán P11 ở `literaw-core` (cạnh `graph/`), shader ở `crates/literaw-gpu/shaders/`, command IPC ở `crates/literaw-app/src/ipc/commands.rs` (DEC-162). Không tạo crate `literaw-pipeline` (CHG-0020).

## T-P11-01 — Spike đo chuỗi mở ảnh + upload + Iris Xe
- **Refs:** REQ-P11-03, REQ-P11-13, AC-P11-02, AC-P11-11, NFR-001, NFR-002
- **Depends:** T-F01-04, T-P01-04, T-F02-06, T-P02-11
- **Files:** `spikes/p11-open/**` (trên `main`, CHG-014), `specs/features/SPEC-P11-preview-pyramid-memory/verification.md` (§2)
- **Mô tả:** Timebox 0,5 ngày. Đo unpack (route B), upload mosaic, binning, đồ thị L2 giả (5 kernel), present qua sink F02 cho 24MP/61MP/X-T5 40MP trên Tier B và Iris Xe. Kết luận phân rã plan §2.2 và đề xuất ngưỡng Q-P11-01.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** n/a (spike) — bench nháp JSON
- **DoD:**
  - [x] Số đo + máy ghi verification §2
  - [x] Ghi chú cho Q-P11-01
- **Trạng thái:** Done (PR #128) — đo trên M-A; Tier B, Iris Xe và sink end-to-end chưa đo (§2.1)

## T-P11-02 — `downsample2x` WGSL + CPU tham chiếu + `PreviewPyramid`
- **Refs:** REQ-P11-01, AC-P11-01, IMP-PIPE-006
- **Depends:** T-P11-01
- **Files:** `crates/literaw-gpu/shaders/pyramid/downsample2x.wgsl`, `crates/literaw-core/src/pyramid/{mod.rs,cpu_ref.rs}`, `crates/literaw-core/tests/pyramid.rs`
- **Mô tả:** Box 2×2 linear RGBA16F, xử lý cạnh lẻ (lặp pixel biên), L1..L4; L0 không cấp phát toàn khung khi zoom < 100 %.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PYR-001
- **DoD:**
  - [x] DoD chung
  - [x] GPU vs CPU f64 sai số ≤ 1e-3
- **Trạng thái:** Done (PR #130) — sai số GPU tính 1e-3 × max(1, giá trị) do độ chính xác RGBA16F (verification §1)

## T-P11-03 — `select_level` thuần + Chất lượng preview + threads
- **Refs:** REQ-P11-06, REQ-P11-13, AC-P11-05, AC-P11-11, FR-178
- **Depends:** T-P11-01
- **Files:** `crates/literaw-core/src/pyramid/level.rs`, `crates/literaw-core/src/exec/threads.rs`, `crates/literaw-core/tests/level_table.rs`
- **Mô tả:** Hàm thuần theo contract; bảng kỳ vọng ≥ 60 dòng; đổi `performance.threads` xây lại pool không khởi động lại app.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-PIPE-005, TC-UNIT-PYR-002, TC-UNIT-PYR-004
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #135) — unit (TC-UNIT-PIPE-005, TC-UNIT-PYR-002/-004) xanh; TC-PERF-PYR-004 (slider Low iGPU) chưa đo

## T-P11-04 — Chuỗi mở ảnh không chặn: ảnh nhúng → half-size → L3/L2
- **Refs:** REQ-P11-02, REQ-P11-03, REQ-P11-04, AC-P11-02, AC-P11-03, FR-006
- **Depends:** T-P11-02, T-P01-04, T-P01-08, T-P03-06, T-P02-13
- **Files:** `crates/literaw-app/src/session/open.rs`, `crates/literaw-core/src/pyramid/build.rs`, `crates/literaw-app/tests/open_nonblocking.rs`
- **Mô tả:** `dev_open_image` trả ngay; decode nền; half-size dùng `halfsize.wgsl` của P03 (T-P03-06, không viết kernel binning riêng); phát L3 rồi L2; patch trong lúc nạp chỉ tăng version; `render-state` `'loading'` chỉ phát sau khi CHG cộng thêm vào `SPEC-F04` (`events.md`) được duyệt (Q-P11-03) — chưa duyệt thì dừng phần event theo quy tắc agent 2.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-PYR-001, TC-PERF-PYR-001
- **DoD:**
  - [ ] DoD chung
  - [ ] Phân rã span ghi verification — mới có phần mosaic → L4 (§2.3)
- **Trạng thái:** Partial (PR #253) — `open_image`, half-size → L1…L4, L3 → L2 và TC-INT-PYR-001 xanh; còn `'loading'` (chờ CHG-0038), command `dev_open_image` (chờ T-U02-03/04), decode LibRaw thật và TC-PERF-PYR-001 trên tệp RAW

## T-P11-05 — Crossfade ảnh nhúng → render (UI canvas)
- **Refs:** REQ-P11-05, AC-P11-04
- **Depends:** T-P11-04, T-U04-03
- **Files:** `ui/src/lib/develop/canvas/EmbeddedCrossfade.svelte`, `ui/tests/develop/crossfade.test.ts`, `locales/vi.json`, `locales/en.json` (`view.status.*`)
- **Mô tả:** Lớp ảnh nhúng giữ tới khung `final` đầu tiên, crossfade 150 ms, giữ khớp kích thước; nhãn `view.status.loading_raw` `aria-live`.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** TC-E2E-PYR-001
- **DoD:**
  - [ ] DoD chung
  - [ ] `prefers-reduced-motion` → chuyển tức thì
- **Trạng thái:** Done (PR #280) — component `EmbeddedCrossfade.svelte` + vitest 5/5; TC-E2E-PYR-001 mới ở mức component, E2E trình duyệt thật chưa chạy

## T-P11-06 — `MemoryBudget` + `MemoryLedger` + `MachineInfo`
- **Refs:** REQ-P11-10, AC-P11-08, IMP-PIPE-010, NFR-018
- **Depends:** T-P11-01
- **Files:** `crates/literaw-core/src/memory/{mod.rs,budget.rs,ledger.rs,machine.rs}`, `crates/literaw-core/Cargo.toml` (`windows` dưới `cfg(windows)`, DEC-053), `crates/literaw-core/tests/memory_budget.rs`, `specs/features/SPEC-P11-preview-pyramid-memory/contracts/memory-budget.json` (đồng bộ sinh)
- **Mô tả:** Công thức theo contract, test bảng với `memory-budget.json`; ledger nguyên tử + `Reservation` RAII; NodeCache P02 đăng ký qua ledger.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PYR-003, TC-INT-PYR-004
- **DoD:**
  - [x] DoD chung
  - [x] DXGI qua crate `windows` (DEC-053, Q-P11-05) + `cargo deny check` xanh; Linux/lỗi truy vấn → fallback theo tier
  - [x] `max_sessions` hiệu lực = 1 khi RAM tổng < 12 GiB (Q-P11-06)
- **Trạng thái:** Done (PR #161) — ledger chưa có nơi gọi trong pipeline; AC-P11-08 đạt một phần (verification)

## T-P11-07 — Thang suy giảm + `dev://degraded{reason:'low_memory'}`
- **Refs:** REQ-P11-11, AC-P11-09
- **Depends:** T-P11-03, T-P11-06, T-P02-15, T-F04-05
- **Files:** `crates/literaw-core/src/memory/degrade.rs`, `crates/literaw-core/tests/degrade.rs`, `crates/literaw-app/tests/low_vram.rs`
- **Mô tả:** `next_step` thuần + áp dụng; phục hồi có trễ (70 %/10 s); event một lần mỗi bậc ≥ 2.
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PIPE-015, TC-INT-PYR-005
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #175)

## T-P11-08 — `SessionResidency` + idle trim
- **Refs:** REQ-P11-12, REQ-P11-26, AC-P11-10, AC-P11-22, IMP-PIPE-009
- **Depends:** T-P11-06, T-P13-08
- **Files:** `crates/literaw-app/src/session/residency.rs`, `crates/literaw-app/tests/residency.rs`
- **Mô tả:** LRU session, autosave trước khi giải phóng, giữ params + L4; giải phóng cache sau 60 s không session.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PYR-006
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #263)

## T-P11-09 — `ViewportRenderer`: tile 512² L0, LRU 64, tâm ra, dirty tile
- **Refs:** REQ-P11-07, REQ-P11-08, REQ-P11-09, AC-P11-06, AC-P11-07, FR-029
- **Depends:** T-P11-03, T-P03-17
- **Files:** `crates/literaw-core/src/viewport/{mod.rs,tile_cache.rs,compose.rs}`, `crates/literaw-core/tests/viewport.rs`
- **Mô tả:** Lưới tile cố định, cache gắn `params_version`, ghép khung viewport trên GPU, L1 phóng tạm cho vùng thiếu.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-PYR-002, TC-INT-PYR-003, TC-PERF-PYR-003
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #499)

## T-P11-10 — Áp lực ngân sách trên zoom: tile 256² khi suy giảm
- **Refs:** REQ-P11-11, AC-P11-09
- **Depends:** T-P11-07, T-P11-09
- **Files:** `crates/literaw-core/src/viewport/tile_cache.rs`, `crates/literaw-core/tests/viewport_degrade.rs`
- **Mô tả:** Bậc 3 thu tile 100 % về 256² và giảm số tile; phục hồi khi ngân sách trở lại.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-PYR-005
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #518)

## T-P11-11 — `plan_tiles` không gian đầu ra + ánh xạ ngược N17 + halo
- **Refs:** REQ-P11-14, AC-P11-12, IMP-PIPE-007
- **Depends:** T-P11-04, T-P11-09, T-P10-08
- **Files:** `crates/literaw-core/src/tiles/{plan.rs,inverse_map.rs}`, `crates/literaw-core/tests/tile_plan_prop.rs`
- **Mô tả:** Hàm thuần lập tile; ROI nguồn = ảnh ngược của tile đầu ra + halo nhân hệ số scale; proptest 1.000 cấu hình gồm 102MP và kích thước lẻ.
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PIPE-004, TC-UNIT-PYR-005
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #528)

## T-P11-12 — `GlobalPasses` 1/8 dùng chung preview + export
- **Refs:** REQ-P11-15, AC-P11-13
- **Depends:** T-P11-11, T-P05-11, T-P05-17
- **Files:** `crates/literaw-core/src/tiles/global.rs`, `crates/literaw-core/tests/global_passes.rs`
- **Mô tả:** Khai báo node `global` trong registry (P02 metadata), tính một lần từ L3, cache theo hash section; preview mọi level lấy mẫu cùng texture.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-GOLD-PYR-001 (phần b)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #544)

## T-P11-13 — `TileExporter` 3 giai đoạn + `RowSink` + hủy
- **Refs:** REQ-P11-16, REQ-P11-19, REQ-P11-20, REQ-P11-22, AC-P11-14, AC-P11-16, AC-P11-17, AC-P11-19
- **Depends:** T-P11-12
- **Files:** `crates/literaw-core/src/export/{mod.rs,stages.rs,row_sink.rs}`, `crates/literaw-core/tests/tile_export.rs`, `crates/literaw-core/benches/export_render.rs`
- **Mô tả:** Upload‖compute‖readback, ring dải bounded 2, thứ tự cố định, dither theo tọa độ tuyệt đối, kiểm hủy mỗi tile, `abort` đúng 1 lần.
- **Routing:** model=opus · effort=xhigh · agent=implementer-rust
- **Test trước:** TC-INT-PYR-007, TC-INT-PYR-008, TC-INT-PIPE-009, TC-INT-PIPE-012, TC-PERF-PYR-005
- **DoD:**
  - [x] DoD chung
  - [x] VRAM đỉnh ≤ 0,45 GB ở 102MP tổng hợp
- **Trạng thái:** Done (PR #557) — đo trên llvmpipe; dGPU, Iris Xe chưa đo (verification §1, §2)

## T-P11-14 — Device lost: preview + export restart
- **Refs:** REQ-P11-21, AC-P11-18, NFR-033
- **Depends:** T-P11-13, T-P11-08
- **Files:** `crates/literaw-app/src/session/recover.rs`, `crates/literaw-app/tests/device_lost.rs`
- **Mô tả:** Bắt device lost, tạo lại device (F02/P02), nạp lại mosaic từ RAM, dựng lại L2, `RowSink::restart`, phát `dev://degraded{reason:'gpu_lost'}`.
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PIPE-014, TC-INT-PYR-009
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #569)

## T-P11-15 — Khung tới `PreviewSink` + `render_thumbnail` ưu tiên thấp + `dev_memory_stats`
- **Refs:** REQ-P11-23, REQ-P11-24, REQ-P11-28, AC-P11-20, AC-P11-21, AC-P11-24
- **Depends:** T-P11-04, T-P11-05, T-F04-04, T-F04-05
- **Files:** `crates/literaw-app/src/session/frames.rs`, `crates/literaw-app/src/session/thumbnail.rs`, `crates/literaw-app/src/ipc/commands.rs`, `crates/literaw-app/tests/frames_order.rs`, `crates/literaw-app/tests/thumb_priority.rs`
- **Mô tả:** Bỏ khung `gen` cũ; `render_thumbnail` nhường GPU khi có tương tác; `dev_memory_stats` (không đường dẫn).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PYR-010, TC-INT-PYR-011, TC-INT-PYR-012
- **DoD:**
  - [ ] DoD chung
  - [ ] `gen-contracts` + `git diff --exit-code` xanh
- **Trạng thái:** Done (PR #289)

## T-P11-16 — Golden preview ≈ export, đa adapter + perf/soak + prefetch (flag)
- **Refs:** REQ-P11-17, REQ-P11-18, REQ-P11-22, REQ-P11-25, REQ-P11-27, AC-P11-13, AC-P11-15, AC-P11-19, AC-P11-22, AC-P11-23
- **Depends:** T-P11-10, T-P11-13, T-P11-14, T-P11-15, T-P11-19
- **Files:** `crates/literaw-golden/tests/pyramid_*.rs`, `crates/literaw-golden/manifests/g-pyr.json`, `tools/bench/p11_soak/**`, `crates/literaw-app/src/session/prefetch.rs`
- **Mô tả:** Bộ G-PYR, so preview L2 vs export thu nhỏ (ΔE00/SSIM), tile 512 vs 1024, CI dGPU vs WARP; soak 500 lần; prefetch sau flag `preview-prefetch`.
- **Routing:** model=sonnet · effort=medium · agent=test-writer
- **Test trước:** TC-GOLD-PYR-001, TC-GOLD-PYR-002, TC-GOLD-PYR-003, TC-INT-PIPE-010, TC-PERF-PYR-002, TC-PERF-PYR-004, TC-PERF-PYR-006, TC-PERF-PYR-007
- **DoD:**
  - [ ] DoD chung
  - [ ] Golden không regenerate để ép xanh
- **Trạng thái:** Partial (PR #639): G-PYR tổng hợp ở `crates/literaw-testkit/` (không có crate `literaw-golden`); AC-P11-15 chưa đạt ở ca dehaze; AC-P11-19 chưa đạt (WARP lệch 2 LSB ở 3/10 ảnh); soak chưa chạy; TC-PERF-PYR-002, -004 chưa chạy; TC-PERF-PYR-007 mới kiểm phần điều kiện.

## T-P11-17 — Review cuối + điền verification
- **Refs:** AC-P11-01, AC-P11-24
- **Depends:** T-P11-16
- **Files:** `specs/features/SPEC-P11-preview-pyramid-memory/verification.md`
- **Mô tả:** Reviewer kiểm ma trận AC, ngân sách RAM/VRAM theo hạng máy, ngưỡng X-Trans, chốt Câu hỏi mở.
- **Routing:** model=human · effort=medium · agent=reviewer
- **Test trước:** n/a
- **DoD:**
  - [ ] Mọi AC có bằng chứng hoặc lý do hoãn
- **Trạng thái:** Done (PR #646)

## T-P11-18 — Event `loading` và `dev://open-failed` khi mở ảnh (CHG-0038)
- **Refs:** CHG-0038, REQ-P11-04, AC-P11-03, REQ-F04-20
- **Depends:** T-P11-04
- **Files:** `crates/literaw-app/src/ipc/events.rs`, `crates/literaw-app/src/session/open.rs`, `crates/literaw-app/tests/open_nonblocking.rs`, `docs/07-engineering/05_API_CONTRACTS.md`, tệp sinh lại (`ipc-schema.json`, `bindings.ts`), `UI_API_VERSION`
- **Mô tả:** hiện thực CHG-0038 §2 và §5; tăng minor `apiVersion`. `error` không chứa đường dẫn tệp.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PYR-001 (chuỗi `loading → rendering → idle`), decode lỗi → đúng 1 `open-failed`, hủy → không phát
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #262)

## T-P11-19 — Bộ thực thi Develop đủ chuỗi trên CPU, dùng chung cho preview và export
- **Refs:** CHG-0085, REQ-P11-03, REQ-P11-17
- **Depends:** T-P11-10, T-P11-14
- **Files:** `crates/literaw-core/src/graph/{develop.rs,mod.rs}`, `crates/literaw-core/src/export/mod.rs`, `crates/literaw-core/tests/develop_chain.rs`
- **Mô tả:** Từ một mức `PreviewPyramid` và `DevelopParams` ra RGBA8 sRGB, chạy các node đã có theo thứ tự của registry, dùng cache và hủy sẵn có. Cùng bộ thực thi cấp `TileSource` cho export. Không viết lại toán của node. Node chưa có hàm chạy được thì bỏ qua khi giá trị là trung tính; khi khác trung tính phải ghi `tracing::warn` một lần và liệt kê trong verification, không im lặng.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** ảnh tổng hợp: params mặc định cho kết quả bằng gọi lần lượt từng node; đổi exposure, HSL, crop đều đổi ảnh đúng hướng; tile khớp toàn khung; preview L2 so với export thu nhỏ trong ngưỡng TC-GOLD-PYR-001; hủy giữa chừng dừng sớm
- **DoD:**
  - [x] Code + test xanh
  - [x] fmt, clippy -D warnings (Rust) hoặc lint, check (UI)
  - [x] verification.md ghi kết quả và phần còn thiếu
- **Trạng thái:** Done (PR #598)

## T-P11-20 — `dev_open_image`, `dev_close_image`, `dev_set_viewport` và sink ChannelRaw
- **Refs:** CHG-0085, REQ-P11-02, REQ-P11-03, REQ-P11-04, REQ-P11-23, ADR-012
- **Depends:** T-P11-19
- **Files:** `crates/literaw-app/src/session/{open.rs,frames.rs,close.rs,commands.rs,mod.rs}`, `crates/literaw-app/src/ipc/{mod.rs,frames.rs,events.rs}`, `crates/literaw-app/src/main.rs`, `crates/literaw-app/{build.rs,capabilities/**}`, `crates/literaw-app/tests/open_image_ipc.rs`, `ui/src/lib/ipc/bindings.ts` (sinh lại)
- **Mô tả:** Đăng ký ba lệnh theo `05_API_CONTRACTS`. Ảnh lấy theo `imageId` của thư viện, decode bằng LibRaw thật và demosaic đã có, gọi `open_image` với bộ thực thi T-P11-19. Khung đi qua `Channel<Bin>` theo ADR-012 (C3) kèm `dev://preview-frame`; giữ tối đa một khung chờ. Nạp `SampleFrames`, `WbFrames`, `AutoToneFrames` từ cùng khung. Đóng ảnh thì hủy việc và giải phóng bộ nhớ.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** mở RAW tổng hợp nhận L3 rồi L2 `final`; `dev_set_params` cho khung mới có `paramsVersion` đúng; tệp hỏng phát sự kiện lỗi và app còn dùng được; đóng khi đang decode không rò luồng
- **DoD:**
  - [x] Code + test xanh
  - [x] fmt, clippy -D warnings (Rust) hoặc lint, check (UI)
  - [x] verification.md ghi kết quả và phần còn thiếu
- **Trạng thái:** Done (PR #608)

## T-P11-21 — Chuỗi GPU và sink SharedBuffer cho preview tương tác
- **Refs:** CHG-0085, REQ-P11-17, REQ-P11-23, ADR-012
- **Depends:** T-P11-20
- **Files:** `crates/literaw-gpu/src/{develop.rs,lib.rs}`, `crates/literaw-gpu/tests/develop_parity.rs`, `crates/literaw-app/src/session/{frames.rs,open.rs}`
- **Mô tả:** Chạy chuỗi bằng node WGSL đã có, readback một lần ở cuối, lùi về CPU khi mất GPU hoặc khi node chưa có WGSL. Thêm sink SharedBuffer (Windows) theo `probe_sink`. Số đo tương tác chỉ lấy trên máy Windows có GPU thật; chưa đo được thì ghi "chưa đo".
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** parity GPU và CPU trong ngưỡng TC-INT-PIPE-005; mất thiết bị giữa chừng vẫn có khung CPU
- **DoD:**
  - [x] Code + test xanh
  - [x] fmt, clippy -D warnings (Rust) hoặc lint, check (UI)
  - [x] verification.md ghi kết quả và phần còn thiếu
- **Trạng thái:** Done (PR #659, #772)
