---
id: SPEC-L03
title: "Hiệu ứng N16 — film grain (hạt theo độ sáng, seed tất định, không lặp), vignette sau crop, glow/bloom (+ Orton), halation, light rays, light leak; toán học trong ánh sáng tuyến tính Rec.2020, preview ≡ export"
status: Draft            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
owner: Imaging Lead (A/R — toán hiệu ứng, golden) · Tech Lead (C — GPU/pipeline) · UX (C — control, điểm nguồn tia sáng) · Trend Curator (C — giá trị mặc định theo look phim) · Legal (C — texture light leak) · QA (C)
refs:
  fr: [FR-110, FR-111, FR-112, FR-113, FR-114, FR-115]
  us: [US-072, US-073, US-074, US-075]
  nfr: [NFR-004, NFR-018, NFR-034, NFR-038, NFR-039, NFR-056, NFR-057]
  br: [BR-007, BR-034]
  imp: [IMP-GPU-013, IMP-I18N-007]
  adr: []
  dec: [DEC-007, DEC-010, DEC-019, DEC-023, DEC-045, DEC-046, DEC-061]
  risk: [RISK-009]
  depends: [SPEC-P02, SPEC-P05, SPEC-P06, SPEC-P10, SPEC-P11, SPEC-P13, SPEC-F05]
  consumers: [SPEC-L01, SPEC-L02, SPEC-L04, SPEC-P12]
---
# SPEC-L03 — Hiệu ứng N16 (grain, vignette, glow, halation, light rays, light leak)

> Thuật ngữ: Concept Clarity §2 (scene-referred, Non-destructive). Hiến chương 3 (hiệu năng), 4 (chính xác màu: linear, không clip ngầm, preview ≈ export), 8 (license texture), 10 (test trước). Quyết định: **DEC-019** (linear Rec.2020 scene-referred), **DEC-023** (slider p95 ≤ 33 ms Tier B), **DEC-045** (tile vs full ≤ 0,1 / p99 ≤ 0,3 khi có pass toàn cục), **DEC-046** (resize trong N17), **DEC-061** (tọa độ mask khung O chuẩn hóa theo cạnh dài — áp cho điểm nguồn tia sáng). Pipeline: SPEC-P02 (N16 `effects.*` sau N15 retouch, trước N17 geometry — `path-to-node.md`), SPEC-P10 (`GeomMap` khung S → C → O → P → V), SPEC-P11 (`GlobalPasses` 1/8 res REQ-P11-15, tile + halo), SPEC-P06 (`curvespace` Π — mã hóa cảm nhận dùng cho blend). Nguồn thiết kế: `02-color-science` / `03_COLOR` (hiệu ứng phim), `06-research/07_TREND_VIETNAM`, `08_TREND_CHINA` (grain/halation/leak trong look phim, CCD), `13-open-source/03` (học hành vi, không chép mã).
>
> **Clean-room:** toán học dưới đây viết từ nguyên lý (lọc Gaussian, hàm băm số nguyên công bố học thuật — Jarzynski & Olano 2020 "Hash Functions for GPU Rendering", noise giá trị đa octave) và mô tả hành vi công khai của slider. Không đọc mã grain/bloom của darktable/RawTherapee (GPL) hay phần mềm thương mại.

## 1. Bối cảnh & mục tiêu
Look phim, CCD, "mơ màng" là trend chủ đạo ở VN/CN (07/08_TREND: Kodak-like, 胶片, CCD, 港风 — grain + halation + vignette + leak). Hiệu ứng phải (1) **đúng vật lý cơ bản**: thực hiện trong ánh sáng tuyến tính, glow/halation cộng năng lượng thay vì "tô màu", không clip ngầm; (2) **preview ≡ export**: grain không đổi "tính chất" khi zoom/xuất (US-072, FR-110), vignette bám khung crop (FR-111); (3) **tất định**: cùng ảnh + tham số + phiên bản ⇒ cùng pixel (NFR-034) — grain dùng seed, không dùng RNG thời gian; (4) **nhanh**: kéo slider trong ngân sách DEC-023, glow ≤ 12 ms/24MP (FR-112); (5) **không phá hiệu ứng khác**: tất cả amount = 0 ⇒ N16 bỏ qua hoàn toàn (bit-identical).

Người hưởng lợi: creator (look phim một chạm qua preset L01/L04), photographer đường phố/du lịch (grain tự nhiên), cưới (vignette dẫn mắt theo crop), Trend Curator (tham số hóa look phim).

## 2. Phạm vi
- **Trong phạm vi:**
  - N16 gồm 6 hiệu ứng theo thứ tự cố định **glow → halation → rays → leak → vignette → grain**; toán học trong `contracts/effects-math.md`.
  - Film grain: amount/size/roughness, hạt đơn sắc theo độ sáng (tối đa ở trung tính, giảm ở đen/trắng), seed tất định, suy giảm theo footprint khi xem thu nhỏ (preview khớp thống kê export).
  - Vignette sau crop: amount/midpoint/feather/roundness/highlights, 2 kiểu `exposure` (nhân tuyến tính, giữ highlight) và `paint` (phủ màu trong Π); bám khung V qua `GeomMap`.
  - Glow/bloom: bright-pass soft-knee + Gaussian pyramid ở pass toàn cục; chế độ `orton`.
  - Halation: quầng đỏ-cam quanh vùng vượt ngưỡng, nhân Gaussian cắt 3σ.
  - Light rays: tích lũy xuyên tâm từ điểm nguồn (kéo được) trên mặt nạ vùng sáng.
  - Light leak: ≥ 10 texture thủ tục tích hợp (không asset bitmap bên thứ ba) + texture người dùng PNG/JPG, blend `screen` (Π) / `add` (tuyến tính), xoay/lật/tỉ lệ/dịch.
  - CHG đề xuất mở rộng schema P02 `effects.*` (§7, DEC đề xuất L-11), CPU tham chiếu + WGSL, golden, perf, UI panel Hiệu ứng + overlay điểm nguồn.
- **Ngoài phạm vi (Out of scope):**
  - Soft focus (FR-117, v1 — spec riêng), lens blur theo depth (FR-116, v2 — SPEC-L05 dự kiến).
  - Grain màu (chroma grain), grain theo loại phim mô phỏng (`look.film_sim` không sinh grain — Q-P02-11: grain chỉ thuộc `effects.grain`).
  - Quang sai màu giả, date stamp, khung/viền (có trong dữ liệu research nhưng bỏ qua — SPEC-L01 `amount-rules.md`).
  - Hiệu ứng cục bộ theo mask (M01 điều khiển `effects.*` theo vùng) — chưa có.
  - Texture leak tải từ mạng/chợ asset.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-L03-01 | Ubiquitous | N16 SHALL nhận và trả ảnh RGB float linear Rec.2020 scene-referred (DEC-019), áp các hiệu ứng theo thứ tự cố định glow → halation → rays → leak → vignette → grain; không kẹp giá trị > 1 ở bất kỳ bước nào; NaN/Inf đầu vào hoặc sinh ra SHALL thay bằng 0 và đếm vào `dev://degraded{reason:"nan"}` (chỉ debug). | DEC-019, Hiến chương 4 |
| REQ-L03-02 | Ubiquitous | Khi mọi `effects.*.amount = 0`, N16 SHALL bị bỏ qua (pass-through, không cấp phát) và đầu ra N17 SHALL bit-identical với khi không có N16; mỗi hiệu ứng có amount = 0 cũng SHALL bị bỏ qua riêng. | NFR-034, Hiến chương 3 |
| REQ-L03-03 | Ubiquitous | Vị trí của grain, vignette, leak SHALL tính trong khung **V** (khung crop đầu ra) qua bản đồ tọa độ `ViewCoordMap` (lưới 129 × 129 điểm `GeomMap::map_source_to_view` trên miền N16, nội suy bilinear, sai số ≤ 0,5 px L0 so với ánh xạ chính xác); điểm nguồn tia sáng SHALL lưu trong khung **O** chuẩn hóa theo cạnh dài (như DEC-061); đổi `geometry.*`/`lens.distortion` SHALL làm dirty N16 (CHG đề xuất P02 `path-to-node`). | FR-111, REQ-P10-15, DEC-061 |
| REQ-L03-04 | Ubiquitous | Grain SHALL là noise đơn sắc dạng `n(v) = Σ_{o=0..2} w_o(r)·N_o(v / (c·2^{−o}))` với `N_o` value noise trên lưới, giá trị mỗi nút từ hàm băm số nguyên `pcg3d(ix, iy, seed ⊕ o)` biến thành xấp xỉ Gauss bằng tổng 4 biến đều (Irwin–Hall, chuẩn hóa σ = 1), nội suy quintic; kích thước hạt `c = D_V · 1,5·10⁻⁴ · 2^{size/25}` (D_V = cạnh dài khung V ở L0, px); trọng số octave theo roughness `r = roughness/100`: `w_o ∝ (0,25 + 0,75·r)^o`, chuẩn hóa σ(n) = 1. | FR-110, contracts/effects-math.md §6 |
| REQ-L03-05 | Ubiquitous | Grain SHALL áp lên độ sáng trong Π: `y = Π(Y)`, `y' = y + A·g(y)·κ·n`, với `A = 0,10·amount/100` [ƯỚC LƯỢNG], `g(y) = 4y(1 − y)` kẹp [0,15; 1] trong y ∈ [0, 1] và 0,15 khi y > 1, rồi nhân RGB theo tỉ lệ `Π⁻¹(y')/max(Y, ε)` (giữ sắc độ); khi `Y < ε = 2⁻¹⁶` SHALL cộng tuyến tính `Π⁻¹(A·κ·n·0,15)` dương phần (tránh chia 0). | FR-110 "hạt theo luminance" |
| REQ-L03-06 | Ubiquitous | Seed grain SHALL là `effects.grain.seed` (u32, mới — DEC đề xuất L-8) nếu ≠ 0, ngược lại `low32(fast_hash ảnh P01) ⊕ 0x9E3779B9`; cùng ảnh + tham số SHALL cho cùng pixel ở mọi lần chạy, tile, adapter (GPU vs CPU khác ≤ 1 LSB 16-bit); hai ảnh khác nhau SHALL có pattern khác nhau (hệ số tương quan chéo < 0,02). | NFR-034, FR-110 |
| REQ-L03-07 | Ubiquitous | Grain SHALL không lặp pattern: tự tương quan của trường grain ở mọi độ dời ≥ 4c trong khung 61MP SHALL < 0,02 (không dùng texture lát gạch). | FR-110 "không lặp pattern" |
| REQ-L03-08 | Ubiquitous | Khi render ở level có kích thước điểm ảnh p (đơn vị px L0) > c, grain SHALL nhân biên độ `κ = min(1, c/p)` và bỏ các octave có `c·2^{−o} < p/2`, sao cho độ lệch chuẩn grain ở preview fit-screen nằm trong ±10 % so với bản export L0 thu nhỏ cùng kích thước (area-average) và phổ công suất trong dải chung khác ≤ 1,5 dB. | FR-110 "preview và export trùng khớp", NFR-039 |
| REQ-L03-09 | Ubiquitous | Vignette SHALL tính khoảng cách siêu-ellipse trong V chuẩn hóa `u ∈ [−1, 1]²` quanh tâm crop: `d = (|u_x·s_x|^q + |u_y·s_y|^q)^{1/q}`, với roundness ρ = roundness/100: ρ ≥ 0 ⇒ q = 2, `s` nội suy từ (1, 1) (ellipse theo khung) tới tỉ lệ cạnh (tròn) theo ρ; ρ < 0 ⇒ q = 2 + 6|ρ| (tiến tới chữ nhật bo); hệ số rơi `f = smootherstep((d − m)/w)` với `m = 0,35 + 0,9·midpoint/100`, `w = 0,05 + 1,15·feather/100` [ƯỚC LƯỢNG]. | FR-111 |
| REQ-L03-10 | Ubiquitous | Vignette kiểu `exposure` (mặc định) SHALL nhân RGB tuyến tính với `2^{2·a·f}` (a = amount/100, ±2 EV ở góc khi f = 1); khi a < 0, `highlights` h ∈ [0, 100] SHALL giảm làm tối cho pixel sáng: hệ số thực `lerp(2^{2af}, 1, (h/100)·smoothstep(0,6; 1,0; Π(Y)))`; kiểu `paint` SHALL trộn trong Π về 0 (a < 0) hoặc 1 (a > 0) với độ mờ `0,8·|a|·f`. | FR-111 |
| REQ-L03-11 | Ubiquitous | Glow SHALL: (1) bright-pass soft-knee trên Y tuyến tính với ngưỡng `Y_t = Π⁻¹(threshold/100)`, knee `k = 0,5·Y_t`; (2) làm mờ Gaussian σ_g = D_V·(0,002 + 0,05·radius/100) bằng pyramid xuống/lên mẫu ở pass toàn cục 1/8 res (REQ-P11-15; DEC đề xuất L-9); (3) cộng `amount/100 · 0,6 · blur` vào RGB tuyến tính (bảo toàn năng lượng tương đối, không clip); chế độ `orton` SHALL làm mờ toàn ảnh σ_g và blend `screen` trong Π độ mờ `0,5·amount/100`. | FR-112 |
| REQ-L03-12 | Ubiquitous | Halation SHALL lấy năng lượng vượt ngưỡng `e = max(0, Y − Y_h)` (`Y_h = Π⁻¹(threshold/100)`, threshold mặc định 80 — trường mới), làm mờ Gaussian σ_h = D_V·(0,001 + 0,02·radius/100) **cắt tại 3σ_h**, nhân màu quầng `c_h = (1,00; 0,35; 0,08)` (chuẩn hóa Y(c_h) = 1) và cộng `1,5·amount/100·c_h·blur(e)`; pixel cách mọi pixel vượt ngưỡng > 3σ_h + 2 px pass toàn cục SHALL không đổi (bit-identical). | FR-113 "chỉ ảnh hưởng vùng vượt ngưỡng" |
| REQ-L03-13 | Ubiquitous | Light rays SHALL tính mặt nạ vùng sáng `m` (bright-pass như glow với `rays.threshold`), rồi tại pixel x: `R(x) = (1/Z)·Σ_{i=0}^{N−1} decay^i · m(s + (x − s)(1 − L·i/N))`, N = 48 cố định ở preview và export, `L = length/100`, `decay = 0,90 + 0,099·rays.decay/100`, Z = Σ decay^i; cộng `amount/100 · R` vào RGB tuyến tính; tính ở pass toàn cục 1/8 res. | FR-114 |
| REQ-L03-14 | Event | WHEN người dùng bật công cụ điểm nguồn tia sáng, canvas SHALL hiện tay nắm tại `(rays.x, rays.y)` (khung O → hiển thị qua `GeomMap`), kéo cập nhật params theo `ParamStore` với gộp History như slider; bàn phím mũi tên dời 1 % cạnh dài (Shift 5 %). | FR-114 "điểm nguồn kéo được", Hiến chương 11 |
| REQ-L03-15 | Ubiquitous | Light leak SHALL lấy mẫu texture T (linear Rec.2020) trong V chuẩn hóa sau biến đổi `rotation ∈ {0, 90, 180, 270}`, `flip`, `scale ∈ [0,5; 2]`, `offset ∈ [−1, 1]²`, sampler clamp-to-edge bilinear; blend `screen`: `y' = 1 − (1 − y)(1 − α·Π(T))` theo từng kênh trong Π, hoặc `add`: `RGB + α·T`, α = amount/100. | FR-115 |
| REQ-L03-16 | Ubiquitous | Hệ thống SHALL cung cấp ≥ 10 texture leak **sinh thủ tục** (không tệp bitmap bên thứ ba; tham số trong `contracts/leak-generators.md`; id `builtin:<name>`), sinh tất định ở 1024 px cạnh dài lúc cần và cache; tên/tooltip qua key `effects.leak.texture.<name>`. | FR-115 "≥ 10 texture", Hiến chương 8 |
| REQ-L03-17 | Event | WHEN người dùng thêm texture PNG/JPG, hệ thống SHALL kiểm ≤ 8192 × 8192, ≤ 64 MiB, giải mã an toàn (crate `image`, giới hạn bộ nhớ), chuyển sRGB → linear Rec.2020, thu về ≤ 2048 px cạnh dài, lưu `%APPDATA%/LiteRAW/textures/k_<16 hex blake3>.png` và trả id `k_…`; tệp vượt giới hạn/hỏng SHALL bị từ chối với key `effects.leak.error.*`. | FR-115 "thêm texture ngoài" |
| REQ-L03-18 | Unwanted | IF `effects.leak.texture_id` không tìm thấy (texture người dùng bị xóa, preset từ máy khác) THEN N16 SHALL bỏ qua leak, phát `dev://degraded{reason:"leak_missing", id}` và UI SHALL hiện cảnh báo trên control leak; các hiệu ứng khác vẫn áp. | Hiến chương 12 |
| REQ-L03-19 | Ubiquitous | Mỗi hiệu ứng SHALL có tham chiếu CPU (f32, cùng công thức) và WGSL; GPU vs CPU SHALL ΔE00 mean ≤ 0,1, p95 ≤ 0,5 trên bộ golden; tile vs full-frame: grain/vignette/leak ΔE00 max ≤ 0,1, glow/halation/rays p99 ≤ 0,3 (DEC-045); preview vs export SSIM ≥ 0,98 (NFR-039). | NFR-034, NFR-039, DEC-045 |
| REQ-L03-20 | Ubiquitous | Ở Tier B, preview fit-screen (24MP) SHALL đạt: grain ≤ 2 ms, vignette ≤ 1 ms, leak ≤ 1,5 ms, halation ≤ 4 ms, rays ≤ 4 ms (pass toàn cục), glow ≤ 12 ms ở L0 24MP (FR-112); toàn N16 khi bật cả 6 ≤ 20 ms ở L0 24MP; kéo slider hiệu ứng giữ p95 DEC-023; VRAM thêm ≤ 64 MB ở 24MP. | FR-112, NFR-004, NFR-018, DEC-023 |
| REQ-L03-21 | Ubiquitous | Schema `effects.*` SHALL được mở rộng qua CHG P02 (DEC đề xuất L-11): `vignette.style ∈ {exposure, paint}` (mặc định exposure), `vignette.highlights` 0–100 (0), `grain.seed` u32 (0 = tự), `glow.mode ∈ {bloom, orton}` (bloom), `halation.threshold` 0–100 (80), `rays{amount 0–100, length 0–100 (50), threshold 0–100 (75), decay 0–100 (50), x, y ∈ [0, 1] (0,5; 0,2)}`, `leak{amount 0–100, texture_id, blend ∈ {screen, add}, rotation, flip, scale 0,5–2 (1), offset_x, offset_y −1..1 (0)}`; mọi trường mới có `x-literaw.amount` (L01) và key i18n. | FR-111, FR-114, FR-115, SPEC-P02 |
| REQ-L03-22 | Ubiquitous | Grain, vignette, leak và tham số khác SHALL dùng cùng công thức ở preview và export (chỉ khác level/κ của REQ-L03-08); export resize (N17, DEC-046) xảy ra sau N16 nên grain SHALL được tính theo D_V ở L0 và suy giảm theo tỉ lệ export (p = tỉ lệ thu nhỏ). | DEC-046, NFR-039 |
| REQ-L03-23 | Ubiquitous | Mọi control hiệu ứng SHALL có nhãn/tooltip 4 trường (DEC-010) qua key `effects.*` vi/en, đơn vị hiển thị rõ (%, px tương đối), double-click về neutral, hỗ trợ bàn phím; panel có liên kết guide `08-hieu-ung-anh-sang-film#hieu-ung`. | NFR-056, NFR-057, DEC-010 |
| REQ-L03-24 | State | WHILE dải gradient mượt (bầu trời, phông) được hiệu ứng làm thay đổi, đầu ra 16-bit SHALL không có banding nhìn thấy: tính f32 suốt N16 và glow/halation upsample bằng bilinear trên dữ liệu f16 trở lên. | NFR-038 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-L03-01** (REQ-L03-01, 02)
  - Given ảnh G3 và params mặc định (mọi amount = 0), When render export, Then đầu ra bit-identical với pipeline tắt N16 và không có cấp phát texture N16; Given đầu vào có NaN, Then đầu ra không có NaN; Given highlight Y = 8, When bật glow, Then không pixel nào bị kẹp về 1 trước N18.
  - Kiểm chứng: TC-UNIT-FX-001, TC-UNIT-FX-002
- **AC-L03-02** (REQ-L03-03, 09, 10)
  - Given ảnh đã crop lệch tâm + xoay 7° + distortion, When vignette −60, Then tâm vignette trùng tâm crop (sai số ≤ 0,5 px L0), độ tối tại 4 góc crop bằng nhau ±1 %, roundness 100 ⇒ đường đồng mức tròn, −100 ⇒ gần chữ nhật; `highlights = 100` giữ pixel Π(Y) ≥ 0,95 không đổi ±1 %; đổi crop ⇒ N16 dirty và vignette theo khung mới.
  - Kiểm chứng: TC-UNIT-FX-003, TC-GOLD-FX-001
- **AC-L03-03** (REQ-L03-04, 05, 06, 07)
  - Given xám đồng nhất Π(Y) = 0,5 trên 61MP, When grain 50/25/50 seed 0, Then σ(Π) = 0,05 ± 5 %, trung bình không đổi ±0,2 %, tự tương quan ở độ dời ≥ 4c < 0,02; chạy 3 lần + 2 adapter ⇒ khác ≤ 1 LSB 16-bit; hai ảnh khác hash ⇒ tương quan chéo < 0,02; tại Π(Y) = 0,02 biên độ ≤ 20 % biên độ ở 0,5.
  - Kiểm chứng: TC-UNIT-FX-004, TC-UNIT-FX-005, TC-UNIT-FX-006
- **AC-L03-04** (REQ-L03-08, 22)
  - Given grain 60/40/60 trên ảnh 45MP, When so preview fit-screen (Tier B) với export L0 thu nhỏ area-average cùng kích thước, Then σ grain trong ±10 %, phổ dải chung ≤ 1,5 dB; Given export resize 50 %, Then σ bằng bản export L0 thu nhỏ ±10 %.
  - Kiểm chứng: TC-GOLD-FX-002
- **AC-L03-05** (REQ-L03-11, 24)
  - Given ảnh đèn đêm (night_neon G8) glow 60 radius 30 threshold 70, When render, Then quầng xuất hiện quanh nguồn sáng; pixel có Y < 0,5·Y_t ở xa nguồn sáng (> 3σ_g) đổi ≤ 0,5 % năng lượng; tổng năng lượng thêm vào = 0,6·amount·Σ bright-pass ± 2 %; gradient bầu trời 16-bit không banding (bước lượng tử ≤ 1 LSB liên tiếp); chế độ orton cho golden riêng.
  - Kiểm chứng: TC-GOLD-FX-003, TC-UNIT-FX-007
- **AC-L03-06** (REQ-L03-12)
  - Given ảnh tối có 3 đốm sáng Y = 4 và halation 70 radius 40, When render, Then quầng đỏ-cam (hue Lab 30–60°) quanh đốm; mọi pixel cách đốm > 3σ_h + 2 px pass toàn cục bit-identical với đầu vào; threshold 100 ⇒ không đổi gì.
  - Kiểm chứng: TC-UNIT-FX-008, TC-GOLD-FX-004
- **AC-L03-07** (REQ-L03-13, 14)
  - Given ảnh ngược sáng có mặt trời ở (0,7; 0,15) khung O, When đặt nguồn bằng kéo tay nắm và rays 60, Then vệt sáng hướng xuyên tâm từ nguồn (góc vệt lệch ≤ 2° so với hướng tâm), `length` 0 ⇒ R = m (không vệt); preview và export cùng N = 48 (SSIM ≥ 0,98); đổi crop không làm nguồn trượt khỏi mặt trời; bàn phím dời nguồn 1 %/5 %; một lần kéo = một entry History sau gộp.
  - Kiểm chứng: TC-GOLD-FX-005, TC-E2E-FX-001
- **AC-L03-08** (REQ-L03-15, 16, 18)
  - Given 10 texture `builtin:*`, When áp từng texture với screen và add, amount 50, Then sinh tất định (hash texture ổn định giữa lần chạy và adapter), screen không vượt 1 trong Π tại pixel ≤ 1, add cộng đúng α·T; xoay/lật/tỉ lệ/dịch cho vị trí đúng; Given `texture_id = k_deadbeef…` không tồn tại, Then leak bỏ qua, có `dev://degraded{reason:"leak_missing"}`, hiệu ứng khác vẫn áp.
  - Kiểm chứng: TC-UNIT-FX-009, TC-UNIT-FX-010, TC-GOLD-FX-006
- **AC-L03-09** (REQ-L03-17)
  - Given PNG 16-bit 4000 × 3000 sRGB, JPG 12 MB, PNG 9000 × 9000, PNG hỏng, PNG bom giải nén, When thêm texture, Then 2 tệp đầu được nhận (id `k_` ổn định theo nội dung, thu về ≤ 2048 px), 3 tệp sau bị từ chối đúng key, không crash, RSS tăng ≤ 256 MB.
  - Kiểm chứng: TC-INT-FX-001
- **AC-L03-10** (REQ-L03-19)
  - Given bộ golden G1–G8 × 12 cấu hình hiệu ứng, When so GPU (3 adapter) với CPU tham chiếu và tile 512²/1024² với full-frame, Then GPU vs CPU ΔE00 mean ≤ 0,1, p95 ≤ 0,5; grain/vignette/leak tile vs full max ≤ 0,1; glow/halation/rays p99 ≤ 0,3; preview vs export SSIM ≥ 0,98.
  - Kiểm chứng: TC-GOLD-FX-007, TC-INT-FX-002
- **AC-L03-11** (REQ-L03-20)
  - Given 24MP trên máy Tier B, When đo từng hiệu ứng (fit-screen) và glow L0, Then trong ngân sách REQ-L03-20; kéo slider bất kỳ trong panel Hiệu ứng giữ p95 ≤ 33 ms (Tier B), ≤ 60 ms (Tier C); VRAM thêm ≤ 64 MB.
  - Kiểm chứng: TC-PERF-FX-001, TC-PERF-FX-002
- **AC-L03-12** (REQ-L03-21)
  - Given schema P02 sau CHG, When chạy test schema, Then các trường mới có khoảng/mặc định/`x-literaw.amount`/i18n như REQ-L03-21; sidecar cũ (không có trường mới) migrate về mặc định và cho pixel bit-identical với trước CHG.
  - Kiểm chứng: TC-UNIT-FX-011
- **AC-L03-13** (REQ-L03-23)
  - Given panel Hiệu ứng ở vi và en, When kiểm i18n/tooltip/bàn phím/NVDA, Then mọi control có tooltip 4 trường ≤ 80 ký tự ngắn, double-click về neutral, đọc được bằng NVDA, không chuỗi hardcode, chịu +40 % độ dài (NFR-058).
  - Kiểm chứng: TC-E2E-FX-002, TC-UNIT-FX-012

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Đo bằng |
|---|---|---|
| Grain / vignette / leak (fit-screen 24MP, Tier B) | ≤ 2 / 1 / 1,5 ms | GPU timestamp |
| Halation / rays (pass toàn cục + áp) | ≤ 4 / 4 ms | GPU timestamp |
| Glow L0 24MP | ≤ 12 ms (FR-112) | GPU timestamp |
| N16 đủ 6 hiệu ứng L0 24MP | ≤ 20 ms | GPU timestamp |
| Kéo slider hiệu ứng | p95 ≤ 16/33/60 ms (A/B/C) | e2e perf |
| VRAM thêm | ≤ 64 MB @24MP | wgpu |
| GPU vs CPU | ΔE00 mean ≤ 0,1, p95 ≤ 0,5 | golden |
| Tile vs full | ≤ 0,1 max (cục bộ) / p99 ≤ 0,3 (toàn cục) | golden |
| Preview vs export | SSIM ≥ 0,98; σ grain ±10 % | golden |

## 6. UX, i18n, tooltip, hướng dẫn
- Panel **Hiệu ứng** (Tier 1: grain, vignette; Tier 2: glow, halation; Tier 3: rays, leak) — nhóm thu gọn, mỗi nhóm có nút bật/tắt nhanh (đặt amount về 0 và nhớ giá trị cũ trong phiên).
- Key có sẵn: `effects.grain.{amount,size,roughness}`, `effects.vignette.{amount,midpoint}`, `effects.glow.main`, `effects.halation.main`, `effects.rays.main`, `effects.leak.main`. Key thiếu từ P02 `path-to-node.md` §3: `effects.vignette.{feather,roundness}`, `effects.glow.{radius,threshold}`, `effects.halation.radius`. Key mới: `effects.vignette.{style,highlights}`, `effects.vignette.style.{exposure,paint}`, `effects.grain.seed`, `effects.grain.reseed`, `effects.glow.mode`, `effects.glow.mode.{bloom,orton}`, `effects.halation.threshold`, `effects.rays.{amount,length,threshold,decay,source}`, `effects.leak.{amount,texture,blend,rotation,flip,scale,offset,add_texture}`, `effects.leak.blend.{screen,add}`, `effects.leak.texture.<name>` (10 tên ở `contracts/leak-generators.md`), `effects.leak.error.{too_large,decode,unsupported}`, `effects.leak.missing`.
- Tooltip mẫu (vi): `effects.grain.size` ngắn "Kích thước hạt — lớn hơn giống phim ISO cao"; dài giải thích hạt tính theo khung ảnh, xem 100 % để thấy chính xác; `effects.vignette.highlights` "Giữ vùng sáng khi làm tối góc".
- Overlay điểm nguồn tia sáng: tay nắm tròn 24 px, viền tương phản, nhãn chữ (không chỉ màu), phím tắt hiển thị trong tooltip.
- Grain hiển thị chú thích "Xem 100 % để đánh giá hạt" khi zoom < 50 % (key `effects.grain.zoom_hint`).
- Guide: `08-hieu-ung-anh-sang-film#hieu-ung` + mục con `#grain`, `#vignette`, `#glow-halation`, `#tia-sang-light-leak`.

## 7. Dữ liệu & hợp đồng
- `contracts/effects-math.md` — công thức chuẩn từng hiệu ứng (CPU tham chiếu), hằng số [ƯỚC LƯỢNG] cần hiệu chỉnh, thứ tự, điều kiện bỏ qua.
- `contracts/effects_types.rs` — params Rust (mở rộng P02), struct GPU `bytemuck`, `ViewCoordMap`, `LeakTexture`, `GrainSeed`.
- `contracts/leak-generators.md` — 10 texture thủ tục (tham số, tên, key i18n).
- `contracts/schema-extension.md` — CHG đề xuất cho `params.schema.json` P02 và `path-to-node.md` (dirty N16 theo geometry).
- IPC: `fx_texture_add(path) → {id}`, `fx_texture_list() → [{id, name_key|file_name, builtin}]`, `fx_texture_remove(id)` (qua Thùng rác), `fx_texture_thumb(id) → literaw://fx-thumb/<id>`; lỗi `E_INVALID_ARG{reason}` (DEC-011).

## 8. Rủi ro & phụ thuộc
- RISK-009 (hiệu năng GPU yếu) — glow/halation/rays ở pass toàn cục 1/8 res; Tier C có thể giảm N của rays ở preview? **Không** — giữ N = 48 để preview ≡ export, thay vào đó pass toàn cục render chậm hơn nhưng chỉ khi tham số đổi.
- Phụ thuộc: P10 `GeomMap` (T-P10-08), P11 `GlobalPasses` (T-P11-12), P06 `curvespace`, P02 CHG schema; P13 migration cho trường mới.
- Grain chịu resample N17 (bilinear preview / Lanczos-3 export) → hạt mềm nhẹ khi xoay; chấp nhận trong ±10 % σ (§9 Q2).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q1 — Hằng số [ƯỚC LƯỢNG] (A = 0,10; m, w vignette; 0,6 glow; 1,5 và c_h halation; c grain) cần hiệu chỉnh bằng đánh giá thị giác so với ảnh phim quét tham chiếu (CC0) — Imaging Lead — S7
- [ ] Q2 — Grain/vignette đặt ở N16 (trước N17) chịu resample; có nên chuyển grain sang sau N17 (node mới N17G) qua CHG P02 để hạt sắc đúng pixel đầu ra không — Tech Lead + Imaging — trước Review
- [ ] Q3 — Thứ tự glow → halation → rays → leak → vignette → grain có khớp trực giác UX (leak trước vignette nghĩa là góc leak bị tối)? Đề xuất giữ, xác nhận bằng 5 photographer — UX — S7
- [ ] Q4 — Grain đơn sắc ở MVP; grain màu (`effects.grain.color`) cho look CCD (cn-ccd-01) có cần trong v1 không — Trend Curator — S8
- [ ] Q5 — `effects.grain.seed` có nên đổi khi tạo virtual copy (IMP-IO-011) không; đề xuất giữ seed theo ảnh gốc — PO — S8
- [ ] Q6 — Texture người dùng nhúng vào preset/pack (L01 `assets`) có cần xác nhận license từ người dùng không — Legal — cùng L01 Q7
- [ ] Q7 — Halation threshold mặc định 80 (trên thang Π) — dữ liệu research dùng halation 0–100 không có ngưỡng; xác nhận trên ảnh đèn đêm — Trend Curator — S7
