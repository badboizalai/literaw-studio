---
id: TASKS-M06
spec: SPEC-M06
status: Active
---
# Tasks — SPEC-M06 (Heal / Clone / Xóa vật thể)

Routing theo SDD §7.2. **DoD chung:** test trước (gắn TC-ID), fmt/clippy hoặc lint/check UI, clean-room, log không chứa tọa độ/đường dẫn, cập nhật tasks/RTM/verification. Gate bật mặc định cần xác nhận FTO và số đo thực tế. **Hoãn sau 1.0:** T-M06-09/10 giữ ID và status Todo; không nằm trên đường phụ thuộc 1.0. Visualize Spots và phím Y hoãn cùng FR-076.

## T-M06-01 — Kiểu HealOp, schema op và validator nguyên tử
- **Refs:** REQ-M06-01, REQ-M06-16, AC-M06-01, Q1, Q9
- **Depends:** T-P02-23, T-P13-CHG6-01, T-M01-02
- **Files:** `crates/literaw-retouch/src/heal/types.rs`, `crates/literaw-retouch/tests/heal_types.rs`, `crates/literaw-core/src/params/heal.rs`, `crates/literaw-core/tests/heal_params.rs`
- **Mô tả:** Serde/schemars cho op, tái sử dụng phong bì P02 và migration P13. Kiểm tra số op, source/engine, bán kính, bbox 25 % và ngân sách lrs1 chung M01. Giữ nguyên kiểu đọc/lưu phong bì P02.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust; human: Tech Lead duyệt CHG
- **Test trước:** TC-UNIT-HEAL-001 (round-trip, đúng biên 1 000 và 25 %, từ chối trên biên, shape/mode/source/engine sai và nét vượt ngân sách).
- **DoD:**
  - [x] Code/tài liệu + test xanh · [x] RTM + verification
- **Trạng thái:** Done (PR #613)

## T-M06-02 — Chọn nguồn tự động tất định
- **Refs:** REQ-M06-03, AC-M06-04
- **Depends:** T-M06-01, T-M01-05
- **Files (phạm vi được sửa):** `crates/literaw-retouch/src/heal/source_pick.rs`, `crates/literaw-retouch/tests/heal_source.rs`
- **Mô tả:** 120 ứng viên lưới + 32 ChaCha8 seed blake3(op.id); chi phí vành 0,25r bằng integral image Oklab; loại ngoài ảnh/vùng cấm; tie-break chỉ số; `pick_again` loại offset hiện tại.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-HEAL-003 (vành [2r, 6r], tránh protect và đích khác, SSD ≤ 1,2× brute-force, tie-break khi cùng chi phí và hết nguồn).
- **DoD:**
  - [x] Code/tài liệu + test xanh · [x] RTM + verification
- **Trạng thái:** Done (PR #638)

## T-M06-03 — Clone + Poisson multigrid CPU f64
- **Refs:** REQ-M06-04, REQ-M06-05, AC-M06-05
- **Depends:** T-M06-01
- **Files (phạm vi được sửa):** `crates/literaw-retouch/src/heal/{clone,poisson}.rs`, `crates/literaw-retouch/tests/heal_poisson.rs`, `crates/literaw-retouch/benches/poisson.rs`
- **Mô tả:** Clone theo công thức alpha. Poisson tuyến tính Dirichlet, CPU f64, tol 1e-4 trong tối đa 20 V-cycle (Q6).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-HEAL-004 (clone ≤ 1e-6), TC-UNIT-HEAL-005 (nguồn tối đi một hằng số, hồi phục ≤ 1e-3, gồm vùng tối và hội tụ).
- **DoD:**
  - [x] Code/tài liệu + test xanh · [x] RTM + verification
- **Trạng thái:** Done (PR #636)

## T-M06-04 — WGSL clone + smoother Poisson đỏ-đen, parity GPU/CPU
- **Refs:** REQ-M06-05, REQ-M06-14, REQ-M06-15, AC-M06-05, AC-M06-11
- **Depends:** T-M06-03, T-P11-21
- **Files:** `crates/literaw-gpu/src/shaders/heal/{clone,poisson_rb}.wgsl`, `crates/literaw-gpu/src/{heal,develop}.rs`, `crates/literaw-gpu/tests/heal_parity.rs`
- **Mô tả:** Shader f32, tích hợp vào chuỗi P11. Chọn CPU khi GPU thiếu khả năng hoặc không đạt parity.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-HEAL-005 (GPU vs CPU ≤ 1e-3 tương đối, ΔE00 max ≤ 0,5, fallback giữ kết quả đúng).
- **DoD:**
  - [x] Code/tài liệu + test xanh · [x] RTM + verification
- **Trạng thái:** Done (PR #676)

## T-M06-05 — Remove cổ điển: pyramid + NNF ngẫu nhiên + EM bỏ phiếu, tất định theo khối
- **Refs:** REQ-M06-06, REQ-M06-14, AC-M06-06
- **Depends:** T-M06-01
- **Files (phạm vi được sửa):** `crates/literaw-retouch/src/heal/inpaint_classic/{pyramid,nnf,vote,mod}.rs`, `crates/literaw-retouch/tests/inpaint_classic.rs`, `crates/literaw-retouch/benches/inpaint_classic.rs`
- **Mô tả:** Clean-room từ Wexler/Barnes, khối 64×64 lịch Jacobi, ChaCha8 seed từ id/level/iter, tích lũy phiếu theo thứ tự cố định. Giữ sau cờ đang chờ rà soát FTO (Q5).
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-HEAL-006 (1 vs 8 luồng bit-identical), TC-GOLD-HEAL-001 (PSNR ≥ 24 dB, tỷ lệ patch dùng hơn 20 lần ≤ 5 %).
- **DoD:**
  - [x] Code/tài liệu + test xanh · [x] RTM + verification
- **Trạng thái:** Done (PR #651)

## T-M06-06 — Khớp nhiễu sau remove
- **Refs:** REQ-M06-08, AC-M06-07
- **Depends:** T-M06-05
- **Files (phạm vi được sửa):** `crates/literaw-retouch/src/heal/noise_match.rs`, `crates/literaw-retouch/tests/noise_match.rs`
- **Mô tả:** σ MAD Laplacian trên vành 8 px vs vùng lấp; nhiễu Gauss phụ thuộc tín hiệu seed blake3(op.id).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-GOLD-HEAL-003 (σ vùng lấp trong ±20 % σ vành trên nền nhiễu tổng hợp và seed tất định).
- **DoD:**
  - [x] Code/tài liệu + test xanh · [x] RTM + verification
- **Trạng thái:** Done (PR #653)

## T-M06-07 — Node N04R + HealPatchCache + chuỗi khóa ROI + ghép tile
- **Refs:** REQ-M06-02, REQ-M06-12, REQ-M06-13, AC-M06-02, AC-M06-03, AC-M06-10
- **Depends:** T-M06-01, T-M06-03, T-M06-06, T-M06-08, T-P02-23, T-P10-08, T-P11-11, T-P11-19
- **Files:** `crates/literaw-core/src/{nodes/n04r_heal.rs,graph/develop.rs,tiles/inverse_map.rs}`, `crates/literaw-core/tests/n04r_render.rs`
- **Mô tả:** Dùng registry N04R và helper khóa/dirty P02 đã merge, gắn engine vào executor dùng chung P11. Giữ LRU 256 MB/phiên, lấy ROI đủ kể cả nguồn xa, resize vá L0 cho settled. Neo O theo EXIF để chỉnh hình học N17 vẫn trúng cache.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-HEAL-002 (span tính vá, overlap bắc cầu, ROI cũ/mới), TC-UNIT-HEAL-002 (đặt chấm với EXIF/méo ≤ 0,5 px), TC-INT-HEAL-004 (tile parity ≤ 0,1).
- **DoD:**
  - [x] Code/tài liệu + test xanh · [x] RTM + verification
- **Trạng thái:** Done (PR #673)

## T-M06-08 — Engine API `HealEngine` dùng chung R02
- **Refs:** REQ-M06-18, AC-M06-13
- **Depends:** T-M06-02, T-M06-03, T-M06-05
- **Files (phạm vi được sửa):** `crates/literaw-retouch/src/heal/mod.rs`, `crates/literaw-retouch/tests/heal_engine_api.rs`
- **Mô tả:** Xuất `HealEngine` thuần (chọn nguồn, clone, Poisson, Remove cổ điển). R02 dùng lại thuật toán chọn nguồn/Poisson trên đầu vào N15 của R02.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-HEAL-007 (cùng ảnh ROI, alpha và nguồn cho ra byte giống đường M06).
- **DoD:**
  - [x] Code/tài liệu + test xanh · [x] RTM + verification
- **Trạng thái:** Done (PR #657)

## T-M06-09 — Hoãn sau 1.0 — Hồ sơ license inpaint và spike ONNX/DirectML
- **Refs:** REQ-M06-07, Q2, Q4, BLK-012
- **Depends:** T-M02-01, T-M02-09
- **Files:** `contracts/models.lock.m06.json` và hồ sơ `models/LICENSES/` tương ứng, nếu có CHG mở lại
- **Mô tả:** Hồ sơ YELLOW giữ ship=false và dev_only=true. Nếu có CHG mở lại, xác minh chuỗi license và đo op DirectML trước khi quyết định tích hợp.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust; human: Legal
- **Test trước:** Khi mở lại: TC-INT-INPT-002 (model gate, release loại hồ sơ dev-only).
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M06-10 — Hoãn sau 1.0 — Remove AI
- **Refs:** REQ-M06-07, AC-M06-17, Q2, Q3, Q4, BLK-012
- **Depends:** T-M06-06, T-M06-09, T-M02-10
- **Files (phạm vi được sửa):** `crates/literaw-retouch/src/heal/inpaint_ai.rs`, `crates/literaw-retouch/tests/inpaint_ai.rs`
- **Mô tả:** Nếu có CHG mở lại, đặc tả ROI, transform trung tính, cache, provider và parity theo DEC-033/DEC-066. Track B cần hồ sơ dữ liệu được Legal duyệt.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** Khi mở lại: TC-INT-INPT-001 (khả nghịch, đường nối và parity), TC-INT-INPT-002 (license, hạ cấp và cache).
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M06-11 — IPC heal_*, History, preview tạm và hủy tác vụ theo phiên
- **Refs:** REQ-M06-09, REQ-M06-10, REQ-M06-11, REQ-M06-15, REQ-M06-19, REQ-M06-20, AC-M06-01, AC-M06-08, AC-M06-09, AC-M06-14
- **Depends:** T-M06-07, T-M06-08, T-P13-11, T-M01-10, T-P11-20, T-F04-04
- **Files:** `crates/literaw-app/src/ipc/{heal,events,mod}.rs`, `crates/literaw-app/src/session/` (giao dịch và tác vụ Heal), `crates/literaw-app/{src/main.rs,build.rs,capabilities/**}`, `crates/literaw-app/tests/heal_ipc.rs`, `crates/literaw-app/src/ipc/version.rs`, `ui/src/lib/ipc/{client.ts,bootstrap.test.ts,bindings.ts}`, snapshot IPC của `tools/gen-contracts`
- **Mô tả:** Dùng EditSession, IPC F04, `dev://heal-state`, `heal_cancel`, History và cùng luồng autosave P13. Kiểm tra ACL và version contract, loại kết quả hết hiệu lực và log không tọa độ.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-HEAL-001 (History, auto→classic, từ chối ai), TC-INT-HEAL-003 (kết quả tạm, hủy ≤ 200 ms, bỏ kết quả cũ), TC-INT-HEAL-007 (mạng và log).
- **DoD:**
  - [x] Code/tài liệu + test xanh · [x] RTM + verification
- **Trạng thái:** Done (PR #693)

## T-M06-12 — UI Heal/Clone/Remove, handle, a11y và trước/sau
- **Refs:** REQ-M06-11, REQ-M06-19, REQ-M06-21, AC-M06-15, Q8
- **Depends:** T-M06-11, T-M06-13, T-U04-13
- **Files:** `ui/src/lib/panels/retouch/heal/`, `ui/src/lib/canvas/`, `ui/src/lib/shell/registry/shortcuts.default.json`, `ui/e2e/retouch/heal.spec.ts`
- **Mô tả:** H/C/R trong Retouch, handle dùng được bằng bàn phím và có nhãn; dùng `view.before_after` với `pre_retouch`, hiển thị trạng thái tác vụ/hủy. Giữ giao diện Remove cổ điển.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-HEAL-001 (vi/en, bàn phím, nguồn/đích, trước/sau, undo, tooltip).
- **DoD:**
  - [x] Code/tài liệu + test xanh · [x] RTM + verification
- **Trạng thái:** Done (PR #700)

## T-M06-13 — i18n + tooltip + Sổ hướng dẫn
- **Refs:** REQ-M06-21, §6
- **Depends:** T-M06-01
- **Files:** `locales/{vi,en}.json`, `docs/05-ux/user-guide/{vi,en}/{06-retouch-da,11-phim-tat}.md`, `ui/src/lib/i18n/keys.gen.ts` và catalog help sinh từ guide
- **Mô tả:** Thêm ToolKey v1 và History theo §6, tooltip ngắn ≤ 80 ký tự, anchor mục tương ứng trong hai ngôn ngữ.
- **Routing:** model=haiku · effort=low · agent=i18n-translator
- **Test trước:** i18n-check và kiểm tra anchor guide cho các key dùng ở TC-E2E-HEAL-001.
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Done (PR #641)

## T-M06-14 — Bộ đánh giá: lỗ tổng hợp + golden + protocol người
- **Refs:** REQ-M06-03, REQ-M06-05, REQ-M06-06, REQ-M06-08, REQ-M06-13, REQ-M06-14, REQ-M06-22, AC-M06-06, AC-M06-07, AC-M06-10, AC-M06-16
- **Depends:** T-M06-04, T-M06-06, T-M06-07, T-P12-11
- **Files:** `crates/literaw-testkit/tests/{fixtures/heal/,heal_golden.rs}`, `specs/features/SPEC-M06-heal-clone-remove/verification.md`
- **Mô tả:** Cảnh tổng hợp hoặc có license. Bộ 30 ảnh preview/export, tile 61 MP, Poisson vùng tối và Remove kết cấu/da/nhiễu. Ba retoucher chấm mù 60 ca theo AC-M06-16.
- **Routing:** model=haiku · effort=medium · agent=test-writer; human: QA + retoucher chấm
- **Test trước:** TC-GOLD-HEAL-001, TC-GOLD-HEAL-002, TC-GOLD-HEAL-003, TC-E2E-HEAL-002 (protocol người và biên bản chấm).
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Partial (PR #690): bộ đánh giá đã có; AC-M06-10 chưa đạt và chưa có retoucher chấm (verification.md §9).

## T-M06-15 — Benchmark Tier A/B/C và gate bật mặc định
- **Refs:** REQ-M06-22, AC-M06-09, AC-M06-16, §5
- **Depends:** T-M06-11, T-M06-12, T-M06-14
- **Files (phạm vi được sửa):** `crates/literaw-retouch/benches/**`, `specs/features/SPEC-M06-heal-clone-remove/verification.md`
- **Mô tả:** Đo §5 trên máy BLK-007. PO + Imaging Lead chỉ duyệt bật mặc định khi có FTO bằng văn bản, đạt golden, chấm mù và hiệu năng. Ghi số đo vào verification.md.
- **Routing:** model=human · effort=medium · agent=human: PO + Imaging Lead; Sonnet chạy harness
- **Test trước:** TC-PERF-HEAL-001, TC-PERF-HEAL-002, TC-PERF-HEAL-003, TC-PERF-HEAL-004, TC-PERF-HEAL-005.
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Partial (PR #746): đã chạy harness TC-PERF-HEAL-001…005 trên WSL và Windows RTX 5070 Ti (hai mục Tier A chưa đạt); chờ số đo BLK-007, FTO bằng văn bản, AC-M06-10, chấm mù và duyệt của PO + Imaging Lead (verification.md §12).

## T-M06-16 — Chạy danh sách heal/clone đã lưu qua N04R
- **Refs:** [CHG-0095](../../changes/CHG-0095-v1-executor-full-chain/proposal.md), REQ-M06-02, REQ-M06-12, REQ-M06-13, contracts/heal_types.rs
- **Depends:** T-M01-17, T-M06-07, T-M06-08, T-M06-11
- **Files:** `crates/literaw-core/src/{graph/develop.rs,nodes/n04r_heal.rs,tiles/inverse_map.rs}`, `crates/literaw-app/src/session/open.rs`, `crates/literaw-app/src/export/develop.rs`, `crates/literaw-gpu/src/develop.rs`, `crates/literaw-core/tests/develop_chain.rs`, `crates/literaw-app/tests/{open_image_ipc,export_job}.rs`
- **Mô tả:** Đưa node và cache vá mà T-M06-07 đã gắn sau N04N vào hai entry point thật. Resolve ops sidecar theo đúng thứ tự và vùng O→S, cấp OpSourceRegion cho tile planner kể cả phụ thuộc chồng lấp bắc cầu. Dùng chung khóa đầu vào và vá ở L0/preview theo hợp đồng M06. Giữ gate CHG-0076 với Remove classic và trạng thái engine_unavailable khi bị khóa; giữ Remove AI sau 1.0.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-HEAL-002, TC-INT-HEAL-004 và TC-INT-PIPE-010 qua executor preview + export. Kiểm clone nguồn bên kia biên tile, Heal Poisson, hai op chồng lấp và đổi crop/WB sau khi lưu. So vùng vá của preview với export từ sidecar. Với Remove classic, chạy cùng phép so trong cấu hình kiểm thử cho phép và kiểm hành vi báo engine không khả dụng trong cấu hình mặc định.
- **DoD:** Các test đỏ trước khi nối và xanh sau khi nối. Đạt mục Nghiệm thu chung của CHG-0095, fmt/clippy/test xanh và ghi kết quả thực đo vào verification.
- **Trạng thái:** Done (PR #680)
