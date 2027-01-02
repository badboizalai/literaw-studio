---
id: SPEC-M04
title: "Face/skin parsing Track A (DEC-004/BLK-008): MediaPipe Selfie Multiclass + polygon landmark (mắt/mày/môi/miệng) + tinh biên joint bilateral; fallback skin cổ điển; MaskSet contract cho R01–R06; mIoU theo lớp + bias Monk; Track B (phụ lục)"
status: Approved         # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.2
owner: AI/Retouch Engineer (A/R) · Imaging Lead (C — tinh biên, màu da) · Tech Lead (C — graph/mask atlas) · QA (C — eval/bias) · Legal (C — Multiclass xác nhận văn bản, dữ liệu sinh trắc) · PO (C — quyết định fallback trước M-Beta)
refs:
  fr: [FR-067, FR-068, FR-070, FR-078, FR-079, FR-080, FR-081, FR-084, FR-089, FR-097, FR-100, FR-128]
  us: [US-053, US-055, US-056, US-057, US-060, US-063, US-065]
  nfr: [NFR-011, NFR-018, NFR-021, NFR-025, NFR-034, NFR-045, NFR-046, NFR-064]
  adr: [ADR-006]
  dec: [DEC-001, DEC-004, DEC-007, DEC-019, DEC-021, DEC-026, DEC-030, DEC-031, DEC-032, DEC-033, DEC-040, DEC-052, DEC-067, DEC-068, DEC-069, DEC-072, DEC-151, DEC-158]
  risk: [RISK-004, RISK-005, RISK-006, RISK-007, RISK-013, RISK-018]
  blk: [BLK-002, BLK-007, BLK-008, BLK-011]
  depends: [SPEC-M02, SPEC-M03, SPEC-F03, SPEC-F04, SPEC-P02, SPEC-P10, SPEC-P11, SPEC-P13, SPEC-M01]
  consumers: [SPEC-R01, SPEC-R02, SPEC-R03, SPEC-R04, SPEC-R05, SPEC-R06, SPEC-M01, SPEC-L04]
---
# SPEC-M04 — Face/skin parsing Track A (giải BLK-008)

> Thuật ngữ: Concept Clarity §2 (**Mask** = bản đồ trọng số 0..1; Retouch; Guardrail), §4 (Beauty Quality Model). Hiến chương 1.3, 4.1–4.3, 7.1/7.4, 8.3, 9, 12.1. Quyết định ràng buộc: **DEC-004** (thay BiSeNet bằng MediaPipe Selfie Multiclass + polygon Face Landmarker), **DEC-021** (sidecar dùng `mediapipe-selfie-multiclass`), PROJECT_BRIEF v0.2 (Track A cho 1.0, Track B v1.1). Nguồn: `13-open-source/02_AI_MODEL_LICENSE_MATRIX.md` §3, §8 (BLK-008 DoD); `04_AI_SUBSYSTEM.md` §1, §7, §8; `05_RETOUCH_ENGINE.md` §1–4 (đọc kèm ghi chú DEC-004); `06-research/09_BEAUTY_STANDARDS_CONTEXT.md` §2, §4 (Monk, mục tiêu da); `08-qa/07_TEST_DATA_MANAGEMENT.md` §4–6.

## 1. Bối cảnh & mục tiêu
Retouch chân dung — lõi giá trị "đẹp chuẩn Á" — cần **mask bộ phận người** chính xác: da mặt (không dính mắt/mày/môi/lỗ mũi), da thân/cổ, tóc, quần áo, mắt (lòng trắng/mống), mày, môi trên/dưới, khoang miệng/răng, vùng dưới mắt. Model face-parsing phổ biến (BiSeNet/SegFormer trên CelebAMask-HQ, LaPa, FaceSynthetics…) **không dùng thương mại được** (BLK-008). Track A ghép: (1) **MediaPipe Selfie Multiclass 256×256** (6 lớp: background, hair, body-skin, face-skin, clothes, others) cho da/tóc/quần áo; (2) **polygon từ 478 landmark** (SPEC-M03) cho mắt/mày/môi/miệng/mống mắt; (3) **lọc giữ biên** (joint bilateral, dùng ảnh trung tính làm guide) để tinh biên ở độ phân giải cao; (4) **skin mask cổ điển** (thống kê màu da lấy mẫu theo landmark, YCbCr/Oklab) làm fallback khi model không có/không được phép. Kết quả là **`MaskSet`** — hợp đồng duy nhất mà R01–R06, M01 (combine) và L04 tiêu thụ; masks là **node đồ thị** (P02) độc lập tham số develop sáng tạo.

Người hưởng lợi: retoucher ảnh viện/cưới (mịn da không lem mắt môi, trắng răng không lem môi), photographer da ngăm/ánh sáng khó (mask không bỏ sót), Legal (chuỗi license sạch).

## 2. Phạm vi
- **Trong phạm vi:**
  - Entry lock + chuyển đổi ONNX cho `mediapipe-selfie-multiclass-256` (ship khi có xác nhận văn bản) và `mediapipe-selfie-segmenter` (fallback 2 lớp, BLK-008 §8.4 điều 1).
  - Chiến lược suy luận đa ROI (toàn ảnh + ROI mỗi mặt) + hợp nhất xác suất; ảnh 24–61MP.
  - Raster polygon landmark (anti-alias, giãn/feather theo IOD) cho 15+ lớp bộ phận; trừ vùng bảo vệ khỏi da mặt.
  - Tinh biên bằng **joint bilateral** sau trait `EdgeAwareSmoother` (đã merge ở `literaw-core::mask::refine`, SPEC-M01): ở độ phân giải mask và sau khi **nâng độ phân giải** lúc render/export (CPU tham chiếu + WGSL).
  - Heuristic răng, vùng dưới mắt; điểm tin cậy mỗi mask; cấp năng lực (Full/Reduced/Basic/None).
  - Fallback skin cổ điển; bộ kiểm bias riêng cho fallback.
  - Hợp đồng `MaskSet` (lớp, định dạng R8, không gian toạ độ, độ phân giải, lưu cache), node `A03 PersonParsing`, `A04 MaskRefine`, tham chiếu sidecar, IPC `mask_ai_generate{task:'face_parts'|'person'}`.
  - Đánh giá: IoU/mIoU theo lớp, Boundary-F, leakage, bias theo Monk, protocol dữ liệu có model release. Kế hoạch **Track B** (phụ lục `appendix-track-b.md`).
- **Ngoài phạm vi (Out of scope):**
  - Thuật toán retouch dùng mask (R01–R06), combine/brush/overlay mask (M01), subject/sky (M05).
  - Huấn luyện model face-parsing riêng (Track B — v1.1, chỉ kế hoạch ở phụ lục); MediaPipe Hair Segmenter (YELLOW, chưa kiểm); EasyPortrait (Track C, cần Legal).
  - BiSeNet/SegFormer weights công khai (cấm — BLK-008 §8.3); mọi dataset NC (CelebAMask-HQ, LaPa, FaceSynthetics, iBugMask) kể cả để eval phân phối.
  - Nhận dạng danh tính, phân loại chủng tộc/giới/tuổi; Monk chỉ dùng cho **kiểm thử công bằng** và mặc định tham số (09_BEAUTY §1.x), không suy luận từ ảnh người dùng.
  - Makeup AI, đổi màu tóc AI.
  - **Hoãn (không cần cho v1):** guided filter/fast guided upsampling (chỉ xét lại qua CHG khi Legal đóng RISK-018); Track B (v1.1, Q12); fp16/DirectML cho model parsing tới khi qua gate parity của M02 (chỉ là dữ liệu lock, không cần CHG).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-M04-01 | Ubiquitous | Hệ thống SHALL chỉ dùng model parsing qua `ModelRegistry`/`LicenseGate` (M02); `mediapipe-selfie-multiclass-256` SHALL chỉ `ship: true` khi `approval` có link **xác nhận bằng văn bản** của Google cho file Multiclass (issue #6425 hoặc email) — nếu chưa có trước M-Beta, bản phát hành SHALL dùng cấp Reduced (Selfie Segmenter 2 lớp + skin cổ điển). `mediapipe-selfie-segmenter` cũng SHALL giữ `ship: false` tới khi chủ dự án, hoặc người được ủy quyền, chấp nhận rủi ro dataset bằng văn bản (đã có tới 2027-07-02, CHG-0116); chưa có hoặc hết hạn thì bản phát hành dùng cấp Basic. | BLK-008 §8.4, DEC-004, Constitution 8.3 |
| REQ-M04-02 | Event | WHEN cần `MaskSet` cho một ảnh có `FaceSet` (M03), hệ thống SHALL chạy Selfie Multiclass (a) một lượt toàn ảnh analysis (**stretch** 256², không letterbox — F03 `inference-backend.md` §3) và (b) một lượt cho mỗi mặt có landmark (tối đa `ai.parsing.max_parse_faces`, mặc định 8, khoảng 1–16 — REQ-P02-31, DEC-158) trên ROI vuông xoay về thẳng (roll), cạnh = 3,0 × `face_h` (bao tóc, cổ, vai), rồi hợp nhất **xác suất** theo trọng số feather của ROI. | 04_AI §1, plan §2.3 |
| REQ-M04-03 | Ubiquitous | Hệ thống SHALL raster polygon từ landmark (vùng có tên của `SPEC-M03/contracts/landmark-regions.md`) với anti-alias (coverage ≥ 16 mẫu/pixel), giãn/co và feather tính theo **IOD** (không theo pixel) để kết quả tương đương ở mọi độ phân giải. | 05_RETOUCH §2.1, §4 |
| REQ-M04-04 | Ubiquitous | `face_skin` SHALL = refine(P_face_skin) × (1 − max(eye⊕d_e, brow⊕d_b, lips_outer⊕d_l, mouth_inner, nostrils, hair_refined)) với d_* theo IOD (plan §2.5); mắt/mày/môi SHALL không dính vào da: leakage ≤ 1% diện tích nhãn mắt/môi/mày (alpha ≥ 0,5). | FR-067, FR-078, 05_RETOUCH §2.1 edge-protect |
| REQ-M04-05 | Ubiquitous | Mọi mask xác suất (da, tóc, quần áo, thân) SHALL được tinh bằng **joint bilateral** sau trait `EdgeAwareSmoother` (M01), guide = ảnh analysis A01 đổi sang Oklab (không phụ thuộc develop), σ không gian tính theo `face_w`/cạnh ảnh (plan §2.6); hệ thống SHALL **không** dùng guided filter ở 1.0 (RISK-018). | 04_AI §1, BLK-008 §8.2 #3, DEC-040, DEC-067, SPEC-M01 Q6, Q-P05-06 |
| REQ-M04-06 | Event | WHEN render ở mức preview hoặc export full-res theo tile, node `A04 MaskRefine` SHALL lấy mẫu song tuyến mask từ độ phân giải mask lên đích, rồi (chỉ với plane xác suất, khi đích mịn hơn mask) áp joint bilateral với guide trung tính ở độ phân giải đích, σ_s = 1 px mask; giá trị mỗi pixel SHALL chỉ phụ thuộc toạ độ ảnh (không phụ thuộc tile), với halo đủ để **không lộ đường nối tile** (ΔE2000 max ≤ 0,1 tại biên tile sau áp R01 lên mask). | TC-INT-PIPE-009, NFR-018 |
| REQ-M04-07 | Ubiquitous | `MaskSet` SHALL theo `contracts/mask-format.md`: R8 tuyến tính (0..255 ↔ 0..1), không gian **analysis space** = khung O của `GeomMap` P10 (đã khử méo + áp orientation, trước phối cảnh/crop — M03 Q8), lớp toàn cục ở độ phân giải mask (cạnh dài = min(cạnh gốc, 4096)), lớp bộ phận mặt ở **plane cục bộ theo mặt** (IOD cục bộ = min(IOD gốc, 256) px) + affine đặt vị trí; mỗi plane có `confidence` và `source` (`multiclass`\|`segmenter`\|`polygon`\|`classic`\|`heuristic`). | 04_AI §7, P02 mask atlas |
| REQ-M04-08 | Ubiquitous | Hệ thống SHALL tính `confidence ∈ [0,1]` mỗi plane (trung bình max-prob trong vùng, phạt tỉ lệ pixel biên bất định, phạt cờ chất lượng M03); IF `confidence` < 0,6 THEN `MaskSet` SHALL đánh dấu `low_confidence` và consumer (R0x) SHALL không áp tự động (chỉ gợi ý brush). | 04_AI §8 |
| REQ-M04-09 | State | WHILE model Multiclass không khả dụng (thiếu, bị chặn bởi gate, thu hồi, hoặc runtime lỗi không phục hồi), hệ thống SHALL hạ cấp năng lực: **Reduced** (Selfie Segmenter 2 lớp × skin cổ điển → face/body skin; không `hair`/`clothes` riêng) → **Basic** (landmark + skin cổ điển → `face_skin` + bộ phận polygon) → **None** (không model và không landmark: không mask người); `MaskSet.capability` SHALL phản ánh cấp và UI SHALL hiển thị tính năng nào bị tắt. Param `ai.parsing.capability` (P02): `auto`/`full` = cấp cao nhất khả dụng, `lite` = tối đa Reduced. | BLK-008 §8.2 #4, §8.4 #1, REQ-P02-31 |
| REQ-M04-10 | Ubiquitous | Skin cổ điển SHALL lấy mẫu màu từ `skin_sample_patches` (má trái/phải, trán) của **chính mặt đó**, ước lượng mô hình Gauss (μ, Σ) trên (a,b) Oklab + khoảng L, tính xác suất Mahalanobis mềm, giới hạn trong `face_oval` giãn + vùng cổ hình học; ngưỡng YCbCr cố định (Cb∈[77,127], Cr∈[133,173]) SHALL chỉ dùng khi không lấy mẫu được và SHALL đặt `confidence ≤ 0,5`. | BLK-008 §8.2 #4, Constitution 7.4 |
| REQ-M04-11 | Ubiquitous | Mask `teeth` SHALL là heuristic trong `mouth_inner`: pixel sáng (L ≥ p40 của khoang miệng), chroma thấp, hue vàng–trung tính, loại vùng a* cao (lưỡi/lợi); `source = heuristic`; R04 SHALL không làm trắng nếu diện tích teeth < 5% `mouth_inner`. | 05_RETOUCH §4, FR-100 |
| REQ-M04-12 | Ubiquitous | `MaskSet` SHALL được cache qua `AiCachePort` (M02 `AiResultCache`) với khóa `analysis_key(A03, params_hash(ai.parsing), analysis_ctx_hash, model@version[])` (REQ-P02-26; không chứa provider — DEC-069). `MaskSet` SHALL ghi `faceset_hash` = blake3 của `FaceSet` đầu vào; IF `faceset_hash` đọc từ cache khác `FaceSet` hiện tại (vd. vừa bật "Ảnh nhóm") THEN SHALL coi là miss, tính lại và ghi đè. Chỉnh tham số develop SHALL không làm tính lại `A03`; `A04` dùng `mask_key(A04, key A03, class, face_idx, level, roi)`. | REQ-M02-20, REQ-P02-12, REQ-P02-26, DEC-033 |
| REQ-M04-13 | Ubiquitous | Kết quả SHALL xác định: CPU fp32 (mặc định, DEC-052) bit-identical giữa lần chạy; mọi provider/precision khác được bật trong lock so với CPU fp32: IoU mỗi lớp ≥ 0,98 và mean |Δα| ≤ 2/255 trong dải biên. NFR-034 không áp cho mask AI (DEC-033). | DEC-033, DEC-052, F03 AC-F03-04 |
| REQ-M04-14 | Ubiquitous | Chất lượng SHALL đạt bảng §5 trên bộ eval (plan §5) ở cấp Full; cấp Reduced/Basic SHALL được đo và công bố, không cần đạt ngưỡng Full nhưng SHALL đạt ngưỡng tối thiểu "ship floor" để bật tự động. | FR-067, FR-078, DEC-032, BLK-008 §8.4 #2 |
| REQ-M04-15 | Ubiquitous | Hệ thống SHALL kiểm thử công bằng theo **Monk Skin Tone (10 mức, gộp nhóm 1–3, 4–5, 6–7, 8–10)** cho mọi cấp năng lực được ship. Gate (DEC-031): chênh IoU mỗi lớp giữa các nhóm ≤ 5 điểm % **và** mọi nhóm có n ≥ 30 người tự đạt ship floor §5; vượt → chặn bật tự động cấp đó (Gate G-AI). Mục tiêu thiết kế: `face_skin` và `skin_all` ≤ 3 điểm %; vượt mục tiêu → mở issue, QA + PM ký. Nhóm n < 30 ghi "không đủ dữ liệu", không tính là đạt. | Constitution 7.4, DEC-031, 07_TEST_DATA §4, 09_BEAUTY §1 |
| REQ-M04-16 | Event | WHEN `mask_ai_generate{sessionId, task:'face_parts'\|'person', options:{classes[], faceRef?}}` được gọi, hệ thống SHALL trả `{jobId}` (JobKind `ai`) hoặc kết quả ngay khi có cache; khi xong SHALL phát `job://done` với `summary.kind = "ai.mask"` (DEC-068; không event `ai://` mới) chứa `maskId, classes, capability, lowConfidence`; mask SHALL lưu trong sidecar dạng **tham chiếu** (`type:'ai'`, `ai{task, classes, model, capability, maskset_hash}`, `face_ref` cùng cấp với `ai`), không nhúng pixel. Thiếu `faceRef` với `face_parts` → mặt lớn nhất. | 05_API_CONTRACTS §6, 04_AI §7, REQ-P13-28, DEC-021, DEC-030, DEC-068, DEC-151 |
| REQ-M04-17 | Unwanted | IF ảnh không có mặt có landmark THEN `face_parts` SHALL trả `E_NO_FACE`; `person` (da thân/tóc/quần áo toàn ảnh) SHALL vẫn chạy được khi có Multiclass hoặc Segmenter; IF không có model nào THEN `person` SHALL trả `E_MODEL_REQUIRED`. | REQ-M03-09 |
| REQ-M04-18 | Ubiquitous | Mask, xác suất, polygon SHALL chỉ tồn tại cục bộ (bộ nhớ, cache AI, GPU); không log toạ độ/thống kê màu da cá nhân; không gửi mạng/telemetry/crash. | Constitution 1.3–1.4, BLK-011 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-M04-01** (REQ-M04-01, REQ-M04-09)
  - Given lock có Multiclass `ship:false` (chưa xác nhận) và Segmenter `ship:true`, When build release chạy `face_parts` trên ảnh chân dung, Then `capability = Reduced`, `hair`/`clothes` không có, UI ghi "Tách tóc chưa khả dụng trong phiên bản này"; Given cả hai `ship:false`, Then `capability = Basic`; Given Multiclass có `approval` hợp lệ, Then `capability = Full`.
  - Kiểm chứng: TC-INT-PARSE-001
- **AC-M04-02** (REQ-M04-02, REQ-M04-05, REQ-M04-14)
  - Given bộ eval chân dung (plan §5, ≥ 200 ảnh có nhãn người Á — BLK-008 §8.4 #2), When chạy cấp Full trên CPU fp32 và mọi provider được bật, Then IoU `face_skin` ≥ 0,90, `skin_all` ≥ 0,88, các lớp còn lại đạt bảng §5.
  - Kiểm chứng: TC-INT-AI-001, TC-GOLD-PARSE-001
- **AC-M04-03** (REQ-M04-03, REQ-M04-04)
  - Given nhãn mắt/mày/môi, When đo leakage, Then ≤ 1% pixel nhãn mắt/mày/môi có alpha `face_skin` ≥ 0,5; viền lông mi và viền môi không nằm trong `face_skin` ≥ 0,5 (kiểm bằng dải 2 px quanh nhãn).
  - Kiểm chứng: TC-GOLD-PARSE-002
- **AC-M04-04** (REQ-M04-06)
  - Given ảnh 61MP export tile 1024² và full-frame tham chiếu, When áp mịn da R01 (mock áp đơn giản `L' = L·(1−0,1·α)`) qua mask đã upsample, Then ΔE2000 max ≤ 0,1 tại biên tile; Boundary-F (2 px) của mask full-res so nhãn full-res ≥ 0,80 cho `hair`, ≥ 0,85 cho `face_skin`.
  - Kiểm chứng: TC-INT-PARSE-002, TC-GOLD-PARSE-003
- **AC-M04-05** (REQ-M04-07, REQ-M04-12)
  - Given ảnh đã có `MaskSet` cache, When kéo exposure/HSL/LUT 50 lần, Then `A03` không chạy lại (span = 0); file cache đọc lại cho `MaskSet` bit-identical; header `LRMK` + version đúng `mask-format.md`; When `FaceSet` đổi (bật "Ảnh nhóm"), Then `A03` tính lại đúng 1 lần.
  - Kiểm chứng: TC-UNIT-PARSE-001, TC-INT-PARSE-003
- **AC-M04-06** (REQ-M04-08)
  - Given ảnh mặt bị che 50% (tay/khẩu trang) hoặc ánh sáng rất yếu, When parse, Then plane liên quan `low_confidence = true` và `ret_apply_auto` không áp mịn da tự động lên mặt đó (trả gợi ý brush).
  - Kiểm chứng: TC-INT-PARSE-004
- **AC-M04-07** (REQ-M04-10, REQ-M04-15)
  - Given cấp Basic (skin cổ điển) trên bộ eval, When đo, Then IoU `face_skin` ≥ 0,80 (ship floor Basic) và gate bias REQ-M04-15 đạt; nếu không đạt → cấp Basic chỉ dùng làm "gợi ý mask" có nhãn cảnh báo, không áp tự động.
  - Kiểm chứng: TC-GOLD-PARSE-004
- **AC-M04-08** (REQ-M04-11)
  - Given 50 ảnh cười lộ răng có nhãn răng, When parse, Then IoU `teeth` ≥ 0,70 (ship floor) và 0 trường hợp mask răng lan ra môi > 2% diện tích môi; ảnh ngậm miệng → diện tích `teeth` < 5% `mouth_inner` → R04 không làm trắng.
  - Kiểm chứng: TC-GOLD-PARSE-005
- **AC-M04-09** (REQ-M04-13)
  - Given cùng ảnh, When chạy CPU 2 lần và provider GPU được bật (nếu có), Then CPU bit-identical; GPU vs CPU IoU mỗi lớp ≥ 0,98, mean |Δα| ≤ 2/255 trong dải biên.
  - Kiểm chứng: TC-UNIT-PARSE-002, TC-INT-PARSE-005
- **AC-M04-10** (REQ-M04-15)
  - Given bộ eval phân nhóm Monk (n ≥ 30 người/nhóm hoặc ghi "không đủ dữ liệu"), When chạy cấp Full, Then chênh IoU mọi lớp ≤ 5 điểm % và mỗi nhóm n ≥ 30 đạt ship floor (gate DEC-031); báo cáo thêm mục tiêu ≤ 3 điểm % cho `face_skin`/`skin_all` và CI95 bootstrap.
  - Kiểm chứng: TC-GOLD-PARSE-006
- **AC-M04-11** (REQ-M04-16, REQ-M04-17)
  - Given ảnh 2 mặt, When `mask_ai_generate{task:'face_parts', classes:['face_skin','lips'], faceRef: mặt 2}`, Then `job://done{summary.kind:"ai.mask"}` với đúng mặt 2; sidecar chứa tham chiếu (không pixel); mở lại ảnh trên máy khác (cache trống) → mask tái tạo IoU ≥ 0,98 với bản gốc; ảnh phong cảnh không người → `face_parts` trả `E_NO_FACE`, `person` trả mask rỗng hợp lệ.
  - Kiểm chứng: TC-INT-PARSE-006
- **AC-M04-12** (REQ-M04-18)
  - Given log `trace` + crash bundle giả lập + proxy đếm mạng, When parse 20 ảnh, Then 0 byte mạng, log không có toạ độ polygon/μ màu da/đường dẫn đầy đủ.
  - Kiểm chứng: TC-INT-PARSE-007

## 5. Ngân sách phi chức năng
Mục tiêu chấp nhận (Q3): đường CPU dựa trên số đo F03 (Multiclass một lượt p95 23–40 ms Ryzen, 108–131 ms Xeon/EPYC CI), đường GPU xác nhận ở T-M04-13; lệch → CHG. Thời gian **M04 riêng** (không gồm M03), session ấm, p95, ảnh có 1 mặt; độ phân giải mask = min(cạnh dài, 4096).
| Chỉ số | Tier A GPU | Tier B GPU | Tier C (iGPU) | CPU (Tier B CPU) | TC |
|---|---|---|---|---|---|
| Multiclass toàn ảnh + 1 ROI mặt (2 lượt 256²) | ≤ 10 ms | ≤ 30 ms | ≤ 70 ms | ≤ 200 ms | TC-PERF-PARSE-001 |
| Hợp nhất + upsample xác suất + polygon raster | ≤ 25 ms | ≤ 60 ms | ≤ 150 ms | ≤ 400 ms | TC-PERF-PARSE-001 |
| Tinh biên joint bilateral (mask res 4096) | ≤ 30 ms | ≤ 80 ms | ≤ 250 ms | ≤ 900 ms | TC-PERF-PARSE-001 |
| **Tổng `A03`, 24MP** | **≤ 80 ms** | **≤ 200 ms** | **≤ 500 ms** | **≤ 1,6 s** | TC-PERF-PARSE-001 |
| Tổng `A03`, 61MP | ≤ 100 ms | ≤ 250 ms | ≤ 600 ms | ≤ 2,0 s | TC-PERF-PARSE-001 |
| Mỗi mặt thêm (ROI + polygon) | +8 ms | +20 ms | +50 ms | +150 ms | TC-PERF-PARSE-002 |
| `A04` upsample preview (fit-screen) | ≤ 2 ms | ≤ 4 ms | ≤ 10 ms | ≤ 30 ms | TC-PERF-PARSE-003 |
| `A04` export, mỗi tile 1024² | ≤ 2 ms | ≤ 4 ms | ≤ 10 ms | ≤ 40 ms | TC-PERF-PARSE-003 |
| Cache hit `MaskSet` | ≤ 10 ms (giải nén zstd) | | | | TC-PERF-PARSE-004 |
- **Tổng M03 + M04 ≤ NFR-011**: Tier B ≤ 0,3 s (≪ 2 s), CPU ≤ 1,9 s (≪ 8 s) cho 24MP 1 mặt — còn dư cho M05.
- **VRAM:** Multiclass resident ≤ 200 MB (fp32; F03 đo cả 3 model 214–301 MB, chưa tách từng model → đo ở T-M04-13); buffer tinh biên đỉnh ≤ 200 MB (tính ở 1/4 độ phân giải khi bán kính lớn) — trong `ai_budget` (M02) và NFR-018. **RAM CPU:** đỉnh ≤ 300 MB ở 61MP. **Cache đĩa:** `MaskSet` nén ≤ 4 MB/ảnh điển hình.
- **Kích thước model:** chỉ bundle fp32: Multiclass 16,45 MB (F03) + Segmenter (ghi khi chuyển đổi); bundled Track A tổng ≤ 25 MB (M02 Q4).
- **Chất lượng (bộ eval plan §5, nhãn người; IoU nhị phân hóa α ≥ 0,5; JB = joint bilateral; ngưỡng thay FR-067/TC-INT-AI-001 theo DEC-032):**
| Lớp | Nguồn chính (Full) | Mục tiêu | Ship floor (bật tự động) | Nguồn ngưỡng |
|---|---|---|---|---|
| `face_skin` | Multiclass ROI + trừ polygon + JB | ≥ 0,90 | ≥ 0,85 | BLK-008 §8.4 #2; TC-INT-AI-001 (skin ≥ 0,90) |
| `skin_all` (mặt+cổ+thân) | Multiclass + JB | ≥ 0,88 | ≥ 0,85 | FR-078 |
| `body_skin` (gồm cổ) | Multiclass + JB | ≥ 0,85 | ≥ 0,80 | FR-067 |
| `hair` | Multiclass ROI + JB | ≥ 0,85 | ≥ 0,80 | FR-067; TC-INT-AI-001 |
| `clothes` | Multiclass | ≥ 0,85 | ≥ 0,75 | FR-067 |
| `eye_l/r` (khe mắt) | polygon | ≥ 0,85 | ≥ 0,75 | FR-067; TC-INT-AI-001 (eyes ≥ 0,75) |
| `iris_l/r` | polygon (tròn) ∩ eye | ≥ 0,85 | ≥ 0,75 | FR-067 |
| `brow_l/r` | polygon | ≥ 0,85 | ≥ 0,65 | FR-067 (Q4) |
| `lip_upper` ∪ `lip_lower` | polygon | ≥ 0,85 | ≥ 0,80 | FR-067; TC-INT-AI-001 (lips ≥ 0,80) |
| `mouth_inner` | polygon | ≥ 0,80 | ≥ 0,70 | — |
| `teeth` | heuristic | ≥ 0,85 | ≥ 0,70 | FR-067 (Q4) |
| mIoU bộ phận mặt (eye, iris, brow, lips, mouth_inner) | | ≥ 0,85 | ≥ 0,75 | — |
| Leakage mắt/mày/môi → `face_skin` | | ≤ 1% | ≤ 2% | FR-067 |
| Boundary-F 2px `hair` / `face_skin` (full-res) | | ≥ 0,80 / ≥ 0,85 | ≥ 0,70 / ≥ 0,80 | — |
| Bias: chênh IoU `face_skin`, `skin_all` / lớp khác giữa nhóm Monk | | ≤ 3 / ≤ 5 điểm % | ≤ 5 điểm % mọi lớp + mỗi nhóm n ≥ 30 đạt ship floor | DEC-031 (Q5) |
| Cấp Reduced / Basic `face_skin` | | ≥ 0,85 / ≥ 0,80 | như mục tiêu | — |

## 6. UX, i18n, tooltip, hướng dẫn
- **Key hiện có:** `edit.mask.person_skin`, `edit.mask.person_hair`. **Key mới (DEC-007):** `edit.mask.person_face_skin`, `edit.mask.person_body_skin`, `edit.mask.person_eyes`, `edit.mask.person_iris`, `edit.mask.person_brows`, `edit.mask.person_lips`, `edit.mask.person_teeth`, `edit.mask.person_clothes`, `edit.mask.person_under_eye` — mỗi key đủ `{label,tooltip_short,tooltip_long,guide_anchor}`. Chuỗi trạng thái không tooltip (cùng nhóm với M01): `common.mask.{ai_capability_full, ai_capability_reduced, ai_capability_basic, ai_capability_none, ai_low_confidence}`. `edit.mask.person_skin` = lớp `skin_all`.
- **Tooltip mẫu:** `edit.mask.person_lips.tooltip_short` = "Chọn môi bằng AI để tô màu hoặc chỉnh riêng." (≤ 80 ký tự). `tooltip_long`: khi nào dùng (tô môi, giảm bóng môi), mẹo (tinh viền bằng Trừ với cọ mềm), giới hạn (môi bị tay/che không chính xác).
- **Sổ hướng dẫn:** `05-mask-chinh-cuc-bo#mask-ai` (đã có) và 3 anchor mới thêm ở T-M04-11: `#mask-bo-phan-nguoi` (bảng lớp, ví dụ ảnh tổng hợp), `#khi-mask-chua-chinh-xac`, `#che-do-co-ban` (giải thích cấp năng lực); dẫn sang `13-ai-va-quyen-rieng-tu#mo-hinh-ai`.
- **Rào chắn thẩm mỹ:** M04 không đổi pixel nhưng quyết định vùng tác động → bảo vệ mắt/mày/môi/tóc khỏi làm mịn là **mặc định không tắt được ở chế độ 1-click** (Constitution 7.1); hiển thị `low_confidence` thay vì áp im lặng (7.3/7.4). Văn bản không gắn tông da với "đẹp/xấu" (09_BEAUTY §2.3).
- **A11y:** danh sách lớp mask chọn được bằng bàn phím; overlay (M01, phím O) không chỉ dựa màu; trạng thái cấp năng lực có văn bản.

## 7. Dữ liệu & hợp đồng
- `contracts/mask-format.md` — `MaskSet`, lớp, R8, không gian, độ phân giải, header `LRMK`, mapping consumer R01–R06/M01, node `A03`/`A04`, sidecar.
- `contracts/parsing_types.rs` — trait `FaceParser`, `PersonSegmenter`, `PolygonRasterizer`, `ClassicSkinModel`, `PersonParsingService`, `MaskRefine`; struct `MaskSet`, `MaskPlane`, `MaskClass`, `Capability`.
- `contracts/models.lock.m04.json` — entry v2 Multiclass + Segmenter.
- `contracts/ipc-parsing.md` — `mask_ai_generate`, `ai_parsing_capability`, `job://done{summary.kind:"ai.mask"}`, sidecar mask ref.
- `appendix-track-b.md` — kế hoạch dataset & huấn luyện Track B (v1.1).

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** M03 (`FaceSet`, regions), M02 (runtime/gate/cache), F03 (Multiclass đã chuyển ONNX, 0 op tùy biến; Segmenter chuyển ở T-M04-01), P02 (node A03/A04 đã khai báo trong registry), P11 (pyramid, tile export, mask atlas), M01 (Mask enum, combine), P13 (sidecar tham chiếu), Legal (xác nhận Multiclass; dữ liệu sinh trắc — Luật 91/2025 + NĐ 356/2025), BLK-002 (ảnh eval có release).
- **Rủi ro:** Google không trả lời văn bản cho Multiclass trước M-Beta → Reduced (mất tách tóc/quần áo); Multiclass 256² thô ở biên tóc/viền hàm → joint bilateral + ROI mặt (chưa đo; không đạt Boundary-F → CHG); dataset Multiclass không công bố → bias da ngăm/Á chưa biết (đo bằng gate); landmark sai (mặt nghiêng/che) → polygon lệch → leakage; skin cổ điển thiên lệch tông da/ánh sáng màu (đèn vàng, neon) → chỉ fallback có gate; trang điểm đậm (môi nude ≈ màu da) làm skin cổ điển ăn vào môi → trừ polygon trước; joint bilateral vẫn nằm trong rà soát FTO RISK-018 (như M01 Q6).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q1 — **Xác nhận bằng văn bản** license weights Selfie Multiclass. → **Không chặn duyệt spec.** Multiclass giữ `ship:false` tới khi có xác nhận của Google cho đúng file này (model card ghi Apache-2.0 mà F03 đã lưu không thay được). Không có trước M-Beta → **1.0 phát hành cấp Reduced, chấp nhận không có tách tóc/quần áo AI**; nếu Segmenter không có `approval` còn hạn → cấp Basic (REQ-M04-01/09). Segmenter được chấp nhận theo ủy quyền của chủ dự án 2027-01-02, hết hạn 2027-07-02 (CHG-0116). Theo dõi ở T-M04-01, T-M04-15.
- [x] Q2 — Chuyển đổi Multiclass. → **Đóng theo SPEC-F03 (Approved):** 0 op tùy biến, opset 17; input `[1,256,256,3]` NHWC **stretch** 256², chuẩn hóa `[0,1]`; output `[1,256,256,6]` **đã softmax**; parity fp32 IoU ≥ 0,99994. fp16 trên DirectML làm lớp `others` còn 0,94–0,95 < 0,97 ⇒ **fp32 mặc định**, fp16 `bundled:false` (DEC-052). Segmenter chưa có trong F03 → chuyển + parity ở T-M04-01.
- [x] Q3 — Ngân sách §5. → Giữ làm **mục tiêu chấp nhận**: CPU theo số F03; GPU và VRAM từng model đo ở T-M04-13; lệch → CHG (cách làm như CHG-0032 Q2). Sửa VRAM Multiclass 80 → 200 MB vì F03 đo 3 model 214–301 MB. CPU luôn chạy nền + cache (DEC-033, DEC-052).
- [x] Q4 — Ngưỡng FR-067. → **Đóng theo DEC-032:** ngưỡng §5 của spec này thay FR-067 và TC-INT-AI-001. Giữ mục tiêu 0,85 và ship floor thấp hơn cho `brow` 0,65, `teeth` 0,70. Cập nhật chữ trong SRS/kế hoạch test để đợt đồng bộ tài liệu.
- [x] Q5 — Ngưỡng bias. → **Theo DEC-031** (như CHG-0032 Q10): gate ≤ 5 điểm % mọi lớp **và** mỗi nhóm n ≥ 30 tự đạt ship floor; ≤ 3 điểm % cho `face_skin`/`skin_all` là mục tiêu thiết kế, vượt thì mở issue, QA + PM ký.
- [x] Q6 — Bộ eval ≥ 200 ảnh người Á + Monk cực trị. → **Không chặn duyệt spec**, thực hiện ở T-M04-14, dùng chung ảnh có release với M03 (T-M03-13). Nhóm n < 30 ghi "không đủ dữ liệu", không pass ngầm. Cấp nào chưa qua eval thì mask chỉ dùng khi người dùng tự tạo, **áp tự động tắt** (REQ-M04-14/15).
- [x] Q7 — Node A03/A04. → **Đóng:** SPEC-P02 Approved (REQ-P02-23…32), `A03 PersonParsing` và `A04 MaskRefine` đã khai báo trong `literaw-core::graph::registry`, `/ai/parsing/*` → A03 đã merge; M04 chỉ hiện thực executor. Atlas "1/2 res R8" không còn: M01 Q4 chọn raster theo level/tile, plane AI giữ R8 (REQ-M01-03) lấy qua `mask_at`.
- [x] Q8 — NFR-034 với mask AI. → **Đóng theo DEC-033:** NFR-034 chỉ áp cho pipeline không AI; mask AI tính một lần, cache, giữa provider IoU ≥ 0,98 (REQ-M04-13). Không cần ADR riêng.
- [x] Q9 — Tham chiếu sidecar. → **Đóng:** SPEC-P13 Approved (REQ-P13-27…30, DEC-151), migrate đã merge. `capability` trong sidecar chỉ nhận `full|lite|cpu`: M04 ghi Full → `full`, Reduced/Basic → `lite`, không ghi `cpu`. `AiRef` đã merge (M01) thiếu trường `capability` mà schema P13 bắt buộc → T-M04-10 mở CHG cộng thêm cho SPEC-M01 trước khi code.
- [x] Q10 — Lớp `neck`. → **Theo đề xuất:** `neck` theo mặt = `body_skin` ∩ dải dưới hàm (cằm → cằm + 0,6·`face_h`, rộng 1,1·`face_w`), có ở cấp Full và Reduced; R03/R06 dùng. Imaging duyệt overlay ở T-M04-06.
- [x] Q11 — Đã đóng bởi DEC-158: mặc định **8**, khoảng 1..16 (`ai.parsing.max_parse_faces`, P02 REQ-P02-31); chọn 8 mặt lớn nhất theo diện tích; mặt thứ 9+ dùng lượt toàn ảnh + polygon landmark (vẫn có mask da/mắt/môi), người dùng nâng tới 16 khi cần (ảnh nhóm, chậm hơn tuyến tính theo số ROI). Ghi chú gốc: `max_parse_faces` = 8 (ROI riêng) — mặt thứ 9+ chỉ dùng lượt toàn ảnh + polygon. Đủ cho cưới/kỷ yếu? (liên quan M03 Q5). — PO — S4
- [x] Q12 — Track B. → **Hoãn sang v1.1**, không thuộc phạm vi 1.0; phụ lục chỉ là kế hoạch, câu hỏi B-Q1…B-Q5 xử lý khi mở spec v1.1. BLK-008 đóng được không cần Track B (02_LICENSE_MATRIX §8.4: điều kiện 1–3).
- [x] Q13 — Crate/công cụ. → **Đóng:** `zstd` đã có trong `literaw-ai` (T-M02-10), cache tự nén nên LRMK không nén lại; công cụ chuyển đổi đã ghim ở `models/scripts/requirements.lock` (T-M02-15). CVAT/Label Studio chỉ là công cụ dev tự host, không phân phối. M04 không thêm dependency mới.
