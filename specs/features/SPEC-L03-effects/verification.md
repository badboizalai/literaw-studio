---
id: VER-L03
spec: SPEC-L03
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-L03 (Hiệu ứng N16)

CHG-0092 duyệt thiết kế. Trên main tại thời điểm duyệt, registry có N16 và params P02 đã có bốn nhóm, còn executor Develop đang chuyền thẳng ở N16. Bảng này chờ test triển khai, golden và đo GPU; trạng thái duyệt spec không xác nhận tính năng đã chạy.

## 1. Ma trận AC

| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-L03-01 | REQ-L03-01, REQ-L03-02 | TC-UNIT-FX-001, TC-UNIT-FX-002 | Một phần | `crates/literaw-core/tests/n16_invariants.rs`: cả hai TC Pass trên CPU tham chiếu; `crates/literaw-core/tests/develop_chain.rs` (TC-INT-FX-002): amount = 0 trùng bit qua executor chung, kể cả khi radius, threshold và mode khác mặc định với `fx-light` bật |
| AC-L03-02 | REQ-L03-03, 09, 10 | TC-UNIT-FX-003, TC-GOLD-FX-001 | Một phần | `crates/literaw-core/tests/n16_coords.rs`: TC-UNIT-FX-003 Pass (lưới, tile, khóa, dirty, `lens.ca`); executor Develop dùng lưới này từ T-L03-06; TC-GOLD-FX-001 Pass: `crates/literaw-testkit/tests/effects_golden.rs` (hình học và highlight, CPU tham chiếu; HDR sai gain tối đa 2,03e-6) và `crates/literaw-gpu/tests/n16_vignette.rs` (WGSL so CPU trên llvmpipe, sai tối đa 5,58e-7); executor gọi shader từ T-L03-06, chưa đo GPU thật |
| AC-L03-03 | REQ-L03-04…07 | TC-UNIT-FX-004, TC-UNIT-FX-005, TC-UNIT-FX-006, TC-GOLD-FX-002 | Một phần | `crates/literaw-core/tests/n16_invariants.rs`: TC-UNIT-FX-004, TC-UNIT-FX-006 Pass trên CPU; `crates/literaw-gpu/tests/n16_grain.rs`: TC-UNIT-FX-005 Pass trên llvmpipe (hash trùng bit, lặp ba lần trùng bit, GPU so CPU ≤ 1 LSB 16-bit); TC-GOLD-FX-002 Pass. Executor gọi grain từ T-L03-06. Chưa đối chiếu adapter phần cứng |
| AC-L03-04 | REQ-L03-08, 22 | TC-GOLD-FX-002 | Một phần | `crates/literaw-testkit/tests/effects_golden.rs`: Pass trên CPU cho toàn khung 45,44 MP theo [CHG-0101](../../changes/CHG-0101-l03-grain-footprint/proposal.md): σ preview L2 0,00%, σ export 50% −2,62%, phổ preview 0,00 dB mỗi dải. `crates/literaw-gpu/tests/n16_grain.rs`: WGSL trên llvmpipe qua N17 CPU, vùng nội ảnh 1024², Pass với σ 0,00% / −2,63%, phổ 0,00 dB. `crates/literaw-core/tests/develop_chain.rs` (TC-INT-FX-002) xác nhận footprint theo resize đích đi qua executor; chưa đo σ/phổ qua executor và GPU Tier B. |
| AC-L03-05 | REQ-L03-11, 24 | TC-GOLD-FX-003, TC-UNIT-FX-007 | Một phần | `crates/literaw-core/tests/n16_invariants.rs`: TC-UNIT-FX-007 Pass trên CPU. TC-GOLD-FX-003 Pass trên fixture tổng hợp đèn đêm, HDR và gradient trong `crates/literaw-testkit/tests/effects_golden.rs`: CPU và llvmpipe giữ sai số năng lượng bloom < 0,001%, đuôi ngoài 3σ = 0,796%, Orton giữ highlight. Gradient 16-bit đơn điệu, sai phân bậc hai tối đa 3 mã (Bloom) và 4 mã (Orton). Chờ duyệt golden thẩm mỹ T-L03-12 |
| AC-L03-06 | REQ-L03-12 | TC-UNIT-FX-008, TC-GOLD-FX-004 | Một phần | `crates/literaw-core/tests/n16_invariants.rs`: TC-UNIT-FX-008 Pass trên CPU. TC-GOLD-FX-004 Pass trong `crates/literaw-testkit/tests/effects_golden.rs`: hue Lab 53,77° trên CPU và llvmpipe, trùng bit ngoài hỗ trợ và trên ảnh dưới ngưỡng. Chờ duyệt golden thẩm mỹ T-L03-12 |
| AC-L03-07 | REQ-L03-13, 14 | TC-GOLD-FX-005, TC-E2E-FX-001 | Hoãn sau v1 | |
| AC-L03-08 | REQ-L03-15, 16, 18 | TC-UNIT-FX-009, TC-UNIT-FX-010, TC-GOLD-FX-006 | Hoãn sau v1 | |
| AC-L03-09 | REQ-L03-17 | TC-INT-FX-001 | Hoãn sau v1 | |
| AC-L03-10 | REQ-L03-19 | TC-GOLD-FX-007, TC-INT-FX-002 | Một phần | TC-INT-FX-002 Pass cho grain/vignette trên llvmpipe: `crates/literaw-core/tests/develop_chain.rs` (crop xoay 3°, resize 50%): GPU so CPU ΔE00 p95 0,0000, max 0,9245; tile 128² so full ΔE00 max 0,0000; preview so export SSIM ≥ 0,99995. `crates/literaw-gpu/tests/n16_layout.rs`: layout uniform Rust/WGSL khớp. T-L03-07: TC-INT-FX-002 Pass cho Bloom, Orton, halation và tổ hợp bốn hiệu ứng trên fixture 512 × 256. GPU llvmpipe so CPU ΔE00 mean ≤ 0,0122, p95 = 0,0000; tile 128² so full ΔE00 p99 = 0,0000; preview so export SSIM ≥ 0,999895. `crates/literaw-core/tests/global_passes.rs` kiểm tra cache hit khi đổi ROI, level, quality và miss khi đổi đầu vào N15 L3 hoặc D_V. T-L03-08 bổ sung ma trận 96 ca tổng hợp, kiểm qua executor Develop và TileExporter với tile 512², 1024² và một tile toàn khung. Nguồn là camera tổng hợp (GPU chỉ nhận nguồn Raw). Trên llvmpipe (2 mục adapter), G1–G6 và G8 đạt mọi ngưỡng; **Fail: g7/orton** (nền xám phẳng) GPU so CPU ΔE00 mean = p95 = 0,2227 > 0,1, tile/full max 0, SSIM 1,0. Ca này nằm ở `matrix::parity_g7` (ignore, chạy bằng `-- --ignored`), ngưỡng không đổi. Còn xử lý g7/orton, đối chiếu trên ba adapter phần cứng và duyệt golden; rollout app chờ T-L03-12/13 |
| AC-L03-11 | REQ-L03-20 | TC-PERF-FX-001, TC-PERF-FX-002 | Chưa đo Windows | TC-PERF-FX-001 tại `crates/literaw-gpu/benches/n16.rs` dùng timestamp GPU, đo prep L3 và áp N16, ghi VRAM tăng theo báo cáo allocator wgpu. TC-PERF-FX-002 tại `ui/e2e/effects/perf.spec.ts` đo pointer → lệnh vẽ preview đúng phiên bản qua IPC thật, kiểm preview có thay đổi. Playwright nhận diện bốn ca và bỏ qua cả bốn khi thiếu WebView2. Mốc vẽ WebGL là thời điểm gửi lệnh, chưa có đo compositor Windows. Đo thử phần mềm (llvmpipe, tier C, tải máy cao, không phải ngưỡng Tier B): p95 grain 71,9 ms, vignette 8,2 ms, halation 125 ms, bloom 206 ms, cả bốn 280 ms. VRAM cấp thêm: 24 MB ở L2, 401–417 MB ở L0 24 MP (gồm texture đầu ra toàn khung), vượt mức 64 MB; cổng VRAM của bench sẽ Fail trên Tier B nếu cách tính này giữ nguyên. |
| AC-L03-12 | REQ-L03-21 | TC-UNIT-FX-011 | Pass | `effects_schema.rs`, `sidecar_load.rs`, `sidecar_snapshot.rs`, test trong `literaw-preset/src/rules.rs` (CHG-0096, CHG-0097) |
| AC-L03-13 | REQ-L03-23 | TC-E2E-FX-002, TC-UNIT-FX-012 | Một phần | TC-UNIT-FX-012 Pass (2 ca) tại `ui/src/lib/develop/panels/__tests__/effects.test.ts`: catalog RAW/RGB, bốn nhóm và 14 control theo cấp độ, tool-leaf vi/en, anchor, axe trong jsdom, chỉnh phím và reset qua ParamStore/History. Smoke test Chromium qua đường Library → Develop với IPC mô phỏng đạt bàn phím, reset, guide vi/en, bố cục +40% tại thanh bên 240 px và axe (0 lỗi serious/critical). TC-E2E-FX-002 tại `ui/e2e/effects/effects.spec.ts` được Playwright nhận diện. Còn chạy với ảnh đã giải mã trên Windows/WebView2 để kiểm tooltip, guide, bố cục +40% và axe trên trình duyệt; NVDA cần kiểm tra thủ công. |

## 2. Ngân sách

| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Grain / vignette fit-screen | ≤ 2 / 1 ms | | | |
| Halation (pass + áp) | ≤ 4 ms | | | |
| Glow L0 24 MP | ≤ 12 ms | | | |
| N16 đủ bốn ở L0 24 MP | ≤ 20 ms | | | |
| Slider p95 (A/B/C) | ≤ 16/33/60 ms | | | |
| VRAM thêm | ≤ 64 MB | | | |
| GPU vs CPU (ΔE00) | mean ≤ 0,1, p95 ≤ 0,5 | | | |
| Tile vs full (ΔE00) | max ≤ 0,1 (cục bộ), p99 ≤ 0,3 (toàn cục) | | | |
| Preview vs export | SSIM ≥ 0,98; σ grain ±10 %, phổ ≤ 1,5 dB | | | |

## 3. Golden

- TC-GOLD-FX-007 dùng ảnh tổng hợp đại diện G1–G8, 12 cấu hình riêng và phối hợp, gồm Orton HDR và halation đèn đêm. Bộ này kiểm hồi quy kỹ thuật trên ảnh tổng hợp; cần bộ ảnh QA và duyệt thẩm mỹ riêng.
- Tạo dữ liệu ứng viên bằng `cargo test -p literaw-testkit --test effects_golden matrix::write_candidate_effects_manifest -- --exact --ignored`, xuất vào `target/effects-manifest.json`. So baseline đã duyệt bằng `cargo test -p literaw-testkit --test effects_golden matrix::cpu_matches_the_effects_golden_matrix -- --exact --ignored`. Manifest chuẩn `testdata/golden/effects/manifest.json` chờ PR riêng và duyệt Imaging/Trend Curator ở T-L03-12.

## 4. i18n / Tooltip / Guide / A11y

- [ ] Panel v1 có tool-leaf vi/en, tooltip 4 trường và guide `08-hieu-ung-anh-sang-film#hieu-ung`.
- [ ] T-L03-11 xác minh bàn phím, reset và NVDA trên đường app.

## 5. Hiến chương

- [ ] T-L03-08/12 cung cấp bằng chứng hiệu năng, màu và test-first; T-L03-11 cung cấp i18n, tooltip và a11y.

## 6. Vấn đề tồn đọng & ngoại lệ

- T-L03-01 đã xong theo CHG-0096/0097; quy tắc dirty/global N16 chỉ mới ghi trong hợp đồng, nối runtime ở T-L03-03/07.
- T-L03-02 mới có CPU tham chiếu (`nodes/effects/cpu_ref.rs`), nhận tọa độ V qua hàm của người gọi; executor Develop gọi từ T-L03-06.
- T-L03-03: executor dùng `ViewCoordMap` từ T-L03-06; `first_dirty_with_effects` mới có test. Nút NaN trong lưới đánh dấu ô phải dùng bản đồ chính xác; lưới có NaN không nạp lên GPU mà chuyển cả khung sang CPU.
- T-L03-06 nối grain/vignette vào executor chung (preview CPU/GPU và nguồn tile). App vẫn từ chối xuất ảnh có hiệu ứng đến T-L03-13; khi mở, `export/develop.rs` phải truyền cho `with_geometry` bản đồ sau resize, hiện đang truyền bản đồ trước resize. Glow/halation vẫn cảnh báo `WARN_N16_EFFECTS`.
- T-L03-07 đã nối pass toàn cục L3 nhận đầu ra N15 L3 cho glow/Orton và halation trên đường CPU, GPU llvmpipe và nguồn tile, giữ cờ `fx-light` mặc định tắt theo kế hoạch rollout (khi bật sẽ không phát cảnh báo `WARN_N16_EFFECTS`). Kết quả golden đủ bộ, thời gian trên Windows/GPU phần cứng và duyệt thẩm mỹ Q1/Q3/Q7 chờ T-L03-08 và T-L03-12; rollout trên luồng app chờ T-L03-13.
- FR-114/115 và các AC tương ứng hoãn sau v1 theo CHG-0092.

## 7. Ký duyệt

QA: ___  Tech Lead: ___  Imaging Lead: ___  PM: ___
