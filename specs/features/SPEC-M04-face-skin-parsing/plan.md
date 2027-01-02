---
id: PLAN-M04
spec: SPEC-M04
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-M04 (Face/skin parsing Track A)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Suy luận cục bộ; mask/polygon/thống kê màu da không log/không mạng (REQ-M04-18) |
| 3 Hiệu năng | ✔ | Mask ở độ phân giải giới hạn 4096 + upsample có hướng biên khi render; cache theo hash ảnh |
| 4 Chính xác | ✔ | Joint bilateral có tham chiếu CPU f32 (M01, đã merge); GPU WGSL so CPU; gamut/clip chỉ ở ảnh phân tích (ghi rõ) |
| 7.1 Rào chắn | ✔ | Bảo vệ mắt/mày/môi/tóc khỏi da là mặc định; `low_confidence` chặn áp tự động |
| 7.4 Đa dạng da | ✔ | Gate bias Monk (DEC-031) cho **mọi cấp năng lực** ship, kể cả fallback cổ điển |
| 8 License | ⚠ | Multiclass chờ xác nhận văn bản (Q1); Segmenter `ship:true`, rủi ro dataset chấp nhận theo ủy quyền của chủ dự án tới 2027-07-02 (CHG-0116); Multiclass `ship:false`; BiSeNet/NC dataset cấm |
| 9 Clean-room | ✔ | Joint bilateral theo bài báo (Petschnigg 2004, Eisemann & Durand 2004); **không** guided filter ở 1.0 (RISK-018); skin model từ tài liệu công khai; không đọc mã GPL |
| 12 Ổn định | ✔ | Hạ cấp năng lực thay vì lỗi; không panic |

## 2. Thiết kế
### 2.1 Vị trí & luồng
- Crate (theo `tools/check-crate-graph.sh`: `core → {ai, gpu, color}`, `literaw-ai` không phụ thuộc crate nội bộ nào):
  - `literaw-ai::parsing` — kiểu `MaskSet`/LRMK, suy luận Multiclass/Segmenter, hợp nhất xác suất, raster polygon (không cần toán màu).
  - `literaw-core::analysis::parsing` — skin cổ điển, teeth, ghép lớp, confidence, `PersonParsingService`, executor `A03` (cần Oklab từ `literaw-color`).
  - `literaw-core::analysis::mask_refine` — executor `A04` CPU tham chiếu; `literaw-gpu` `shaders/mask/*.wgsl` + `src/nodes/mask_refine.rs` — bản GPU.
- Graph (REQ-P02-23…32, đã khai báo trong registry): `A01 AnalysisImage` → `A02 FaceAnalysis` (M03) → **`A03 PersonParsing`** (`NodeKind::Ai`, output `MaskSet` ở độ phân giải mask) → **`A04 MaskRefine`** (`NodeKind::Gpu`, output R8 cho N14/N15). M04 chỉ gắn executor, không khai báo lại node. Không node nào đọc section develop sáng tạo.
```mermaid
flowchart LR
  A01[A01 analysis sRGB8] --> G[Multiclass toàn ảnh<br/>stretch 256²]
  A02[A02 FaceSet] --> R[ROI mặt xoay thẳng<br/>cạnh 3·face_h → 256²]
  A01 --> R
  R --> MC[Multiclass ROI ×N≤8]
  G --> F[Hợp nhất xác suất<br/>feather ROI, renorm]
  MC --> F
  A02 --> P[Raster polygon<br/>eye/brow/lips/mouth/iris/nostrils/under_eye]
  F --> JB[Joint bilateral @ mask res<br/>guide Oklab trung tính]
  JB --> SUB[face_skin = JB(P_fs) × (1 − protect)]
  P --> SUB
  P --> TEETH[teeth heuristic]
  SUB & TEETH & P --> MS[(MaskSet + confidence + capability)]
  MS --> A04[A04 MaskRefine: song tuyến + joint bilateral<br/>→ level/tile]
  A04 --> N14[N14 local adj]
  A04 --> N15[N15 retouch R01–R04]
  subgraph fallback
    SEG[Selfie Segmenter 2 lớp] --> CL[Skin cổ điển (mẫu từ landmark)]
  end
  CL -.Reduced/Basic.-> SUB
```

### 2.2 Cấp năng lực (capability)
| Cấp | Điều kiện | Lớp có | Ghi chú |
|---|---|---|---|
| **Full** | Multiclass qua gate + FaceSet có landmark | tất cả `MaskClass` | mặc định khi có approval |
| **Reduced** | Multiclass không khả dụng; Segmenter qua gate | `person` (Segmenter), `face_skin`/`body_skin` = person × skin cổ điển, mọi lớp polygon, teeth, under_eye | không `hair`, `clothes`, `others` |
| **Basic** | Không model parsing; có landmark | `face_skin` (cổ điển trong face_oval) + lớp polygon + teeth | không `body_skin` |
| **None** | Không model và không landmark | — | `face_parts` → `E_NO_FACE`; `person` → `E_MODEL_REQUIRED` |
- Ảnh không có mặt nhưng có Multiclass/Segmenter: cấp vẫn là Full/Reduced, `faces` rỗng, chỉ có lớp toàn cục từ model (ở Reduced chỉ có `person`, vì skin cổ điển cần mẫu từ mặt).
- Ánh xạ: param P02 `auto|full` → cấp cao nhất khả dụng, `lite` → tối đa Reduced. Sidecar P13: Full → `full`; Reduced/Basic → `lite`. `model` trong sidecar: id@ver của Multiclass (Full), Segmenter (Reduced), `classic@<impl_version>` (Basic).

Chọn cấp tự động theo REQ-M04-09; mỗi cấp có gate chất lượng + bias riêng trước khi được "áp tự động" (REQ-M04-14/15).

### 2.3 Suy luận Selfie Multiclass
- **Input** `[1,256,256,3]` f32 NHWC, chuẩn hóa `[0,1]` = v/255 (F03). **Output** `[1,256,256,6]`: lớp 0 background, 1 hair, 2 body-skin, 3 face-skin, 4 clothes, 5 others. Output là **xác suất đã softmax** (F03) → dùng trực tiếp; test kiểm tổng kênh = 1 ± 1e-3.
- **Lượt toàn ảnh (G):** analysis image (A01, cạnh 2048) **stretch** → 256² (co giãn không giữ tỉ lệ, như task MediaPipe — F03); xác suất `P_G[c]` 256² → bilinear theo toạ độ chuẩn hóa lên độ phân giải mask `W_m×H_m`.
- **Lượt ROI mặt (R_i):** với mặt i (≤ `ai.parsing.max_parse_faces`, mặc định 8, theo diện tích): tâm = trung điểm giữa tâm mắt và cằm dịch lên 0,1·face_h (để bao tóc), cạnh `S = 3,0·face_h`, xoay `−roll` để mặt thẳng; crop 256² qua `AnalysisSource::sample_affine` (mức pyramid ≥ 256 px — cho mặt nhỏ trong ảnh 61MP vẫn đủ chi tiết). Xác suất `P_Ri[c]` warp ngược về lưới mask (bilinear trên xác suất, **không** argmax trước).
- **Hợp nhất:** trọng số ROI `w_i(x) = smoothstep(1, 0.8, r_∞(x))` với `r_∞` = khoảng cách Chebyshev chuẩn hóa từ tâm ROI (1 ở biên) → 1 trong 80% trong, giảm cosine về 0 ở biên. `P[c] = (w_G·P_G[c] + Σ_i w_i·P_Ri[c]) / (w_G + Σ_i w_i)` với `w_G = 0,25` (ROI ưu thế ở vùng mặt). Sau đó renormalize Σ_c P[c] = 1.
- **Độ phân giải mask:** `W_m×H_m` = kích thước analysis space thu về cạnh dài `min(L_full, 4096)`; xác suất lưu f16 tạm thời, mask cuối R8.

### 2.4 Raster polygon (bộ phận mặt)
- Plane cục bộ theo mặt: vùng chữ nhật bao `face_oval` giãn 15%, độ phân giải sao cho `IOD_local = min(IOD_full, 256)` px (mặt lớn ở 61MP không tạo plane khổng lồ); lưu affine local→analysis.
- Anti-alias: scanline với **coverage 4×4 supersample** (16 mẫu) hoặc khoảng cách có dấu tới cạnh (SDF) → `α = clamp(0.5 − sd/px, 0, 1)`; chọn SDF (cũng dùng cho giãn/co/feather: `α = smoothstep(d+f, d−f, sd)`).
- Tham số theo IOD (đề xuất, hiệu chỉnh ở eval):
| Lớp | Giãn `d` | Feather `f` | Ghi chú |
|---|---|---|---|
| `eye_*` | +0,015·IOD | 0,010·IOD | bao lông mi sát mí |
| `iris_*` | 0 (tròn r_iris) ∩ `eye_*` | 0,006·IOD | mí che mống → giao với eye |
| `sclera_*` | `eye_*` − `iris_*` | — | R04 lòng trắng |
| `brow_*` | +0,020·IOD | 0,015·IOD | lông mày thưa ở đuôi |
| `lips_outer` → `lip_upper/lower` | +0,008·IOD | 0,008·IOD | tách theo đường khóe |
| `mouth_inner` | 0 | 0,005·IOD | |
| `nostrils` | +0,010·IOD | 0,008·IOD | |
| `under_eye_*` | dải 0,25·IOD dưới mí dưới | 0,05·IOD | R02 quầng thâm, rất mềm |
| protect (trừ khỏi da) | eye +0,03·IOD, brow +0,03, lips +0,02 | 0,015·IOD | 05_RETOUCH §2.1 "erode 3–5 px·scale" chuẩn hóa theo IOD |
- Landmark nằm ngoài ảnh/`cut_by_frame` → plane cắt theo ảnh, `confidence` giảm.

### 2.5 Ghép `face_skin` và các lớp toàn cục
```
P_fs   = JB(P[3])                       # face-skin đã tinh biên (§2.6)
P_bs   = JB(P[2])                       # body-skin
P_hair = JB(P[1])                       # tóc
P_cl   = JB(P[4]);  P_oth = JB(P[5])
# Reduced: P_fs = P_bs = JB(P_person · p_classic) (§2.7), P_hair = 0 · Basic: P_fs = JB(p_classic), P_hair = 0
protect = max(eye⊕, brow⊕, lips_outer⊕, mouth_inner, nostrils)       # từ polygon, mọi mặt
face_skin = P_fs · (1 − protect) · (1 − P_hair)
body_skin = P_bs · (1 − P_hair)
skin_all  = max(face_skin, body_skin)
# gán face_skin theo mặt: mỗi pixel thuộc mặt i có face_oval_i⊕0.15·face_w gần nhất (Voronoi có trọng số) → plane theo face_ref
```
- `neck` (Q10, theo mặt, cấp Full/Reduced): `body_skin ∩ band(cằm → cằm + 0,6·face_h, rộng = 1,1·face_w)`.

### 2.6 Tinh biên — joint bilateral
Dùng `JointBilateral` đã merge (`literaw-core::mask::refine`, SPEC-M01) sau trait `EdgeAwareSmoother`; cùng quyết định FTO với M01 Q6 và Q-P05-06 (RISK-018), nên không cài guided filter ở 1.0:
```
JB(p)(x) = Σ_y k(x,y)·p(y) / Σ_y k(x,y),  k = exp(−|x−y|²/(2σ_s²) − |I(x)−I(y)|²/(2σ_r²)),  |x−y|_∞ ≤ ⌈2σ_s⌉
```
- **Guide `I`:** ảnh trung tính Oklab 3 kênh (cùng biến đổi của A01: WB as-shot + gain A01, không tham số develop) → mask không đổi khi người dùng chỉnh màu. `σ_r = 0,04` (hằng `SIGMA_R` của M01).
- **Tham số (theo px mask; `fw` = face_w trong px mask; ảnh không mặt dùng `fw = 0,1·cạnh dài`; hiệu chỉnh ở T-M04-15):**
| Lớp | bán kính `r = 2σ_s` |
|---|---|
| face_skin, body_skin, clothes, others, person | clamp(0,02·fw, 4, 32) |
| hair | clamp(0,015·fw, 3, 24) |
- **A03 (mask res):** tính JB trên lưới 1/4 (r/4, tối đa 8 px), mọi lớp cùng `r` dùng chung trọng số `k`, chạy song song theo dải hàng; rồi nâng về mask res bằng đúng bước A04 dưới đây.
- **A04 (level/tile đích):** `α₀` = song tuyến từ plane tại `s_to_o(px)` (`CoordMap` M01, bọc `GeomMap` P10). Đích mịn hơn mask và plane là xác suất → `JB(α₀)` với guide ở độ phân giải đích, `σ_s` = 1 px mask (≈ 2,3 px L0 ở ảnh 61MP). Đích thô hơn mask → lấy mẫu từ mip box của plane, không JB. Plane polygon chỉ song tuyến (biên là hình học, không theo ảnh).
- **Tile:** halo = `⌈2σ_s⌉ + 1` px đích; mỗi pixel chỉ phụ thuộc toạ độ ảnh và guide nên tile = toàn khung (AC-M04-04).
- Kết quả là trung bình có trọng số nên luôn trong [0,1].

### 2.7 Skin cổ điển (fallback, REQ-M04-10)
1. Lấy mẫu pixel trong `skin_sample_patches` (2 má + trán) của mặt; loại 10% sáng nhất (bóng dầu/specular) và 10% tối nhất; chuyển Oklab.
2. `μ = mean(a,b)`, `Σ = cov(a,b) + λI` (λ = 1e-5, ổn định); `L_lo/L_hi = percentile(L, 5/95) ∓ 0,08`.
3. `d² = (c−μ)ᵀΣ⁻¹(c−μ)`; `p_color = exp(−0,5·d²/k²)` với `k = 2,5` (mềm); `p_L = smoothstep(L_lo−0,05, L_lo, L)·(1−smoothstep(L_hi, L_hi+0,05, L))`.
4. `p = p_color·p_L` → giới hạn không gian: `face_oval⊕0,1·face_w` ∪ `neck` hình học; trừ `protect`; JB (§2.6).
5. Không mẫu được (landmark thiếu) → YCbCr cố định (Chai & Ngan 1999: Cb 77–127, Cr 133–173) **chỉ** trong vùng hộp mặt, `confidence ≤ 0,5`.
6. Ánh sáng màu mạnh (neon, tungsten chưa cân trắng) → μ được lấy từ chính mặt nên thích nghi; ghi cờ khi `Σ` lớn bất thường (`det Σ` > ngưỡng → `low_confidence`).

### 2.8 Teeth & confidence
- **Teeth:** trong `mouth_inner`: `p_t = smoothstep(p40_L, p60_L, L) · (1 − smoothstep(0,04, 0,08, C)) · (1 − smoothstep(0,03, 0,06, a))` (Oklab, C = chroma, a = đỏ-lục) → mở/đóng hình thái 1 px local → feather 1 px local. Diện tích < 5% `mouth_inner` → `teeth` rỗng (REQ-M04-11).
- **Confidence plane:** `conf = mean_{α≥0.5}(max_c P[c]) · (1 − u) · q_face`, `u` = tỉ lệ pixel 0,3 < α < 0,7 trong vùng giãn (biên bất định), `q_face` = 0,7 nếu M03 cờ `occluded_partial|cut_by_frame|low_light`, 0,5 nếu `profile`, else 1. Polygon: `conf = presence_M03 · q_face`.

### 2.9 Chuyển đổi model
Dùng pipeline đã merge `models/scripts/{fetch_upstream,convert,fp16,parity,canary}.py` + `requirements.lock` (T-M02-15); không viết script riêng.
- **Multiclass:** đã có từ F03 (tf2onnx 1.17.0, opset 17, 0 op tùy biến, sha256 trong `models/models.lock.json`) → T-M04-01 chỉ nâng entry spike thành entry ship-candidate.
- **Segmenter** (`selfie_segmenter.tflite`, bản vuông 256²; không dùng bản landscape): tải nguồn chính thức, chuyển fp32, parity vs TFLite IoU ≥ 0,98; op không hỗ trợ → phân rã graph; không chuyển được → báo Tech Lead, cấp Reduced không ship (còn Basic).
- fp16 chỉ là file dev (`bundled:false`) tới khi qua gate parity GPU của M02.

## 3. Contracts
- `contracts/mask-format.md`, `contracts/parsing_types.rs`, `contracts/models.lock.m04.json`, `contracts/ipc-parsing.md`; phụ lục `appendix-track-b.md`.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit | Header/serialize `MaskSet` round-trip; ctx/key độc lập DevelopParams; tổng xác suất = 1/renorm; hợp nhất trọng số (proptest: Σ=1, ∈[0,1]); SDF raster (diện tích polygon chuẩn ±0,5%; AA đơn điệu); JB nhiều plane = `JointBilateral` M01 từng plane (≤ 1e-6); guide hằng → Gauss thường; mask hằng giữ nguyên; tile + halo = toàn khung bit-identical; lưới 1/4 vs đầy đủ (ΔIoU ≤ 0,005); skin Mahalanobis; teeth; confidence | TC-UNIT-PARSE-001…008 |
| Golden (accuracy) | IoU/mIoU, leakage, Boundary-F full-res, Reduced/Basic, teeth, bias Monk | TC-INT-AI-001, TC-GOLD-PARSE-001…006 |
| Integration | cấp năng lực theo gate; tile seam 61MP; cache khi kéo slider; low_confidence; CPU↔GPU; IPC + sidecar ref + tái tạo; riêng tư log/mạng; DML vs CPU (TC-INT-AI-002, khi lock bật DirectML) | TC-INT-PARSE-001…007, TC-INT-AI-002 |
| GPU parity | WGSL joint bilateral/upsample vs CPU tham chiếu: mean |Δα| ≤ 1/255, max ≤ 3/255 | TC-INT-PARSE-005 |
| Perf | §5 theo tier; mỗi mặt thêm; A04 preview/tile; cache hit | TC-PERF-PARSE-001…004 |
| E2E | chọn lớp mask bằng bàn phím, trạng thái cấp năng lực, low_confidence vi/en | TC-E2E-PARSE-001 |
- Golden ảnh mask (overlay) do Imaging/Retoucher duyệt (Constitution 4.4); không dùng ảnh người thật chưa release trong repo công khai (fixture tổng hợp/CC0).

## 5. Protocol đánh giá & dữ liệu (consent / model release)
### 5.1 Bộ dữ liệu (dùng chung hạ tầng với M03 §5)
| Bộ | Nội dung | Quy mô | Phân loại |
|---|---|---|---|
| `eval-parse-asian` | chân dung người Việt/Á (BLK-008 §8.4 #2), 15 Context Profile, nam/nữ, 18–70, makeup cô dâu, áo dài cổ cao, tóc búi/xoăn/nhuộm, kính, râu | **≥ 200 ảnh** (tối thiểu cho gate), mục tiêu 300 | RESTRICTED |
| `eval-parse-monk` | bổ sung Monk 1–2, 8–10 (Q6; nhóm n < 30 ghi "không đủ dữ liệu") | ≥ 30 người/nhóm | RESTRICTED |
| `eval-parse-hard` | che mặt, nghiêng 45–75°, ngược sáng, đèn vàng/neon, mặt nhỏ trong ảnh nhóm, trẻ em (đồng ý phụ huynh) | ≥ 80 ảnh | RESTRICTED |
| `eval-parse-teeth` | cười lộ răng / ngậm miệng | 50 + 20 | RESTRICTED |
| `fixture-parse-public` | ảnh tổng hợp/CC0 đã xác minh + mask vẽ tay | 20 | PUBLIC |
- **Nhãn** (07_TEST_DATA §4 danh sách lớp + mở rộng): face_skin, body_skin (gồm cổ), neck (riêng), hair, clothes, accessories (→ others), eyes (khe mắt), iris, brows, upper/lower lip, mouth_inner, teeth, nostrils, glasses. Polygon/brush trong **CVAT** (MIT) hoặc **Label Studio** (Apache-2.0) **tự host** (không cloud bên thứ ba). Tóc: nhãn **trimap** (fg/bg/unknown 8 px) + alpha ước lượng cho Boundary-F; IoU tóc tính trên fg ∪ (unknown ∩ α≥0,5).
- **Chất lượng nhãn:** 2 người độc lập trên 15% mẫu; inter-annotator IoU ≥ 0,90 (da) / ≥ 0,80 (mày, răng) — nhãn dưới ngưỡng → trọng tài. 30% ảnh gán từ đầu (không pre-label) để đo thiên lệch neo, như M03.
- **Monk:** 2 người gán độc lập (thang tham chiếu Monk CC BY 4.0 in màu chuẩn trên màn hình đã hiệu chuẩn); chênh > 1 mức → người thứ 3. Không suy Monk từ ảnh bằng model.
### 5.2 Đồng ý & pháp lý
- Model Release (`07_TEST_DATA` §5.1) phạm vi **"kiểm thử/đánh giá phần mềm nội bộ"** — đủ cho eval Track A; **không** dùng các ảnh này để huấn luyện (Track B cần release có tick riêng — phụ lục).
- Luật 91/2025/QH15 + NĐ 356/2025 (DEC-026; BLK-011): thông báo xử lý dữ liệu nhạy cảm, quyền rút (xóa ≤ 30 ngày, chạy lại báo cáo), lưu RESTRICTED mã hóa, runner tự host, báo cáo chỉ số tổng hợp, không ảnh mặt.
- **Cấm:** CelebAMask-HQ, LaPa, FaceSynthetics, iBugMask, FFHQ-derivatives làm bộ eval phân phối/benchmark công bố (NC/không rõ) — 02_LICENSE_MATRIX §3.
### 5.3 Chỉ số & quy trình
1. `literaw-eval parse --set … --capability full|reduced|basic --provider cpu|gpu`.
2. IoU mỗi lớp (α ≥ 0,5) trên **mask res** và **full-res** (sau A04); soft-IoU = Σmin(α,g)/Σmax(α,g); mIoU bộ phận; leakage = |{x ∈ GT_eye∪brow∪lip : face_skin(x) ≥ 0,5}| / |GT_eye∪brow∪lip|; Boundary-F với dung sai 2 px (full-res) và 1 px (mask res).
3. Bias: theo nhóm Monk (và lát cắt: ánh sáng, giới, tuổi, makeup) — ước lượng điểm + CI95 bootstrap theo người; gate và mục tiêu thiết kế theo REQ-M04-15 (DEC-031).
4. Báo cáo `reports/bias-m04-<date>.md` + `verification.md`; vượt ngưỡng → chặn bật tự động cấp tương ứng (không chặn brush tay).

## 6. Rollout
- Feature flag runtime `person_parsing` tắt ở bản phát hành tới khi có ít nhất một cấp đủ `approval` Legal (M03 landmark cũng cần `approval`) và đạt gate; áp tự động (R0x) chỉ bật cho cấp đã qua eval. Bản dev chạy Multiclass qua feature `dev-models` (M02).
- Quyết định **M-Beta**: (a) có approval Multiclass → Full; (b) không → Reduced, hoặc Basic nếu Segmenter cũng chưa có approval (BLK-008 §8.4 #1) + ghi release notes; cập nhật BLK-008 trạng thái (Mitigating khi Track A xong; Closed khi §8.4 #1–#3 đạt).
- Sidecar: tham chiếu mask theo REQ-P13-27…30; migration `face_parsing/[skin]` → `face_parts/[face_skin]` đã merge ở P13.
- Cache version theo `A03/A04 impl_version`.

## 7. Rủi ro & spike
| Rủi ro | Giảm thiểu |
|---|---|
| Không có xác nhận Multiclass | Cấp Reduced đã thiết kế, test, gate riêng; Track B v1.1 |
| Segmenter không chuyển được | Phân rã graph; không được → chỉ còn Basic (Multiclass đã chuyển xong ở F03) |
| Biên tóc thô (256²) | ROI mặt + joint bilateral + Boundary-F gate (chưa đo; không đạt → CHG đổi bộ lọc sau cùng trait); brush tinh (M01) |
| Bias da ngăm/ánh sáng màu | Gate Monk mọi cấp; skin cổ điển lấy mẫu theo mặt; A01 auto-exposure |
| Thời gian/VRAM tinh biên ở 4096 | Lưới 1/4, trọng số dùng chung; xử lý theo dải; CPU fallback |
| FTO joint bilateral (RISK-018) | Cùng hạng mục rà soát với M01 Q6; thay hiện thực sau trait `EdgeAwareSmoother` |
| Polygon lệch khi landmark sai | confidence từ M03; trừ protect có giãn; low_confidence chặn auto |
| Makeup môi nude ≈ màu da | Trừ polygon môi trước, không dựa màu |

## 5. Rollout — ánh xạ template
Xem mục «6. Rollout» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.

## 6. Rủi ro — ánh xạ template
Xem mục «7. Rủi ro & spike» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.
