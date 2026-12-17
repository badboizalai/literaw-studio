---
id: SPEC-M04
title: "Face/skin parsing Track A (DEC-004/BLK-008): MediaPipe Selfie Multiclass + polygon landmark (mắt/mày/môi/miệng) + guided-filter refine; fallback skin cổ điển; MaskSet contract cho R01–R06; mIoU theo lớp + bias Monk; Track B (phụ lục)"
status: Draft            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
owner: AI/Retouch Engineer (A/R) · Imaging Lead (C — guided filter, màu da) · Tech Lead (C — graph/mask atlas) · QA (C — eval/bias) · Legal (C — Multiclass xác nhận văn bản, dữ liệu sinh trắc) · PO (C — quyết định fallback trước M-Beta)
refs:
  fr: [FR-067, FR-068, FR-070, FR-078, FR-079, FR-080, FR-081, FR-084, FR-089, FR-097, FR-100, FR-128]
  us: [US-053, US-055, US-056, US-057, US-060, US-063, US-065]
  nfr: [NFR-011, NFR-018, NFR-021, NFR-025, NFR-034, NFR-045, NFR-046, NFR-064]
  adr: [ADR-006]
  dec: [DEC-001, DEC-004, DEC-019, DEC-021, DEC-026]
  risk: [RISK-004, RISK-005, RISK-006, RISK-007, RISK-013]
  blk: [BLK-002, BLK-007, BLK-008, BLK-011]
  depends: [SPEC-M02, SPEC-M03, SPEC-F03, SPEC-P02, SPEC-P11, SPEC-M01]
  consumers: [SPEC-R01, SPEC-R02, SPEC-R03, SPEC-R04, SPEC-R05, SPEC-R06, SPEC-M01, SPEC-L04]
---
# SPEC-M04 — Face/skin parsing Track A (giải BLK-008)

> Thuật ngữ: Concept Clarity §2 (**Mask** = bản đồ trọng số 0..1; Retouch; Guardrail), §4 (Beauty Quality Model). Hiến chương 1.3, 4.1–4.3, 7.1/7.4, 8.3, 9, 12.1. Quyết định ràng buộc: **DEC-004** (thay BiSeNet bằng MediaPipe Selfie Multiclass + polygon Face Landmarker), **DEC-021** (sidecar dùng `mediapipe-selfie-multiclass`), PROJECT_BRIEF v0.2 (Track A cho 1.0, Track B v1.1). Nguồn: `13-open-source/02_AI_MODEL_LICENSE_MATRIX.md` §3, §8 (BLK-008 DoD); `04_AI_SUBSYSTEM.md` §1, §7, §8; `05_RETOUCH_ENGINE.md` §1–4 (đọc kèm ghi chú DEC-004); `06-research/09_BEAUTY_STANDARDS_CONTEXT.md` §2, §4 (Monk, mục tiêu da); `08-qa/07_TEST_DATA_MANAGEMENT.md` §4–6.

## 1. Bối cảnh & mục tiêu
Retouch chân dung — lõi giá trị "đẹp chuẩn Á" — cần **mask bộ phận người** chính xác: da mặt (không dính mắt/mày/môi/lỗ mũi), da thân/cổ, tóc, quần áo, mắt (lòng trắng/mống), mày, môi trên/dưới, khoang miệng/răng, vùng dưới mắt. Model face-parsing phổ biến (BiSeNet/SegFormer trên CelebAMask-HQ, LaPa, FaceSynthetics…) **không dùng thương mại được** (BLK-008). Track A ghép: (1) **MediaPipe Selfie Multiclass 256×256** (6 lớp: background, hair, body-skin, face-skin, clothes, others) cho da/tóc/quần áo; (2) **polygon từ 478 landmark** (SPEC-M03) cho mắt/mày/môi/miệng/mống mắt; (3) **guided filter** dùng ảnh làm guide để tinh biên ở độ phân giải cao; (4) **skin mask cổ điển** (thống kê màu da lấy mẫu theo landmark, YCbCr/Oklab) làm fallback khi model không có/không được phép. Kết quả là **`MaskSet`** — hợp đồng duy nhất mà R01–R06, M01 (combine) và L04 tiêu thụ; masks là **node đồ thị** (P02) độc lập tham số develop sáng tạo.

Người hưởng lợi: retoucher ảnh viện/cưới (mịn da không lem mắt môi, trắng răng không lem môi), photographer da ngăm/ánh sáng khó (mask không bỏ sót), Legal (chuỗi license sạch).

## 2. Phạm vi
- **Trong phạm vi:**
  - Entry lock + chuyển đổi ONNX cho `mediapipe-selfie-multiclass-256` (ship khi có xác nhận văn bản) và `mediapipe-selfie-segmenter` (fallback 2 lớp, BLK-008 §8.4 điều 1).
  - Chiến lược suy luận đa ROI (toàn ảnh + ROI mỗi mặt) + hợp nhất xác suất; ảnh 24–61MP.
  - Raster polygon landmark (anti-alias, giãn/feather theo IOD) cho 15+ lớp bộ phận; trừ vùng bảo vệ khỏi da mặt.
  - Guided filter (He et al.) / fast guided filter: tinh mask ở độ phân giải mask; **upsample có hướng biên** lúc render/export (CPU tham chiếu + WGSL).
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

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-M04-01 | Ubiquitous | Hệ thống SHALL chỉ dùng model parsing qua `ModelRegistry`/`LicenseGate` (M02); `mediapipe-selfie-multiclass-256` SHALL chỉ `ship: true` khi `approval` có link **xác nhận bằng văn bản** của Google cho file Multiclass (issue #6425 hoặc email) — nếu chưa có trước M-Beta, bản phát hành SHALL dùng cấp năng lực Reduced (Selfie Segmenter 2 lớp + skin cổ điển). | BLK-008 §8.4, DEC-004, Constitution 8.3 |
| REQ-M04-02 | Event | WHEN cần `MaskSet` cho một ảnh có `FaceSet` (M03), hệ thống SHALL chạy Selfie Multiclass (a) một lượt toàn ảnh analysis (letterbox 256²) và (b) một lượt cho mỗi mặt có landmark (tối đa `max_parse_faces`, mặc định 8) trên ROI vuông xoay về thẳng (roll), cạnh = 3,0 × `face_h` (bao tóc, cổ, vai), rồi hợp nhất **xác suất** theo trọng số feather của ROI. | 04_AI §1, plan §2.3 |
| REQ-M04-03 | Ubiquitous | Hệ thống SHALL raster polygon từ landmark (vùng có tên của `SPEC-M03/contracts/landmark-regions.md`) với anti-alias (coverage ≥ 16 mẫu/pixel), giãn/co và feather tính theo **IOD** (không theo pixel) để kết quả tương đương ở mọi độ phân giải. | 05_RETOUCH §2.1, §4 |
| REQ-M04-04 | Ubiquitous | `face_skin` SHALL = refine(P_face_skin) × (1 − max(eye⊕d_e, brow⊕d_b, lips_outer⊕d_l, mouth_inner, nostrils, hair_refined)) với d_* theo IOD (plan §2.5); mắt/mày/môi SHALL không dính vào da: leakage ≤ 1% diện tích nhãn mắt/môi/mày (alpha ≥ 0,5). | FR-067, FR-078, 05_RETOUCH §2.1 edge-protect |
| REQ-M04-05 | Ubiquitous | Mọi mask xác suất (da, tóc, quần áo, thân) SHALL được tinh bằng **guided filter** dùng ảnh analysis (A01, không phụ thuộc develop) làm guide: tóc dùng guide màu 3 kênh (ε nhỏ), da dùng guide độ chói Oklab L (ε vừa); bán kính và ε tính theo `face_w`/ cạnh ảnh (plan §2.6). | 04_AI §1, BLK-008 §8.2 #3 |
| REQ-M04-06 | Event | WHEN render ở mức preview hoặc export full-res theo tile, node `A04 MaskRefine` SHALL upsample mask từ độ phân giải mask lên độ phân giải đích bằng **fast guided upsampling** (hệ số a,b tính ở độ phân giải mask, nội suy song tuyến, áp q = A·I + B với guide độ phân giải đích), có halo đủ để **không lộ đường nối tile** (ΔE2000 max ≤ 0,1 tại biên tile sau áp R01 lên mask). | TC-INT-PIPE-009, NFR-018 |
| REQ-M04-07 | Ubiquitous | `MaskSet` SHALL theo `contracts/mask-format.md`: R8 tuyến tính (0..255 ↔ 0..1), không gian **analysis space** (oriented, lens-corrected, pre-crop — M03 Q8), lớp toàn cục ở độ phân giải mask (cạnh dài = min(cạnh gốc, 4096)), lớp bộ phận mặt ở **plane cục bộ theo mặt** (IOD cục bộ = min(IOD gốc, 256) px) + affine đặt vị trí; mỗi plane có `confidence` và `source` (`multiclass`\|`segmenter`\|`polygon`\|`classic`\|`heuristic`). | 04_AI §7, P02 mask atlas |
| REQ-M04-08 | Ubiquitous | Hệ thống SHALL tính `confidence ∈ [0,1]` mỗi plane (trung bình max-prob trong vùng, phạt tỉ lệ pixel biên bất định, phạt cờ chất lượng M03); IF `confidence` < 0,6 THEN `MaskSet` SHALL đánh dấu `low_confidence` và consumer (R0x) SHALL không áp tự động (chỉ gợi ý brush). | 04_AI §8 |
| REQ-M04-09 | State | WHILE model Multiclass không khả dụng (thiếu, bị chặn bởi gate, thu hồi, hoặc runtime lỗi không phục hồi), hệ thống SHALL hạ cấp năng lực: **Reduced** (Selfie Segmenter 2 lớp × skin cổ điển → face/body skin; không `hair`/`clothes` riêng) → **Basic** (landmark + skin cổ điển → `face_skin` + bộ phận polygon) → **None** (không mặt/không landmark: không mask người); `MaskSet.capability` SHALL phản ánh cấp và UI SHALL hiển thị tính năng nào bị tắt. | BLK-008 §8.2 #4, §8.4 #1 |
| REQ-M04-10 | Ubiquitous | Skin cổ điển SHALL lấy mẫu màu từ `skin_sample_patches` (má trái/phải, trán) của **chính mặt đó**, ước lượng mô hình Gauss (μ, Σ) trên (a,b) Oklab + khoảng L, tính xác suất Mahalanobis mềm, giới hạn trong `face_oval` giãn + vùng cổ hình học; ngưỡng YCbCr cố định (Cb∈[77,127], Cr∈[133,173]) SHALL chỉ dùng khi không lấy mẫu được và SHALL đặt `confidence ≤ 0,5`. | BLK-008 §8.2 #4, Constitution 7.4 |
| REQ-M04-11 | Ubiquitous | Mask `teeth` SHALL là heuristic trong `mouth_inner`: pixel sáng (L ≥ p40 của khoang miệng), chroma thấp, hue vàng–trung tính, loại vùng a* cao (lưỡi/lợi); `source = heuristic`; R04 SHALL không làm trắng nếu diện tích teeth < 5% `mouth_inner`. | 05_RETOUCH §4, FR-100 |
| REQ-M04-12 | Ubiquitous | `MaskSet` SHALL được cache bằng `AiResultCache` (M02) với `analysis_ctx_hash` của M03 + `FaceSet` hash + options; chỉnh tham số develop SHALL không làm tính lại `A03`; `A04` cache theo (A03 key, level, roi). | REQ-M02-20, REQ-P02-12 |
| REQ-M04-13 | Ubiquitous | Kết quả SHALL xác định: CPU bit-identical giữa lần chạy; GPU fp16 vs CPU fp32: IoU mỗi lớp ≥ 0,98 và mean |Δα| ≤ 2/255 trong dải biên. | NFR-034 (Q8), F03 AC-F03-04 |
| REQ-M04-14 | Ubiquitous | Chất lượng SHALL đạt bảng §5 trên bộ eval (plan §5) ở cấp Full; cấp Reduced/Basic SHALL được đo và công bố, không cần đạt ngưỡng Full nhưng SHALL đạt ngưỡng tối thiểu "ship floor" để bật tự động. | FR-067, FR-078, BLK-008 §8.4 #2 |
| REQ-M04-15 | Ubiquitous | Hệ thống SHALL kiểm thử công bằng theo **Monk Skin Tone (10 mức, gộp nhóm 1–3, 4–5, 6–7, 8–10)** cho mọi cấp năng lực được ship: chênh IoU `face_skin` và `skin_all` giữa nhóm ≤ 3 điểm %; lớp khác ≤ 5 điểm %; vượt → chặn bật tự động cấp đó (Gate G-AI). | Constitution 7.4, 07_TEST_DATA §4, 09_BEAUTY §1 |
| REQ-M04-16 | Event | WHEN `mask_ai_generate{sessionId, task:'face_parts'\|'person', options:{classes[], faceRef?}}` được gọi, hệ thống SHALL trả `{jobId}` (hoặc kết quả cache), phát `ai://mask-ready {maskId, classes, capability, lowConfidence}`; mask người dùng tạo SHALL lưu trong sidecar dạng **tham chiếu** (`type:'ai'`, task, classes, `model@version`, `face_ref`) + hash, không nhúng pixel. | 05_API_CONTRACTS §6, 04_AI §7, DEC-021 |
| REQ-M04-17 | Unwanted | IF ảnh không có mặt có landmark THEN `face_parts` SHALL trả `E_NO_FACE`; `person` (da thân/tóc/quần áo toàn ảnh) SHALL vẫn chạy được ở cấp Full/Reduced. | REQ-M03-09 |
| REQ-M04-18 | Ubiquitous | Mask, xác suất, polygon SHALL chỉ tồn tại cục bộ (bộ nhớ, cache AI, GPU); không log toạ độ/thống kê màu da cá nhân; không gửi mạng/telemetry/crash. | Constitution 1.3–1.4, BLK-011 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-M04-01** (REQ-M04-01, REQ-M04-09)
  - Given lock có Multiclass `ship:false` (chưa xác nhận) và Segmenter `ship:true`, When build release chạy `face_parts` trên ảnh chân dung, Then `capability = Reduced`, `hair`/`clothes` không có, UI ghi "Tách tóc chưa khả dụng trong phiên bản này"; Given thêm `approval` hợp lệ, Then `capability = Full`.
  - Kiểm chứng: TC-INT-PARSE-001
- **AC-M04-02** (REQ-M04-02, REQ-M04-05, REQ-M04-14)
  - Given bộ eval chân dung (plan §5, ≥ 200 ảnh có nhãn người Á — BLK-008 §8.4 #2), When chạy cấp Full CPU fp32 và GPU fp16, Then IoU `face_skin` ≥ 0,90, `skin_all` ≥ 0,88, các lớp còn lại đạt bảng §5.
  - Kiểm chứng: TC-INT-AI-001, TC-GOLD-PARSE-001
- **AC-M04-03** (REQ-M04-03, REQ-M04-04)
  - Given nhãn mắt/mày/môi, When đo leakage, Then ≤ 1% pixel nhãn mắt/mày/môi có alpha `face_skin` ≥ 0,5; viền lông mi và viền môi không nằm trong `face_skin` ≥ 0,5 (kiểm bằng dải 2 px quanh nhãn).
  - Kiểm chứng: TC-GOLD-PARSE-002
- **AC-M04-04** (REQ-M04-06)
  - Given ảnh 61MP export tile 1024² và full-frame tham chiếu, When áp mịn da R01 (mock áp đơn giản `L' = L·(1−0,1·α)`) qua mask đã upsample, Then ΔE2000 max ≤ 0,1 tại biên tile; Boundary-F (2 px) của mask full-res so nhãn full-res ≥ 0,80 cho `hair`, ≥ 0,85 cho `face_skin`.
  - Kiểm chứng: TC-INT-PARSE-002, TC-GOLD-PARSE-003
- **AC-M04-05** (REQ-M04-07, REQ-M04-12)
  - Given ảnh đã có `MaskSet` cache, When kéo exposure/HSL/LUT 50 lần, Then `A03` không chạy lại (span = 0); file cache đọc lại cho `MaskSet` bit-identical; header `LRMK` + version đúng `mask-format.md`.
  - Kiểm chứng: TC-UNIT-PARSE-001, TC-INT-PARSE-003
- **AC-M04-06** (REQ-M04-08)
  - Given ảnh mặt bị che 50% (tay/khẩu trang) hoặc ánh sáng rất yếu, When parse, Then plane liên quan `low_confidence = true` và `ret_apply_auto` không áp mịn da tự động lên mặt đó (trả gợi ý brush).
  - Kiểm chứng: TC-INT-PARSE-004
- **AC-M04-07** (REQ-M04-10, REQ-M04-15)
  - Given cấp Basic (skin cổ điển) trên bộ eval, When đo, Then IoU `face_skin` ≥ 0,80 (ship floor Basic) và chênh giữa nhóm Monk ≤ 3 điểm %; nếu không đạt → cấp Basic chỉ dùng làm "gợi ý mask" có nhãn cảnh báo, không áp tự động.
  - Kiểm chứng: TC-GOLD-PARSE-004
- **AC-M04-08** (REQ-M04-11)
  - Given 50 ảnh cười lộ răng có nhãn răng, When parse, Then IoU `teeth` ≥ 0,70 (ship floor) và 0 trường hợp mask răng lan ra môi > 2% diện tích môi; ảnh ngậm miệng → diện tích `teeth` < 5% `mouth_inner` → R04 không làm trắng.
  - Kiểm chứng: TC-GOLD-PARSE-005
- **AC-M04-09** (REQ-M04-13)
  - Given cùng ảnh, When chạy CPU 2 lần và GPU fp16, Then CPU bit-identical; GPU vs CPU IoU mỗi lớp ≥ 0,98, mean |Δα| ≤ 2/255 trong dải biên.
  - Kiểm chứng: TC-UNIT-PARSE-002, TC-INT-PARSE-005
- **AC-M04-10** (REQ-M04-15)
  - Given bộ eval phân nhóm Monk (n ≥ 30 người/nhóm hoặc ghi "không đủ dữ liệu"), When chạy cấp Full, Then chênh IoU `face_skin`/`skin_all` ≤ 3 điểm %, lớp khác ≤ 5 điểm %; báo cáo CI95 bootstrap.
  - Kiểm chứng: TC-GOLD-PARSE-006
- **AC-M04-11** (REQ-M04-16, REQ-M04-17)
  - Given ảnh 2 mặt, When `mask_ai_generate{task:'face_parts', classes:['face_skin','lips'], faceRef: mặt 2}`, Then `ai://mask-ready` với đúng mặt 2; sidecar chứa tham chiếu (không pixel); mở lại ảnh trên máy khác (cache trống) → mask tái tạo IoU ≥ 0,98 với bản gốc; ảnh phong cảnh không người → `face_parts` trả `E_NO_FACE`, `person` trả mask rỗng hợp lệ.
  - Kiểm chứng: TC-INT-PARSE-006
- **AC-M04-12** (REQ-M04-18)
  - Given log `trace` + crash bundle giả lập + proxy đếm mạng, When parse 20 ảnh, Then 0 byte mạng, log không có toạ độ polygon/μ màu da/đường dẫn đầy đủ.
  - Kiểm chứng: TC-INT-PARSE-007

## 5. Ngân sách phi chức năng
Đề xuất — chốt sau F03 + đo (Q3). Thời gian **M04 riêng** (không gồm M03), session ấm, p95, ảnh có 1 mặt; độ phân giải mask = min(cạnh dài, 4096).
| Chỉ số | Tier A GPU | Tier B GPU | Tier C (iGPU) | CPU (Tier B CPU) | TC |
|---|---|---|---|---|---|
| Multiclass toàn ảnh + 1 ROI mặt (2 lượt 256²) | ≤ 10 ms | ≤ 30 ms | ≤ 70 ms | ≤ 200 ms | TC-PERF-PARSE-001 |
| Hợp nhất + upsample xác suất + polygon raster | ≤ 25 ms | ≤ 60 ms | ≤ 150 ms | ≤ 400 ms | TC-PERF-PARSE-001 |
| Guided filter refine (mask res 4096) | ≤ 30 ms | ≤ 80 ms | ≤ 250 ms | ≤ 900 ms | TC-PERF-PARSE-001 |
| **Tổng `A03`, 24MP** | **≤ 80 ms** | **≤ 200 ms** | **≤ 500 ms** | **≤ 1,6 s** | TC-PERF-PARSE-001 |
| Tổng `A03`, 61MP | ≤ 100 ms | ≤ 250 ms | ≤ 600 ms | ≤ 2,0 s | TC-PERF-PARSE-001 |
| Mỗi mặt thêm (ROI + polygon) | +8 ms | +20 ms | +50 ms | +150 ms | TC-PERF-PARSE-002 |
| `A04` upsample preview (fit-screen) | ≤ 2 ms | ≤ 4 ms | ≤ 10 ms | ≤ 30 ms | TC-PERF-PARSE-003 |
| `A04` export, mỗi tile 1024² | ≤ 2 ms | ≤ 4 ms | ≤ 10 ms | ≤ 40 ms | TC-PERF-PARSE-003 |
| Cache hit `MaskSet` | ≤ 10 ms (giải nén zstd) | | | | TC-PERF-PARSE-004 |
- **Tổng M03 + M04 ≤ NFR-011**: Tier B ≤ 0,3 s (≪ 2 s), CPU ≤ 1,9 s (≪ 8 s) cho 24MP 1 mặt — còn dư cho M05.
- **VRAM:** Multiclass resident ≤ 80 MB; buffer refine đỉnh ≤ 200 MB (fast guided filter subsample s=4) — trong `ai_budget` (M02) và NFR-018. **RAM CPU:** đỉnh ≤ 300 MB ở 61MP. **Cache đĩa:** `MaskSet` nén ≤ 4 MB/ảnh điển hình.
- **Kích thước model:** Multiclass fp16 + Segmenter fp16 — ghi số thật khi chuyển đổi; mục tiêu bundled Track A tổng ≤ 25 MB (M02 Q4).
- **Chất lượng (bộ eval plan §5, nhãn người; IoU nhị phân hóa α ≥ 0,5):**
| Lớp | Nguồn chính (Full) | Mục tiêu | Ship floor (bật tự động) | Nguồn ngưỡng |
|---|---|---|---|---|
| `face_skin` | Multiclass ROI + trừ polygon + GF | ≥ 0,90 | ≥ 0,85 | BLK-008 §8.4 #2; TC-INT-AI-001 (skin ≥ 0,90) |
| `skin_all` (mặt+cổ+thân) | Multiclass + GF | ≥ 0,88 | ≥ 0,85 | FR-078 |
| `body_skin` (gồm cổ) | Multiclass + GF | ≥ 0,85 | ≥ 0,80 | FR-067 |
| `hair` | Multiclass ROI + GF màu | ≥ 0,85 | ≥ 0,80 | FR-067; TC-INT-AI-001 |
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
| Bias: chênh IoU `face_skin`, `skin_all` / lớp khác giữa nhóm Monk | | ≤ 3 / ≤ 5 điểm % | như mục tiêu | 07_TEST_DATA §4 (Q5) |
| Cấp Reduced / Basic `face_skin` | | ≥ 0,85 / ≥ 0,80 | như mục tiêu | — |

## 6. UX, i18n, tooltip, hướng dẫn
- **Key hiện có:** `edit.mask.person_skin`, `edit.mask.person_hair`. **Key mới (DEC-007):** `edit.mask.person_face_skin`, `edit.mask.person_body_skin`, `edit.mask.person_eyes`, `edit.mask.person_iris`, `edit.mask.person_brows`, `edit.mask.person_lips`, `edit.mask.person_teeth`, `edit.mask.person_clothes`, `edit.mask.person_under_eye` — mỗi key đủ `{label,tooltip_short,tooltip_long,guide_anchor}`; `edit.mask.ai_capability.{full,reduced,basic,none}`; `edit.mask.ai_low_confidence`.
- **Tooltip mẫu:** `edit.mask.person_lips.tooltip_short` = "Chọn môi bằng AI để tô màu hoặc chỉnh riêng." (≤ 80 ký tự). `tooltip_long`: khi nào dùng (tô môi, giảm bóng môi), mẹo (tinh viền bằng Trừ với cọ mềm), giới hạn (môi bị tay/che không chính xác).
- **Sổ hướng dẫn:** `05-mask-chinh-cuc-bo#mask-bo-phan-nguoi` (bảng lớp, ví dụ ảnh tổng hợp), `#khi-mask-chua-chinh-xac`, `#che-do-co-ban` (giải thích cấp năng lực), `12-ai-va-quyen-rieng-tu#phan-tich-khuon-mat`.
- **Rào chắn thẩm mỹ:** M04 không đổi pixel nhưng quyết định vùng tác động → bảo vệ mắt/mày/môi/tóc khỏi làm mịn là **mặc định không tắt được ở chế độ 1-click** (Constitution 7.1); hiển thị `low_confidence` thay vì áp im lặng (7.3/7.4). Văn bản không gắn tông da với "đẹp/xấu" (09_BEAUTY §2.3).
- **A11y:** danh sách lớp mask chọn được bằng bàn phím; overlay (M01, phím O) không chỉ dựa màu; trạng thái cấp năng lực có văn bản.

## 7. Dữ liệu & hợp đồng
- `contracts/mask-format.md` — `MaskSet`, lớp, R8, không gian, độ phân giải, header `LRMK`, mapping consumer R01–R06/M01, node `A03`/`A04`, sidecar.
- `contracts/parsing_types.rs` — trait `FaceParser`, `PersonSegmenter`, `PolygonRasterizer`, `GuidedFilter`, `ClassicSkinModel`, `MaskRefine`; struct `MaskSet`, `MaskPlane`, `MaskClass`, `Capability`.
- `contracts/models.lock.m04.json` — entry v2 Multiclass + Segmenter.
- `contracts/ipc-parsing.md` — `mask_ai_generate`, `ai://mask-ready`, `ret_analyze_faces.parts`, sidecar mask ref.
- `appendix-track-b.md` — kế hoạch dataset & huấn luyện Track B (v1.1).

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** M03 (`FaceSet`, regions), M02 (runtime/gate/cache), F03 (chuyển đổi Multiclass — rủi ro op tùy biến `Convolution2DTransposeBias`), P02 (node A03/A04 — CHG-001), P11 (pyramid, tile export, mask atlas), M01 (Mask enum, combine), P13 (sidecar tham chiếu), Legal (xác nhận Multiclass; dữ liệu sinh trắc — Luật 91/2025 + NĐ 356/2025), BLK-002 (ảnh eval có release).
- **Rủi ro:** Google không trả lời văn bản cho Multiclass trước M-Beta → Reduced (mất tách tóc/quần áo); Multiclass 256² thô ở biên tóc/viền hàm → GF + ROI mặt; dataset Multiclass không công bố → bias da ngăm/Á chưa biết (đo bằng gate); landmark sai (mặt nghiêng/che) → polygon lệch → leakage; skin cổ điển thiên lệch tông da/ánh sáng màu (đèn vàng, neon) → chỉ fallback có gate; trang điểm đậm (môi nude ≈ màu da) làm skin cổ điển ăn vào môi → trừ polygon trước.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q1 — **Xác nhận bằng văn bản** license weights Selfie Multiclass (issue #6425 'awaiting response'; 02_LICENSE_MATRIX §3) — Legal + PO; hạn: **trước M-Beta**; nếu không có → ship cấp Reduced (REQ-M04-01). Cần quyết định PO: có chấp nhận phát hành 1.0 không có tách tóc/quần áo AI?
- [ ] Q2 — SPEC-F03 chưa chạy: Multiclass chuyển ONNX được không (op tùy biến), output là logits hay softmax, chuẩn hóa input, parity fp16 (IoU ≥ 0,97). Luật quyết định F03 §2.6 #4: thất bại → Segmenter 2 lớp. — AI Eng — cuối Sprint 0
- [ ] Q3 — Ngân sách §5 là đề xuất (từ F03: Selfie 256² ≤ 25 ms GPU Tier B / ≤ 100 ms CPU một lượt); chốt sau đo. — AI Eng + QA — S4
- [ ] Q4 — Ngưỡng FR-067 "mỗi phần IoU ≥ 0,85" có thể không đạt cho `brow` (dải mảnh) và `teeth` (heuristic). Spec đặt "ship floor" thấp hơn (0,65/0,70) để bật tự động; cần PO/BA chấp nhận hoặc đổi FR-067 bằng CHG. TC-INT-AI-001 còn ghi "BiSeNet" và ngưỡng khác (eyes 0,75, lips 0,80) — cần sửa theo DEC-004. — PO + QA — S4
- [ ] Q5 — Ngưỡng bias: `07_TEST_DATA` §4 ≤ 3 điểm % IoU; `04_AI` §6.1 #6 và master plan ≤ 5%. Spec chọn ≤ 3 cho lớp da, ≤ 5 cho lớp khác. — QA + PM — S4
- [ ] Q6 — Bộ eval ≥ 200 ảnh người Á có nhãn mask (BLK-008 §8.4 #2) + nhóm Monk 1–2 và 8–10 (09_BEAUTY yêu cầu đủ 10 mức; 07_TEST_DATA quota Monk 3–7) — nguồn, chi phí gán nhãn (≈ 15–25 phút/ảnh cho 15 lớp), thời gian; dùng chung với M03 eval. — QA + PM — S3
- [ ] Q7 — Node `A03 PersonParsing`, `A04 MaskRefine` (CHG-001 cùng M03 A01/A02, đóng khi P02 Approved); mask atlas N14 "1/2 res R8" (02_IMAGE_PIPELINE) vs `A04` cấp mask theo level render — Tech Lead xác nhận giao diện với P11/M01. — Tech Lead — S3
- [ ] Q8 — NFR-034 ("±1 LSB giữa GPU") không thể giữ cho mask AI chạy trên provider khác nhau (fp16 vs fp32). Đề xuất: export dùng `MaskSet` cache nếu có; nếu tính lại, dung sai REQ-M04-13; ghi ngoại lệ NFR-034 bằng ADR. — Tech Lead + QA — S4
- [ ] Q9 — Sidecar: 06_DATA_MODEL mẫu `{"type":"ai","ai":{"task":"face_parsing","classes":["skin"],"model":"mediapipe-selfie-multiclass@1.0.0","face_index":0}}` — đổi thành `task:'face_parts'|'person'`, tên lớp theo `MaskClass` (`face_skin`…), `model` = id đầy đủ `mediapipe-selfie-multiclass-256@1.0.0` (khớp lock), `face_ref` (M03 Q7). Đã chốt bởi CHG-002 (SPEC-P13, REQ-P13-27…30; migrate `task:face_parsing/classes:[skin]` → `face_parts/[face_skin]`), đóng khi P13 Approved. — Tech Lead — S3
- [ ] Q10 — "Neck" (FR-078 "da mặt/cổ/thân"): Multiclass gộp cổ vào `body_skin`. Có cần lớp `neck` riêng (R03 so màu mặt–cổ, guardrail G-05)? Đề xuất: dựng `neck` hình học = `body_skin` ∩ dải dưới hàm (0–0,6·face_h dưới cằm) — Imaging + AI xác nhận. — Imaging — S4
- [x] Q11 — Đã đóng bởi DEC-158: mặc định **8**, khoảng 1..16 (`ai.parsing.max_parse_faces`, P02 REQ-P02-31); chọn 8 mặt lớn nhất theo diện tích; mặt thứ 9+ dùng lượt toàn ảnh + polygon landmark (vẫn có mask da/mắt/môi), người dùng nâng tới 16 khi cần (ảnh nhóm, chậm hơn tuyến tính theo số ROI). Ghi chú gốc: `max_parse_faces` = 8 (ROI riêng) — mặt thứ 9+ chỉ dùng lượt toàn ảnh + polygon. Đủ cho cưới/kỷ yếu? (liên quan M03 Q5). — PO — S4
- [ ] Q12 — Track B (phụ lục): ngân sách, nguồn ảnh 3.000–5.000 người Á với **release có tick riêng "huấn luyện AI"** (07_TEST_DATA §5.1 mặc định cấm huấn luyện), backbone license (ImageNet pretrain là điểm xám — 02_LICENSE_MATRIX §8.2). — PM + Legal + AI Eng — trước S9
- [ ] Q13 — Crate/công cụ: zstd (cache), `onnx` Python sửa graph op tùy biến (dev), CVAT/Label Studio (tự host) — license gate (M02 T-M02-02). — Tech Lead — S3
