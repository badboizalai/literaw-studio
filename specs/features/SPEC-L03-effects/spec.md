---
id: SPEC-L03
title: "Hiệu ứng N16 v1 — hạt phim, tối góc sau crop, glow/bloom (gồm Orton), halation"
status: Approved
version: 0.2
owner: Imaging Lead (A/R — toán hiệu ứng, golden) · Tech Lead (C — GPU/pipeline) · UX (C — control) · Trend Curator (C — giá trị mặc định theo look phim) · QA (C)
refs:
  fr: [FR-110, FR-111, FR-112, FR-113, FR-114, FR-115]
  us: [US-072, US-073, US-074, US-075]
  nfr: [NFR-004, NFR-018, NFR-034, NFR-038, NFR-039, NFR-056, NFR-057, NFR-058]
  br: [BR-007, BR-034]
  imp: [IMP-GPU-013, IMP-I18N-007]
  adr: []
  dec: [DEC-007, DEC-010, DEC-011, DEC-019, DEC-023, DEC-045, DEC-046, DEC-093, DEC-154]
  risk: [RISK-009]
  depends: [SPEC-P01, SPEC-P02, SPEC-P04, SPEC-P05, SPEC-P06, SPEC-P10, SPEC-P11, SPEC-P13, SPEC-L01, SPEC-F04, SPEC-F05, SPEC-U03, SPEC-U04]
  consumers: [SPEC-L01, SPEC-L02, SPEC-L04, SPEC-P12]
---
# SPEC-L03 — Hiệu ứng N16 v1

> Concept Clarity §6 xếp grain, vignette, glow và halation vào nhóm Must. Màu làm việc theo DEC-019 và SPEC-P04. N16 giữ vị trí giữa N15 và N17 (SPEC-P02, DEC-093); N17 thực hiện resize khi xuất (DEC-046). SPEC-P10 cung cấp `GeomMap`, SPEC-P11 quy định pass toàn cục 1/8 và SPEC-P06 cung cấp không gian đường cong cùng hàm độ sáng cảm nhận.
>
> Clean-room theo Hiến chương 8–9. Công thức dựa trên lọc Gaussian, noise đa octave và hàm băm số nguyên công bố trong Jarzynski & Olano 2020 (*Hash Functions for GPU Rendering*).

## 1. Bối cảnh & mục tiêu

Hạt phim và vignette tạo look phim, còn bloom và halation tạo quầng sáng quanh vùng sáng. V1 áp các hiệu ứng trên dữ liệu scene-referred, giữ đầu ra tất định, giữ thống kê grain giữa preview và export, và bỏ qua từng hiệu ứng có amount bằng 0.

## 2. Phạm vi

- **Trong phạm vi v1:** grain đơn sắc theo độ sáng với seed tất định; vignette kiểu exposure bám khung crop và giữ highlight; bloom/Orton; halation đỏ cam. Thứ tự **glow → halation → vignette → grain** là phần hoạt động của thứ tự DEC-093. Bao gồm CPU tham chiếu, WGSL, golden, đo hiệu năng và panel Hiệu ứng vi/en.
- **Ngoài phạm vi (hoãn sau v1):** light rays và tay nắm điểm nguồn (FR-114); light leak thủ tục, nhập texture PNG/JPG, IPC texture và đóng gói texture (FR-115); grain màu hoặc gắn film simulation, control seed/reseed, vignette paint, và chỉnh ngưỡng halation. Các mục FR-114/115 vẫn có truy vết ở bảng hoãn cuối §3.
- **Ngoài phạm vi L03:** soft focus (FR-117) và lens blur theo depth (FR-116) thuộc spec riêng. Quang sai giả, date stamp, khung/viền, hiệu ứng cục bộ theo mask và tải texture từ mạng cũng nằm ngoài L03 v1.

## 3. Yêu cầu (EARS)

| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-L03-01 | Ubiquitous | N16 SHALL nhận và trả RGB float linear Rec.2020 scene-referred, áp glow → halation → vignette → grain. Khi hoạt động, SHALL thay từng thành phần RGB NaN/Inf ở đầu vào hoặc đầu ra bằng 0 và đếm trong chẩn đoán nội bộ. Các kênh > 1 vẫn được giữ trong miền scene-referred. | DEC-019, DEC-093, Hiến chương 4 |
| REQ-L03-02 | State | WHILE mọi `effects.*.amount = 0`, N16 SHALL trả trực tiếp đầu vào, giữ nguyên bit và không cấp phát buffer/texture N16. Hiệu ứng có amount = 0 SHALL được bỏ qua riêng. | NFR-034, DEC-093 |
| REQ-L03-03 | Ubiquitous | N16 SHALL ánh xạ từ tâm pixel khung S (tọa độ ảnh nguồn, gồm gốc tile và tỉ lệ level) đến V ở L0 trước resize xuất bằng `GeomMap::source_to_view`. Vignette và grain dùng V. Lưới `ViewCoordMap` 129² SHALL đạt sai số ≤ 0,5 px L0 so với ánh xạ chính xác trên fixture hình học và dùng ánh xạ CPU chính xác khi lưới không dùng được (§2 hợp đồng toán). Thay đổi hình học làm đổi V hoặc `D_V` SHALL vô hiệu kết quả N16 đang dùng chúng. | FR-111, REQ-P10-15 |
| REQ-L03-04 | Ubiquitous | Grain SHALL là value noise đơn sắc ba octave, nội suy quintic, dùng `pcg3d` u32 wrapping và giá trị nút xấp xỉ Gauss. Kích thước và trọng số lấy theo `effects.grain.size` và `roughness` như hợp đồng toán §6. | FR-110, DEC-093 |
| REQ-L03-05 | Ubiquitous | Grain SHALL thay đổi độ sáng cảm nhận Ψ của P06 với biên độ `A = 0,10·amount/100`, trọng số độ sáng `clamp(4y(1 − y), 0,15, 1)` và footprint theo REQ-L03-08. SHALL giữ sắc độ qua tỉ lệ RGB và giữ phần sáng vượt miền Ψ, dùng nhánh gần đen của hợp đồng toán §6 để tránh chia 0. | FR-110, Hiến chương 4 |
| REQ-L03-06 | Ubiquitous | Grain SHALL dùng `effects.grain.seed` (u32) nếu khác 0, nếu bằng 0 dùng 32 bit thấp của `RenderCtx.source_fast_hash` P01 XOR `0x9E3779B9` theo thứ tự byte trong hợp đồng toán §6. Cùng ảnh, tham số, phiên bản và footprint SHALL cho cùng field qua tile và lần chạy; đối chiếu các adapter theo AC-L03-03. Virtual copy giữ seed nguồn. | FR-110, NFR-034, DEC-093 |
| REQ-L03-07 | Ubiquitous | Grain SHALL sinh trực tiếp tại tọa độ V bằng hash, không lát gạch. Trên fixture 61 MP, trị tuyệt đối tự tương quan ở các độ dời kiểm thử ≥ 4c SHALL < 0,02. | FR-110 |
| REQ-L03-08 | Ubiquitous | N16 SHALL lọc phần RGB tuyến tính do trường grain L0 thêm vào theo footprint `p` (px L0) trước khi N17 resize. Preview tích phân theo diện tích pixel. Export thu nhỏ dùng tiền lọc theo đáp ứng Lanczos-3 như hợp đồng toán §6 (CHG-0101). Preview và export 50 % SHALL đạt σ trong ±10 % so với export L0 thu nhỏ area-average cùng kích thước. Phổ dải chung của preview SHALL nằm trong 1,5 dB trên fixture AC-L03-04. | FR-110, NFR-039 |
| REQ-L03-09 | Ubiquitous | Vignette SHALL dùng khoảng cách siêu-ellipse trong V quanh tâm crop và smootherstep với `m = 0,35 + 0,9·midpoint/100`, `w = 0,05 + 1,15·feather/100`, và roundness theo §7 hợp đồng toán. | FR-111 |
| REQ-L03-10 | Ubiquitous | Vignette SHALL nhân RGB tuyến tính với `2^(2af)` (`a = amount/100`, falloff `f`). Khi `a < 0`, `highlights` 0–100 SHALL nội suy gain hướng về 1 theo `smoothstep(0,6; 1,0; Ψ(Y))`. | FR-111 |
| REQ-L03-11 | Ubiquitous | Glow SHALL dùng pass chung 1/8 res của đầu vào N16. Bloom cộng bright-pass RGB soft-knee đã làm mờ bằng Gaussian pyramid với gain `0,6·amount/100`. Orton làm mờ toàn ảnh rồi screen trong Π của P06 với độ mờ `0,5·amount/100`, dùng residual P06 khi giải mã. Công thức và đơn vị theo §3–4 hợp đồng toán. | FR-112, DEC-045, REQ-P11-15 |
| REQ-L03-12 | Ubiquitous | Halation SHALL lấy `e = max(0, Y(x0) − Ψ⁻¹(0,80))` trên đầu vào N16 1/8, dùng Gaussian tách lớp cắt tại 3σ mỗi trục, rồi cộng `1,5·amount/100·c_h·blur(e)` với tint chuẩn hóa độ sáng. Ngoài hỗ trợ của nhân + nội suy SHALL giữ bit so với đầu vào bước halation. Ngưỡng v1 cố định 80. | FR-113, DEC-045 |
| REQ-L03-19 | Ubiquitous | Mỗi hiệu ứng v1 SHALL có CPU tham chiếu (float, cùng công thức) và WGSL. GPU so CPU ΔE00 mean ≤ 0,1, p95 ≤ 0,5; tile so full-frame ΔE00 max ≤ 0,1 với grain/vignette, p99 ≤ 0,3 với glow/halation. Preview so export SSIM ≥ 0,98. | NFR-034, NFR-039, DEC-045 |
| REQ-L03-20 | Ubiquitous | Ở Tier B với nguồn 24 MP, SHALL đạt grain ≤ 2 ms, vignette ≤ 1 ms (fit-screen), halation ≤ 4 ms (pass + áp), glow ≤ 12 ms và cả bốn ≤ 20 ms ở L0. Kéo slider SHALL giữ p95 DEC-023 và VRAM thêm ≤ 64 MB ở 24 MP. | FR-112, NFR-004, NFR-018, DEC-023 |
| REQ-L03-21 | Ubiquitous | Qua CHG liên spec, P02 SHALL bổ sung `/effects/grain/seed` (u32, 0), `/effects/vignette/highlights` (i16, 0–100, mặc định 0), `/effects/glow/mode` (`bloom\|orton`, mặc định `bloom`) vào `params/2.json`. Giữ path/kiểu/default đã merge và `sidecar/3.json` theo chính sách tương thích P13. Metadata, dirty và phân lớp preset theo `contracts/schema-extension.md`. | FR-110…112, REQ-P02-03, REQ-P13-04 |
| REQ-L03-22 | Ubiquitous | N16 SHALL dùng cùng vị trí và công thức ở preview/export. Grain dùng `D_V` trước resize và footprint hiệu dụng theo level hoặc tỉ lệ resize đích đã biết trước khi chạy N16 (§6 hợp đồng toán). Resize vẫn nằm trong N17. | DEC-046, NFR-039 |
| REQ-L03-23 | Ubiquitous | Mọi control hiệu ứng v1 SHALL có tool-leaf 4 trường vi/en, đơn vị rõ, reset về neutral và hỗ trợ bàn phím. Panel SHALL liên kết guide `08-hieu-ung-anh-sang-film#hieu-ung`. | NFR-056, NFR-057, DEC-007, DEC-010 |
| REQ-L03-24 | State | WHILE hiệu ứng thay đổi gradient mượt, N16 SHALL tính toán pixel bằng f32, dùng ảnh pass toàn cục f16 trở lên với upsample bilinear, và giữ đầu ra 16-bit không banding thấy được trên golden gradient. | NFR-038 |

**Hoãn sau v1** (giữ ID để truy vết; không triển khai hay kiểm ở v1, cần CHG mới để mở lại):

| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-L03-13 | Optional | **Hoãn sau v1.** WHERE light rays được mở lại, N16 SHALL tích lũy xuyên tâm từ điểm nguồn trên mặt nạ vùng sáng, sau halation (DEC-093). | FR-114 |
| REQ-L03-14 | Optional | **Hoãn sau v1.** WHERE light rays được mở lại, canvas SHALL có tay nắm điểm nguồn kéo được và dời được bằng bàn phím. | FR-114 |
| REQ-L03-15 | Optional | **Hoãn sau v1.** WHERE light leak được mở lại, N16 SHALL trộn texture theo Screen hoặc Add, sau rays và trước vignette (DEC-093). | FR-115 |
| REQ-L03-16 | Optional | **Hoãn sau v1.** WHERE light leak được mở lại, hệ thống SHALL có ≥ 10 texture sinh thủ tục, không dùng bitmap bên thứ ba. | FR-115 |
| REQ-L03-17 | Optional | **Hoãn sau v1.** WHERE nhập texture được mở lại, hệ thống SHALL kiểm giới hạn và giải mã an toàn PNG/JPG cục bộ. | FR-115 |
| REQ-L03-18 | Optional | **Hoãn sau v1.** WHERE light leak được mở lại, N16 SHALL bỏ qua leak khi thiếu texture, báo cho người dùng và vẫn áp các hiệu ứng khác. | FR-115, Hiến chương 12 |

## 4. Tiêu chí chấp nhận (Given/When/Then)

- **AC-L03-01** (REQ-L03-01, 02)
  - Given ảnh G3 và mọi amount bằng 0, When export, Then kết quả trùng bit với bỏ N16 và N16 không cấp phát texture. Với glow đang bật, đầu vào NaN/Inf được làm sạch và highlight `Y = 8` vẫn trên 1 trước N18.
  - Kiểm chứng: TC-UNIT-FX-001, TC-UNIT-FX-002
- **AC-L03-02** (REQ-L03-03, 09, 10)
  - Given crop lệch tâm, xoay 7° và distortion, When vignette −60, Then tâm trùng tâm crop trong ≤ 0,5 px L0, độ tối tại bốn góc bằng nhau ±1 % trên ảnh phẳng; roundness 100 cho đường đồng mức tròn, −100 gần chữ nhật. Với `highlights = 100` và Y ≥ Ψ⁻¹(1), gain trong ±1 % quanh 1. Đổi crop/distortion thì N16 theo hình học mới, trong khi amount N16 bằng 0 cho phép bỏ qua node.
  - Kiểm chứng: TC-UNIT-FX-003, TC-GOLD-FX-001
- **AC-L03-03** (REQ-L03-04, 05, 06, 07)
  - Given xám đồng nhất Ψ(Y) = 0,5 trên 61 MP ở L0, footprint đủ nhỏ để giữ ba octave, When grain 50/25/50 seed 0, Then σ(Ψ) = 0,05 ±5 %, trung bình không đổi ±0,2 %, trị tuyệt đối tự tương quan ở các độ dời kiểm thử ≥ 4c < 0,02. Lặp ba lần trùng bit trên cùng backend, CPU so GPU và giữa adapter khác ≤ 1 LSB 16-bit. Hai fixture có seed hiệu dụng khác nhau cho tương quan chéo < 0,02; cùng nguồn/seed qua virtual copy cho cùng trường grain. Tại Ψ(Y) = 0,02, biên độ ≤ 20 % so với Ψ(Y) = 0,5 trên mẫu trong miền đo.
  - Kiểm chứng: TC-UNIT-FX-004, TC-UNIT-FX-005, TC-UNIT-FX-006, TC-GOLD-FX-002
- **AC-L03-04** (REQ-L03-08, 22)
  - Given grain 60/40/60 trên 45 MP, When so preview fit-screen Tier B với export L0 thu nhỏ area-average cùng kích thước, Then σ grain trong ±10 %, phổ dải chung trong 1,5 dB. Với export resize 50 %, σ nằm trong ±10 % so với bản export L0 thu nhỏ tương ứng.
  - Kiểm chứng: TC-GOLD-FX-002
- **AC-L03-05** (REQ-L03-11, 24)
  - Given night_neon G8, glow 60/radius 30/threshold 70, When render, Then bloom tạo quầng quanh nguồn sáng. Trên fixture xung cách biên > 3σ, tổng luma thêm vào khớp `0,6·(amount/100)·ΣY(bright-pass)` trong ±2 % và luma thêm ngoài bán kính 3σ không vượt 2 % tổng luma thêm. Golden Orton riêng kiểm highlight; golden gradient 16-bit mượt, không có dải lượng tử do pass toàn cục.
  - Kiểm chứng: TC-GOLD-FX-003, TC-UNIT-FX-007
- **AC-L03-06** (REQ-L03-12)
  - Given ảnh tối có ba đốm Y = 4 trên dữ liệu pass 1/8 và halation 70/radius 40, When render, Then thành phần quầng có hue Lab 30–60°. Mọi điểm cách mẫu vượt ngưỡng hơn `3σ_h/8 + 2` texel pass theo chuẩn khoảng cách max hai trục giữ nguyên bit. Fixture hoàn toàn dưới Ψ⁻¹(0,80) giữ nguyên bit qua halation.
  - Kiểm chứng: TC-UNIT-FX-008, TC-GOLD-FX-004
- **AC-L03-10** (REQ-L03-19)
  - Given G1–G8 × 12 cấu hình v1, When so CPU/GPU trên ba adapter, tile 512²/1024² với full-frame và preview/export cùng kích thước, Then đạt toàn bộ ngưỡng REQ-L03-19.
  - Kiểm chứng: TC-GOLD-FX-007, TC-INT-FX-002
- **AC-L03-11** (REQ-L03-20)
  - Given nguồn 24 MP, When đo theo REQ-L03-20 và kéo slider panel, Then đạt ngân sách GPU, VRAM và p95 theo tier.
  - Kiểm chứng: TC-PERF-FX-001, TC-PERF-FX-002
- **AC-L03-12** (REQ-L03-21)
  - Given schema sau CHG, When validate vi/en, metadata, preset và sidecar, Then lá đúng kiểu/khoảng/neutral và thiếu trường mới được nạp bằng default. Sidecar và snapshot cũ đọc được, giữ nguyên trường lạ; mặc định neutral giữ pixel trùng bit. Giá trị đã lưu của hiệu ứng vẫn giữ nguyên và có tác dụng khi N16 được nối.
  - Kiểm chứng: TC-UNIT-FX-011
- **AC-L03-13** (REQ-L03-23)
  - Given panel ở vi và en, When dùng chuột, bàn phím và NVDA, Then mọi control có tool-leaf 4 trường, tooltip ngắn ≤ 80 ký tự, reset neutral (double-click với slider), bố cục chịu +40 % độ dài và guide mở đúng anchor.
  - Kiểm chứng: TC-E2E-FX-002, TC-UNIT-FX-012

- **AC-L03-07** (REQ-L03-13, 14, **hoãn sau v1**)
  - Given ảnh ngược sáng, When đặt nguồn và bật rays, Then vệt sáng hướng xuyên tâm từ nguồn và nguồn bám ảnh khi đổi crop.
  - Kiểm chứng khi mở lại: TC-GOLD-FX-005, TC-E2E-FX-001
- **AC-L03-08** (REQ-L03-15, 16, 18, **hoãn sau v1**)
  - Given texture tích hợp hoặc `texture_id` không tồn tại, When bật leak, Then texture sinh tất định và trộn đúng; texture thiếu chỉ bỏ qua leak và có cảnh báo.
  - Kiểm chứng khi mở lại: TC-UNIT-FX-009, TC-UNIT-FX-010, TC-GOLD-FX-006
- **AC-L03-09** (REQ-L03-17, **hoãn sau v1**)
  - Given tệp hợp lệ, quá lớn, hỏng hoặc bom giải nén, When nhập texture, Then chỉ nhận tệp hợp lệ, từ chối tệp còn lại và không crash.
  - Kiểm chứng khi mở lại: TC-INT-FX-001

## 5. Ngân sách phi chức năng

| Chỉ số | Mục tiêu | Đo bằng |
|---|---|---|
| Grain / vignette (fit-screen, nguồn 24 MP, Tier B) | ≤ 2 / 1 ms | GPU timestamp |
| Halation (pass + áp) | ≤ 4 ms | GPU timestamp |
| Glow L0 24 MP | ≤ 12 ms | GPU timestamp |
| N16 đủ bốn hiệu ứng L0 24 MP | ≤ 20 ms | GPU timestamp |
| Kéo slider hiệu ứng | p95 ≤ 16/33/60 ms (A/B/C) | E2E perf |
| VRAM thêm | ≤ 64 MB @24 MP | wgpu |
| GPU vs CPU | ΔE00 mean ≤ 0,1, p95 ≤ 0,5 | golden |
| Tile vs full | ΔE00 max ≤ 0,1 (cục bộ), p99 ≤ 0,3 (toàn cục) | golden |
| Preview vs export | SSIM ≥ 0,98; σ grain ±10 % | golden |

## 6. UX, i18n, tooltip, hướng dẫn

- Panel **Hiệu ứng** dùng catalog P02 và control U03, với grain/vignette cơ bản và các điều chỉnh nâng cao của bốn hiệu ứng. Slider và bộ chọn mode đi qua `ParamStore`; lịch sử và reset dùng đường sẵn có.
- Tool-leaf đang có: `effects.grain.{amount,size,roughness}`, `effects.vignette.{amount,midpoint}`, `effects.glow.main` và `effects.halation.main` cho amount.
- Bổ sung vi/en cho `effects.vignette.{feather,roundness,highlights}`, `effects.glow.{radius,threshold,mode}`, `effects.halation.radius`. Giữ `effects.glow.mode` là tool-leaf bốn trường. Nhãn tùy chọn dùng `common.effects.glow_mode.{bloom,orton}`. Seed ẩn có `x-literaw.i18n: null`.
- Dùng cùng anchor đã có `08-hieu-ung-anh-sang-film#hieu-ung` ở vi/en. Cập nhật guide theo phạm vi v1 khi nối panel. Các key rays/leak đang có thuộc phạm vi hoãn.

## 7. Dữ liệu & hợp đồng

- `contracts/effects-math.md` — công thức v1, tọa độ khung và điều kiện bỏ qua.
- `contracts/effects_types.rs` — kiểu P02, delta v1, uniform và lưới tọa độ.
- `contracts/schema-extension.md` — delta cần CHG riêng cho P02/L01 và hợp đồng tương thích P13.
- `contracts/leak-generators.md` — bản thiết kế lưu cho công việc hậu v1.
- IPC v1 tái dùng `dev_param_catalog`, `dev_get_params`, `dev_set_params`, `dev_reset_params`. Tham số không hợp lệ trả `E_INVALID_ARG` với JSON Pointer `path` và `common.error.invalid_arg` (F04, DEC-011/154). Chẩn đoán NaN/Inf ở N16 dùng bộ đếm log nội bộ, không thêm biến thể `DevDegraded` hoặc IPC mới.

## 8. Rủi ro & phụ thuộc

- Việc kích hoạt cần CHG riêng cho P02/L01 và nối N16 vào executor dùng chung T-P11-19/T-P11-21. Mã đã merge mới đăng ký ID và chuyền thẳng N16 ngay cả khi tham số khác neutral.
- `GlobalPasses` hiện nhận N08/N10 và dùng dữ liệu từ pyramid đầu vào. Cần tích hợp một prep N16 nhận **đầu ra N15 đầy đủ ở L3** (bao gồm chỉnh upstream), dùng chung preview/export. V1 dùng hai field ánh sáng bên trong N16, không thêm node ID.
- Hạt mềm vì resample N17 và có thể sai phổ ở fit-screen. AC-L03-04 là cổng phát hành. Kiểm chi tiết halation bán kính nhỏ, highlight HDR của Orton, chất lượng thẩm mỹ và ngân sách Windows/GPU trước khi bật.
- SPEC-P10 cung cấp `GeomMap`; T-U04-13 và T-P11-20 cần cho kiểm tra tương tác trên ảnh đã mở. Kiểm export qua executor chung và đường job SPEC-P12.

## 9. Câu hỏi mở (phải rỗng trước Approved)

- [x] Q1 — **Giữ các hằng của bản nháp làm chuẩn v1.** Chúng cho một baseline tất định. T-L03-12 dùng golden và ảnh phim quét CC0 để đánh giá, không xem việc duyệt này là bằng chứng thẩm mỹ. Đổi hằng sau duyệt cần CHG và tăng `impl_version` N16.
- [x] Q2 — **Giữ grain/vignette ở N16 trước N17.** Khớp DEC-093 và DEC-046, tránh một node riêng. Giữ cổng σ/phổ của AC-L03-04 để kiểm ảnh hưởng resample.
- [x] Q3 — **Giữ thứ tự DEC-093.** V1 chạy glow → halation → vignette → grain. Rays và leak ở vị trí đã chốt khi phạm vi hậu v1 được duyệt. Imaging/UX xác nhận hình ảnh với thứ tự v1 trong T-L03-12.
- [x] Q4 — **V1 chỉ có grain đơn sắc; hoãn grain màu.** FR-110 và Concept yêu cầu hạt theo độ sáng, không cần đường màu riêng cho look CCD.
- [x] Q5 — **Virtual copy giữ seed theo ảnh gốc.** Sao chép seed đã lưu; giá trị 0 lấy `FastHash` chung. Seed thuộc ảnh nên không áp qua preset và không có nút reseed v1; DEC-093 giữ tính tái lập.
- [x] Q6 — **Hoãn nhập texture và nhúng texture tự chọn vào preset/pack.** FR-115 thuộc phạm vi hoãn, nên v1 không cần luồng xác nhận license. Khi xem xét hậu v1, yêu cầu Legal duyệt việc xác nhận quyền phân phối trước khi cho phép nhúng.
- [x] Q7 — **Giữ ngưỡng halation cố định 80 trong v1.** Đây là mặc định đề xuất, đủ cho FR-113 với golden đèn đêm. Hoãn trường và control chỉnh ngưỡng đến khi có nhu cầu và bằng chứng hiệu chỉnh.
