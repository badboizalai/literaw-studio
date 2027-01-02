---
id: TASKS-L03
spec: SPEC-L03
status: Active
---
# Tasks — SPEC-L03 (Hiệu ứng N16)

Routing SDD §7.2. **DoD chung:** viết test có TC-ID trước, chạy test liên quan, fmt/clippy và UI check theo phạm vi; WGSL qua naga; cập nhật verification/RTM; golden mới cần Imaging duyệt riêng. **T-L03-09 và T-L03-10 hoãn sau v1**, giữ ID và trạng thái Todo để truy vết. Các task v1 không phụ thuộc hai task này.

```mermaid
flowchart LR
  T01[01 Delta P02/L01] --> T02[02 CPU tham chiếu]
  T02 --> T03[03 Tọa độ] & T04[04 Grain] & T05[05 Vignette]
  T03 & T04 & T05 --> T06[06 Nối N16]
  T06 --> T07[07 Pass ánh sáng]
  T07 --> T11[11 Panel]
  T07 & T11 --> T08[08 Golden và perf]
  T08 & T11 --> T12[12 Duyệt và verification]
```

## T-L03-01 — CHG liên spec P02/L01 và tham số N16 v1
- **Refs:** REQ-L03-03, REQ-L03-21, AC-L03-12, contracts/schema-extension.md, contracts/effects_types.rs
- **Depends:** T-P02-02, T-P02-03, T-P02-08, T-P02-24, T-P13-02
- **Files:** `specs/changes/<CHG mới>/proposal.md`; sau khi có CHG được duyệt: `crates/literaw-core/src/params/mod.rs`, `crates/literaw-core/tests/effects_schema.rs`, `crates/literaw-io/tests/{sidecar_load,sidecar_snapshot}.rs`, `crates/literaw-preset/src/rules.rs`, P02 `contracts/{params.schema.json,params.d.ts,path-to-node.md}`, L01 `contracts/amount-rules.md`, `locales/{vi,en}.json` và artifact i18n/guide sinh tương ứng.
- **Mô tả:** Soạn delta cho ba lá v1, metadata, ảnh hưởng hình học, đăng ký prep global và phân lớp preset. Sau khi CHG được duyệt, cập nhật các lá và key vi/en tương ứng, dùng sparse/default P13. Phần nối runtime ở T-L03-03/06/07.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-FX-011 — schema/catalog đúng kiểu, range và neutral; preset bỏ seed; round-trip sidecar/snapshot cũ và trường lạ; tham số lỗi trả JSON Pointer.
- **DoD:** CHG được duyệt trước khi sửa hợp đồng P02/L01, artifact sinh sạch và không bump version tương thích.
- **Trạng thái:** Done (PR #664)

## T-L03-02 — CPU tham chiếu và bất biến toán v1
- **Refs:** REQ-L03-01, REQ-L03-02, REQ-L03-04…REQ-L03-12, REQ-L03-24, contracts/effects-math.md
- **Depends:** T-L03-01, T-P06-02
- **Files:** `crates/literaw-core/src/nodes/effects/cpu_ref.rs`, `crates/literaw-core/src/nodes/{mod.rs,effects/mod.rs}`, `crates/literaw-core/tests/n16_invariants.rs`
- **Mô tả:** Hiện thực bốn hiệu ứng CPU theo hợp đồng, dùng Π/Ψ P06 và so với fixture tổng hợp. Giữ hằng Q1 và ngưỡng halation Q7.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-FX-001, TC-UNIT-FX-002, TC-UNIT-FX-004, TC-UNIT-FX-006, TC-UNIT-FX-007, TC-UNIT-FX-008 — neutral, NaN/HDR, σ/tương quan/seed, năng lượng bloom và hỗ trợ halation.
- **DoD:** CPU tham chiếu đạt bất biến trên fixture, gồm giữ bit khi neutral và hỗ trợ hữu hạn của halation.
- **Trạng thái:** Done (PR #682)

## T-L03-03 — `ViewCoordMap` và dirty N16 theo hình học đã resolve
- **Refs:** REQ-L03-03, AC-L03-02, contracts/schema-extension.md
- **Depends:** T-L03-02, T-P10-08, T-P02-08
- **Files:** `crates/literaw-core/src/nodes/effects/{coords.rs,mod.rs}`, `crates/literaw-core/src/graph/{path_map.rs,develop.rs}`, `crates/literaw-core/tests/n16_coords.rs`
- **Mô tả:** Dựng lưới S → V trước resize với `GeomMap::source_to_view`; key theo hình học hiệu lực và đường CPU chính xác khi cần. Áp quy tắc dirty N16 của CHG P02 khi N16 dùng tọa độ hoặc kích thước V.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-FX-003 — so lưới với bản đồ chính xác, tile dùng gốc toàn ảnh, đổi crop/distortion invalidates N16, lens.ca không đổi lưới.
- **DoD:** Sai số trong ngân sách AC-L03-02, tham số hình học vẫn ánh xạ chính đến N17, lưới có key và đường xử lý điểm bất hợp lệ.
- **Trạng thái:** Done (PR #684)

## T-L03-04 — WGSL grain: `pcg3d`, value noise và footprint
- **Refs:** REQ-L03-04…REQ-L03-08, REQ-L03-22, AC-L03-03, AC-L03-04
- **Depends:** T-L03-02
- **Files:** `crates/literaw-gpu/shaders/effects/grain.wgsl`, `crates/literaw-gpu/tests/n16_grain.rs`, `crates/literaw-testkit/tests/effects_golden.rs`
- **Mô tả:** Hash wrapping, nội suy quintic, chuẩn hóa hạt và κ; seed từ ảnh hoặc giá trị đã lưu. Dùng tọa độ V ở L0.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-FX-005, TC-GOLD-FX-002 — parity hash/pixel, σ và phổ ở preview, export 50 % và tham chiếu L0.
- **DoD:** GPU so CPU ≤ 1 LSB 16-bit, giữ cổng σ/phổ khi nối qua N17.
- **Trạng thái:** Done (PR #688)

## T-L03-05 — WGSL vignette exposure và giữ highlight
- **Refs:** REQ-L03-09, REQ-L03-10, AC-L03-02
- **Depends:** T-L03-02, T-L03-03
- **Files:** `crates/literaw-gpu/shaders/effects/vignette.wgsl`, `crates/literaw-gpu/tests/n16_vignette.rs`, `crates/literaw-testkit/tests/effects_golden.rs`
- **Mô tả:** Siêu-ellipse trong V, smootherstep, exposure gain và highlight protection.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-GOLD-FX-001 — crop lệch tâm, xoay, distortion, roundness và giữ highlight.
- **DoD:** Golden đúng hình học và highlight. Mốc hiệu năng kiểm ở T-L03-08.
- **Trạng thái:** Done (PR #695)

## T-L03-06 — Nối N16 vào executor chung và kiểm tile
- **Refs:** REQ-L03-01…REQ-L03-03, REQ-L03-19, REQ-L03-22, AC-L03-01, AC-L03-10
- **Depends:** T-L03-03, T-L03-04, T-L03-05, T-P11-19, T-P11-21
- **Files:** `crates/literaw-core/src/nodes/effects/mod.rs`, `crates/literaw-core/src/graph/develop.rs`, `crates/literaw-gpu/src/{develop.rs,nodes/effects.rs,nodes/mod.rs}`, `crates/literaw-gpu/shaders/effects/apply.wgsl`, `crates/literaw-core/tests/develop_chain.rs`, `crates/literaw-gpu/tests/n16_layout.rs`
- **Mô tả:** Gọi điều phối N16 trên đường preview/export dùng chung. Truyền view footprint và kích thước resize đích trước khi render. Dùng một kernel áp hiệu ứng, bỏ qua allocation khi neutral. Giữ cache output per-pixel theo registry.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-FX-002 — executor CPU/GPU thật chạy N16, đường tile/resize và neutral; đối chiếu layout `EffectsUniform` Rust/WGSL bằng naga.
- **DoD:** Neutral trùng bit, tile so full-frame đạt ≤ 0,1 cho grain/vignette, nghiệm thu parity theo fixture hai hiệu ứng này. Bỏ qua chẩn đoán `WARN_N16_EFFECTS` ở đường đã được nối khi hoàn tất T-L03-07.
- **Trạng thái:** Done (PR #710)

## T-L03-07 — Glow/Orton và halation: pass toàn cục L3
- **Refs:** REQ-L03-11, REQ-L03-12, REQ-L03-24, AC-L03-05, AC-L03-06
- **Depends:** T-L03-06, T-P11-12, T-P11-19
- **Files:** `crates/literaw-core/src/nodes/effects/{global.rs,mod.rs}`, `crates/literaw-core/src/{tiles/global.rs,graph/registry.rs,graph/develop.rs}`, `crates/literaw-gpu/shaders/effects/{apply,pyramid,halation}.wgsl`, `crates/literaw-gpu/src/{develop.rs,nodes/effects.rs}`, `crates/literaw-core/tests/{global_passes,develop_chain}.rs`, `crates/literaw-testkit/tests/effects_golden.rs`
- **Mô tả:** Đăng ký prep N16 và mở rộng `GlobalPasses` nhận đúng N15 L3, theo CHG P02. Tạo field glow/halation dùng chung khi bật, giữ `fx-light` đến khi đạt gate. Tính glow/halation từ x0 và upsample có tọa độ toàn khung.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-GOLD-FX-003, TC-GOLD-FX-004, TC-INT-FX-002 — glow/Orton HDR, halation dưới ngưỡng/vùng hỗ trợ, hit qua ROI và miss khi đổi chỉnh upstream hoặc V ảnh hưởng σ.
- **DoD:** Cùng field cho preview/export; giữ ngưỡng halo và màu AC-L03-05/06; N16 thật đi qua executor chung.
- **Trạng thái:** Done (PR #723)

## T-L03-08 — Golden đủ bốn hiệu ứng và đo hiệu năng
- **Refs:** REQ-L03-19, REQ-L03-20, AC-L03-10, AC-L03-11
- **Depends:** T-L03-07, T-L03-11, T-P12-11
- **Files:** `crates/literaw-testkit/tests/effects_golden.rs`, `testdata/golden/effects/manifest.json`, `crates/literaw-gpu/{benches/n16.rs,Cargo.toml}`, `ui/e2e/effects/perf.spec.ts`, `specs/features/SPEC-L03-effects/verification.md`
- **Mô tả:** G1–G8 × 12 cấu hình v1, ba adapter, tile 512²/1024² và full-frame. Đo GPU/VRAM và slider p95 Windows theo tier.
- **Routing:** model=haiku · effort=medium · agent=test-writer (Imaging duyệt golden)
- **Test trước:** TC-GOLD-FX-007, TC-PERF-FX-001, TC-PERF-FX-002 — kiểm ΔE00/SSIM, thống kê GPU và đường tương tác app.
- **DoD:** Báo đúng kết quả và cấu hình máy, không đánh dấu đạt nếu chưa đo, golden cần PR riêng.
- **Trạng thái:** Partial (PR #780) — Có bộ đo; g7/orton chưa đạt; còn đối chiếu ba adapter, đo Windows và PR golden riêng.

## T-L03-09 — Thư viện texture leak thủ tục
- **Phạm vi:** Hoãn sau v1. Chỉ lập lại kế hoạch khi FR-115 được xếp lịch.
- **Refs:** REQ-L03-16, AC-L03-08, contracts/leak-generators.md
- **Depends:** T-L03-01
- **Files:** Dự kiến hậu v1: `crates/literaw-io/src/fx_texture/{mod,builtin}.rs`, `crates/literaw-io/tests/leak_textures.rs`.
- **Mô tả:** Duy trì phương án texture thủ tục DEC-093. Chốt số texture được duyệt và schema riêng khi trở lại phạm vi.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-FX-009 — sinh tất định và xác minh hash texture.
- **DoD:** Ít nhất 10 texture được duyệt thẩm mỹ sau khi phạm vi FR-115 được duyệt lại.
- **Trạng thái:** Todo

## T-L03-10 — Áp light leak và nhập texture cục bộ
- **Phạm vi:** Hoãn sau v1. IPC, schema và xác nhận license của texture nhúng phải qua CHG mới.
- **Refs:** REQ-L03-15, REQ-L03-17, REQ-L03-18, AC-L03-08, AC-L03-09, spec §9 Q6
- **Depends:** T-L03-09, T-L03-06
- **Files:** Dự kiến hậu v1: `crates/literaw-io/src/fx_texture/user.rs`, `crates/literaw-app/src/ipc/`, `crates/literaw-core/src/nodes/effects/leak.rs`, `crates/literaw-io/tests/leak_textures.rs`, `crates/literaw-testkit/tests/effects_golden.rs`.
- **Mô tả:** Screen/Add, kiểm giới hạn PNG/JPG, xử lý texture thiếu. Chốt typed IPC và mã lỗi theo F04 khi quay lại phạm vi.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-FX-010, TC-INT-FX-001, TC-GOLD-FX-006 — blend, thiếu texture, giới hạn tệp và lỗi giải mã.
- **DoD:** Đạt kiểm chứng FR-115 và điều kiện license trong CHG hậu v1.
- **Trạng thái:** Todo

## T-L03-11 — Panel Hiệu ứng v1, help và guide
- **Refs:** REQ-L03-23, AC-L03-13, spec §6
- **Depends:** T-L03-07, T-F05-12, T-U03-03, T-U03-05, T-U04-13, T-P11-20
- **Files:** `ui/src/lib/develop/panels/{EffectsPanel.svelte,register.ts}`, `ui/src/lib/develop/catalog/manifest.develop.json`, `locales/{vi,en}.json`, `docs/05-ux/user-guide/{vi,en}/08-hieu-ung-anh-sang-film.md`, `ui/e2e/effects/effects.spec.ts`, `ui/src/lib/develop/panels/__tests__/effects.test.ts` và artifact i18n/guide sinh.
- **Mô tả:** Gắn bốn nhóm từ catalog P02, reset và History theo control U03. Dùng key sẵn có/các key của T-L03-01; thêm nhãn mode ở `common.effects.glow_mode`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-FX-002, TC-UNIT-FX-012 — lá i18n đúng loại, reset, phím, label, đổi ngôn ngữ và anchor guide trên phiên ảnh thật.
- **DoD:** i18n và axe đạt, NVDA đọc được trên Windows, guide vi/en khớp và panel có đường đi từ canvas.
- **Trạng thái:** Done (PR #768)

## T-L03-12 — Duyệt thẩm mỹ và verification
- **Refs:** spec §9 Q1, Q3, Q7, AC-L03-02…AC-L03-06, AC-L03-10, AC-L03-11
- **Depends:** T-L03-08, T-L03-11
- **Files:** `specs/features/SPEC-L03-effects/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Imaging và Trend Curator kiểm hạt, thứ tự lớp và halation trên golden/ảnh phim CC0. UX xác nhận trên ca ảnh thật. Ghi bằng chứng và mở CHG nếu phải đổi chuẩn đã duyệt.
- **Routing:** model=human · effort=medium · agent=reviewer (Imaging Lead, Trend Curator, UX)
- **Test trước:** Duyệt TC-GOLD-FX-001…004 và TC-GOLD-FX-007, gồm ảnh đèn đêm và gradient HDR; đối chiếu TC-PERF-FX-001/002 đủ tier.
- **DoD:** Verification có bằng chứng, chữ ký và khoảng trống được ghi rõ; mở `fx-light` theo gate của plan.
- **Trạng thái:** Todo

## T-L03-13 — Nghiệm thu bốn hiệu ứng v1 trên ảnh qua preview và export
- **Refs:** [CHG-0095](../../changes/CHG-0095-v1-executor-full-chain/proposal.md), REQ-L03-19, REQ-L03-22, contracts/effects-math.md, contracts/effects_types.rs
- **Depends:** T-P10-21, T-P08-17, T-R05-12, T-P04-22, T-P09-16, T-L03-01, T-L03-06, T-L03-07, T-L03-08, T-L03-11
- **Files:** `crates/literaw-core/src/graph/develop.rs`, `crates/literaw-app/src/session/open.rs`, `crates/literaw-app/src/export/develop.rs`, `crates/literaw-gpu/src/develop.rs`, `crates/literaw-core/tests/develop_chain.rs`, `crates/literaw-app/tests/{open_image_ipc,export_job}.rs`
- **Mô tả:** Dùng N16 và pass prep đã có từ T-L03-06/07, nối dữ liệu snapshot/sidecar vào entry point của cả hai đường. Giữ ViewCoordMap trước resize N17, gốc toàn ảnh, seed và footprint hạt theo đích, prep L3 dùng chung cho glow/Orton/halation. Bỏ chặn effects ở export khi đủ bốn hiệu ứng v1; light leak theo phạm vi riêng của L03.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-FX-002, TC-GOLD-FX-007 và TC-INT-PIPE-010 qua executor preview + export. Grain, vignette, glow (bloom/Orton) và halation riêng và ghép, crop lệch tâm và resize khác nhau, HDR và đèn đêm. Kiểm khác trung tính, xác định theo seed, parity thống kê/phổ hạt, ΔE00/SSIM và tile theo đúng L03 ở cả hai đường, đọc lại sidecar. Thêm một ảnh có hiệu ứng và các chỉnh sửa upstream đã nối để kiểm thứ tự đầy đủ của graph.
- **DoD:** Các test đỏ trước khi nối và xanh sau khi nối. Đạt mục Nghiệm thu chung của CHG-0095, fmt/clippy/test xanh và ghi kết quả thực đo vào verification.
- **Trạng thái:** Todo
