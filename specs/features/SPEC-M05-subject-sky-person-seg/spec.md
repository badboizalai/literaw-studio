---
id: SPEC-M05
title: "Mask AI subject / sky / person: chọn model theo license 3 lớp (Selfie Segmenter/Multiclass cho người; trời cổ điển + Track B; chủ thể không phải người = gợi ý cổ điển), node A05, vòng đời mask AI (cache, phiên bản, CPU fallback), mIoU + latency + bias"
status: Draft            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
owner: AI/Retouch Engineer (A/R) · Imaging Lead (C — trời cổ điển, guided refine) · Tech Lead (C — node A05/cache) · QA (C — eval/bias) · Legal (C — license model/dataset) · PO (C — phạm vi phát hành 1.0)
refs:
  fr: [FR-065, FR-066, FR-067, FR-068, FR-070]
  us: [US-051, US-052, US-053]
  nfr: [NFR-011, NFR-018, NFR-021, NFR-034, NFR-045, NFR-046, NFR-064]
  adr: [ADR-006, ADR-013]
  dec: [DEC-001, DEC-004, DEC-030, DEC-031, DEC-033, DEC-034, DEC-035, DEC-040, DEC-052]
  imp: [IMP-AI-007, IMP-MSK-006, IMP-AI-012]
  risk: [RISK-004, RISK-005, RISK-008, RISK-013, RISK-018]
  blk: [BLK-002, BLK-007, BLK-008]
  depends: [SPEC-M02, SPEC-M03, SPEC-M04, SPEC-M01, SPEC-P02, SPEC-P11, SPEC-F03]
  consumers: [SPEC-M01, SPEC-R07, SPEC-L05, SPEC-U04]
---
# SPEC-M05 — Mask AI chủ thể / bầu trời / người

> Hiến chương 1 (offline, ảnh không rời máy), 3, 4.2, 7.4 (đa dạng màu da), 8.3 (model phải có license thương mại rõ ràng), 9 (clean-room), 12. Quyết định ràng buộc: **DEC-001** (một manifest `models/models.lock.json`, 3 license code/weights/dataset), **DEC-004** (Track A MediaPipe), **DEC-033** (mask AI tính một lần, cache theo (hash ảnh, model@version); IoU ≥ 0,98 giữa provider), **DEC-035** (VRAM: nạp tuần tự + LRU), **DEC-052** (fp32 mặc định mọi provider; Selfie trên CPU chạy nền), **DEC-031** (gate bias ≤ 5 điểm %, mục tiêu ≤ 3). Nguồn license: `13-open-source/02_AI_MODEL_LICENSE_MATRIX.md` §3–§6. Số đo: `SPEC-F03/verification.md` (Selfie Multiclass CPU p95 ≈ 131–134 ms; DirectML **chưa đo**; fp16 trên CPU không dùng được). Hợp đồng mask: `SPEC-M04/contracts/mask-format.md` (`MaskSet`, R8, analysis space, `A04 MaskRefine`); kết hợp/brush/overlay: SPEC-M01.

## 1. Bối cảnh & mục tiêu
"Chọn chủ thể" (US-051) và "Chọn bầu trời" (US-052) là hai mask một chạm được dùng nhiều nhất trong trình chỉnh RAW hiện đại: làm sáng người/tối nền, làm sâu trời. Khó khăn chính của LiteRAW **không phải thuật toán mà là license**: mọi model subject/salient/matting mạnh công khai (U²-Net, IS-Net, BiRefNet, MODNet, SAM/SAM2, RMBG) đều YELLOW/RED vì dataset huấn luyện (DUTS, DIS5K, SA-1B…) — xem §8 và ma trận license. Spec này chọn **đường an toàn có thể phát hành**: (1) **người** = MediaPipe Selfie Segmenter (weights đã được xác nhận dùng thương mại #6404) hoặc lớp `person` của Selfie Multiclass khi M04 ở cấp Full, chạy đa ROI theo khuôn mặt M03; (2) **chủ thể** = hợp các người chính (ảnh có người) hoặc **gợi ý cổ điển** theo độ nét + tương phản màu (ảnh không người); (3) **trời** = thuật toán cổ điển (đường biên trời theo cột + mô hình màu + guided refine) cho 1.0, **model tự huấn luyện (Track B)** khi có dữ liệu sở hữu. Mọi mask đi qua một vòng đời chung: node `A05`, cache theo DEC-033, tham chiếu sidecar, hạ cấp khi model vắng, CPU fallback chạy nền.

Người hưởng lợi: photographer phong cảnh/street (trời), chân dung/kỷ yếu (chủ thể, người), Legal (chuỗi license sạch), QA (ngưỡng đo được, bias).

## 2. Phạm vi
- **Trong phạm vi:**
  - Task `person_seg` (mọi người trong ảnh, một plane), `subject` (chủ thể chính), `background` (dẫn xuất 1 − subject, không lưu), `sky`.
  - Model: entry lock dùng lại `mediapipe-selfie-segmenter` (M04) và lớp `person` của `mediapipe-selfie-multiclass-256` khi đã qua gate; ứng viên Track B `literaw-sky-seg` (tự huấn luyện) ở trạng thái `dev_only` cho tới khi có dữ liệu + Legal.
  - Thuật toán cổ điển: trời (`classic_sky`), chủ thể không phải người (`classic_focus_saliency`), tinh biên bằng guided filter (dùng lại M04 T-M04-02/08, sau trait thay thế RISK-018).
  - Node `A05 SceneSegmentation` (P02 — CHG cùng CHG-001), output `MaskSet` lớp toàn cục `person`, `subject`, `sky` + `confidence` + `source`; upsample qua `A04` (M04).
  - Vòng đời mask AI: trạng thái, khóa cache, phiên bản model, tham chiếu sidecar, tái tạo trên máy khác, hạ cấp, CPU fallback, hủy.
  - IPC `mask_ai_generate{task:'subject'|'sky'|'person_seg'}`, `ai://mask-ready`, `job://progress{kind:'ai_seg'}`.
  - Đánh giá: IoU/mIoU, Boundary-F, latency theo tier, bias Monk cho người/chủ thể, bộ trời đa điều kiện.
- **Ngoài phạm vi (Out of scope):**
  - Bộ phận người (da, tóc, mắt, môi) — M04. Kết hợp/brush/overlay — M01.
  - Model YELLOW/RED trong bản phát hành khi chưa có `approval` Legal bằng văn bản: U²-Net, IS-Net/DIS, BiRefNet, MODNet, SAM/SAM2/MobileSAM/EfficientSAM, RMBG, RVM (GPL) — chỉ được đánh giá dưới `dev_only`.
  - Chọn đối tượng bằng click/prompt (kiểu SAM) — v1.1 nếu có model GREEN. Thay trời (sky replacement), depth/bokeh (L05), body reshape (R07).
  - Huấn luyện model trời Track B (chỉ kế hoạch + tiêu chí nhận vào lock ở §8/Q).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-M05-01 | Ubiquitous | Hệ thống SHALL chỉ chạy model segmentation qua `ModelRegistry`/`LicenseGate` (M02); model chỉ được `ship: true` khi cả 3 license code/weights/dataset có `evidence` và verdict GREEN hoặc YELLOW kèm `approval` Legal còn hạn; danh sách ứng viên và verdict SHALL như `contracts/models.lock.m05.json`. | DEC-001, REQ-M02-02, Constitution 8.3, BR-032 |
| REQ-M05-02 | Event | WHEN cần `person_seg` cho một ảnh, hệ thống SHALL chạy Selfie Segmenter (hoặc lấy `1 − background` của Multiclass nếu M04 đã chạy ở cấp Full cho ảnh này, không suy luận lại) gồm (a) một lượt toàn ảnh analysis letterbox 256², (b) một lượt cho mỗi người có mặt (≤ 6, theo diện tích mặt M03) trên ROI thân người cạnh `S = 8·face_h` (tâm dịch xuống 2,5·face_h dưới tâm mặt, kẹp trong ảnh), rồi hợp nhất **xác suất** bằng trọng số feather ROI như REQ-M04-02. | FR-065, REQ-M04-02 |
| REQ-M05-03 | Ubiquitous | `subject` SHALL được xác định: nếu `person_seg` có diện tích (α ≥ 0,5) ≥ 1 % ảnh → hợp các thành phần liên thông của người chứa mặt có diện tích ≥ 25 % mặt lớn nhất, cộng thành phần không có mặt nhưng diện tích ≥ 25 % thành phần lớn nhất và giao vùng trung tâm 60 %; nếu không → `classic_focus_saliency` (REQ-M05-05) với `source = classic`. | FR-065, US-051 |
| REQ-M05-04 | Ubiquitous | `sky` SHALL do model trời đã qua gate (Track B) sinh ra khi có; khi không có, hệ thống SHALL dùng `classic_sky` theo `contracts/sky-classic.md`: (1) ước lượng đường biên trời theo cột trên ảnh analysis bằng ngưỡng gradient tối ưu hóa hàm tách hiệp phương sai màu trời/đất; (2) mô hình màu Gauss hỗn hợp (3 thành phần, Oklab) cho trời và đất; (3) xác suất trời = log-likelihood ratio + tiên nghiệm không gian (liên thông với vùng trên biên) + phạt kết cấu; (4) cho phép "lỗ trời" giữa tán cây khi p ≥ 0,8 và kết cấu thấp; (5) guided filter màu (ε nhỏ) để giữ cành mảnh và mây mỏng. | FR-066, US-052 |
| REQ-M05-05 | Ubiquitous | `classic_focus_saliency` SHALL kết hợp bản đồ độ nét (năng lượng Laplacian đa tỉ lệ trên L của ảnh analysis, chuẩn hóa theo ước lượng nhiễu), tương phản màu toàn cục (khoảng cách Oklab tới màu nền ước lượng từ dải biên ảnh) và tiên nghiệm trung tâm; ngưỡng Otsu → thành phần liên thông lớn nhất có tâm trong 80 % giữa → guided refine; `confidence ≤ 0,6` và mask SHALL được đánh dấu "gợi ý" (không áp tự động ở chế độ Một chạm). | FR-065 |
| REQ-M05-06 | Ubiquitous | Mọi plane M05 SHALL theo `MaskSet` của M04 (R8 tuyến tính, analysis space khung O, cạnh dài = min(cạnh gốc, 4096), lớp toàn cục `person`, `subject`, `sky`; `background` dẫn xuất), có `confidence ∈ [0,1]` và `source ∈ {segmenter, multiclass, model, classic}`; render/export SHALL lấy qua `A04` (fast guided upsampling) không lộ đường nối tile. | REQ-M04-06, REQ-M04-07 |
| REQ-M05-07 | Ubiquitous | Node `A05 SceneSegmentation` SHALL có input A01 (và A02 khi task dùng mặt), khóa cache `blake3(node_id ‖ impl_version ‖ analysis_ctx_hash ‖ model_id@version[] ‖ options_hash ‖ faceset_hash?)`; khóa đĩa `AiResultCache` SHALL theo DEC-033 = (analysis_ctx_hash, model@version, options) và **không** chứa `provider_class`; đổi tham số develop sáng tạo SHALL không chạy lại A05. | DEC-033, REQ-M02-20, REQ-M03-08 |
| REQ-M05-08 | Event | WHEN `mask_ai_generate{sessionId, task, options}` được gọi với task ∈ {subject, sky, person_seg}, hệ thống SHALL ngay lập tức tạo mask (M01) có thành phần `ai` ở trạng thái `pending` (1 entry History), trả `{maskId, jobId}` ≤ 50 ms, chạy A05 nền với `job://progress{kind:'ai_seg', phase}`, và phát `ai://mask-ready{maskId, task, capability, lowConfidence, fromCache}` khi xong; nếu cache trúng SHALL phát ≤ 50 ms. | FR-065, FR-066, REQ-M01-13, DEC-030 |
| REQ-M05-09 | State | WHILE model cần cho task vắng mặt, chưa được người dùng đồng ý tải, không qua gate hoặc bị thu hồi, hệ thống SHALL hạ cấp: `person_seg`/`subject` có người → không có đường cổ điển tương đương, trả `E_MODEL_REQUIRED` kèm dialog tải (REQ-M02-06); `subject` không người → `classic_focus_saliency`; `sky` → `classic_sky`; mask đã có trong sidecar với cache còn SHALL vẫn render (REQ-M02-19). | REQ-M02-03, REQ-M02-06, REQ-M02-19 |
| REQ-M05-10 | Event | WHEN mở ảnh có mask AI trong sidecar mà cache trống hoặc `model@version` trong lock khác bản trong sidecar, hệ thống SHALL tính lại bằng model hiện hành, giữ nguyên các thành phần tinh của người dùng (M01 `components[]`), cập nhật `model`/`maskset_hash` ở lần lưu kế tiếp và hiển thị thông báo một lần "Mask AI đã được tạo lại" khi phiên bản model khác. | DEC-033, REQ-M04-16 |
| REQ-M05-11 | Unwanted | IF suy luận GPU lỗi/NaN/mất thiết bị THEN hệ thống SHALL chạy lại trên CPU fp32 (REQ-M02-13), tiếp tục job nền không chặn UI; IF người dùng hủy hoặc đóng ảnh THEN job SHALL dừng ≤ 200 ms và mask giữ trạng thái `pending` có thể chạy lại. | REQ-M02-13, REQ-M02-16, DEC-052 |
| REQ-M05-12 | Ubiquitous | Suy luận SHALL mặc định fp32 trên mọi provider (DEC-052); kết quả giữa provider SHALL đạt IoU ≥ 0,98 với tham chiếu CPU fp32 cho mọi lớp có diện tích ≥ 1 %; CPU SHALL bit-identical giữa các lần chạy; `classic_*` SHALL bit-identical CPU (thuật toán tất định, không ngẫu nhiên). | DEC-033, DEC-052, NFR-034 |
| REQ-M05-13 | Ubiquitous | Chất lượng SHALL đạt bảng §5 trên bộ eval (plan §5); mỗi task chỉ được bật **áp tự động** (Một chạm, preset dùng mask) khi đạt "ship floor"; dưới floor SHALL chỉ hiển thị dạng "gợi ý" có nhãn. | FR-065, FR-066 |
| REQ-M05-14 | Ubiquitous | `person_seg` và `subject` (có người) SHALL qua kiểm thử công bằng theo nhóm Monk (1–3, 4–5, 6–7, 8–10): chênh IoU giữa nhóm ≤ 5 điểm % là gate phát hành, mục tiêu thiết kế ≤ 3 (DEC-031); vượt → chặn áp tự động. | DEC-031, Constitution 7.4 |
| REQ-M05-15 | Ubiquitous | Hệ thống SHALL lập lịch model M05 qua `InferenceService` ưu tiên (1) "mask tương tác", tuân `VramBudgeter` (nạp tuần tự, LRU — DEC-035); khi chạy trên CPU, A05 SHALL chạy nền ở ưu tiên thấp hơn render tương tác và SHALL không làm thời gian khung preview vượt NFR-004 quá 10 %. | DEC-035, REQ-M02-14, REQ-M02-16, NFR-004 |
| REQ-M05-16 | Ubiquitous | Ảnh, tensor, mask và thống kê M05 SHALL chỉ tồn tại cục bộ (RAM/GPU/`AiResultCache`); không log toạ độ/thống kê màu; không gửi mạng/telemetry/crash. | Constitution 1.3–1.4, REQ-M02-17, NFR-046 |
| REQ-M05-17 | Ubiquitous | Mọi control M05 SHALL có `ToolKey` 4 trường (`edit.mask.subject`, `edit.mask.sky`, `edit.mask.background`, key mới §6), tooltip ≤ 80 ký tự, và trạng thái (đang tính, gợi ý, chưa khả dụng, đã tạo lại) SHALL có văn bản, không chỉ màu. | Constitution 5, 6, 11, DEC-007, DEC-010 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-M05-01** (REQ-M05-01, REQ-M05-09)
  - Given lock release có `mediapipe-selfie-segmenter` ship và không có model trời GREEN, When người dùng bấm Chọn trời và Chọn chủ thể trên ảnh chân dung, Then `sky.source = classic`, `subject.source = segmenter`; Given lock thiếu Segmenter, Then `subject` trên ảnh có người trả `E_MODEL_REQUIRED` + dialog, trên ảnh không người trả mask `classic` có nhãn "gợi ý"; speclint `models --profile release` 0 lỗi (không model YELLOW không approval).
  - Kiểm chứng: TC-INT-SEG-001
- **AC-M05-02** (REQ-M05-02, REQ-M05-03, REQ-M05-13)
  - Given bộ eval chân dung ≥ 200 ảnh (plan §5; gồm nhóm cưới/kỷ yếu 10+ người, toàn thân, ngược sáng), When chạy CPU fp32, Then IoU `subject` ≥ 0,90 (FR-065), `person_seg` ≥ 0,90, Boundary-F (2 px) ≥ 0,75; ảnh 1 người: subject = người đó (IoU ≥ 0,90).
  - Kiểm chứng: TC-GOLD-SEG-001, TC-INT-AI-005
- **AC-M05-03** (REQ-M05-04, REQ-M05-13)
  - Given bộ eval phong cảnh ≥ 150 ảnh (trời xanh, mây dày, hoàng hôn, sương, đêm, tán cây, đường dây, kiến trúc), When chạy `classic_sky`, Then IoU trung bình ≥ 0,85 (ship floor cổ điển) và báo cáo theo lát cắt; tỉ lệ pixel cây/cành (nhãn) bị gán trời (α ≥ 0,5) ≤ 5 %, mây mỏng (nhãn trời) bị bỏ sót ≤ 10 %; ảnh trong nhà/không trời → mask rỗng + `lowConfidence`. Mục tiêu FR-066 (≥ 0,92) chỉ áp khi có model Track B (Q2).
  - Kiểm chứng: TC-GOLD-SEG-002
- **AC-M05-04** (REQ-M05-05)
  - Given 50 ảnh sản phẩm/thú cưng/hoa có DoF nông, When `subject` không người, Then IoU ≥ 0,70 trên ≥ 70 % ảnh, mọi kết quả `confidence ≤ 0,6`, UI ghi "gợi ý", Một chạm không tự áp.
  - Kiểm chứng: TC-GOLD-SEG-003
- **AC-M05-05** (REQ-M05-06)
  - Given ảnh 61MP có `subject`, When export tile 1024² và áp exposure +0,5 qua mask, Then ΔE00 max ≤ 0,1 tại biên tile so với toàn khung; Boundary-F full-res ≥ 0,75.
  - Kiểm chứng: TC-INT-SEG-002
- **AC-M05-06** (REQ-M05-07, REQ-M05-10)
  - Given ảnh đã có `sky` cache, When kéo exposure/HSL/LUT 50 lần, Then span `A05` = 0; Given sidecar ghi `model …@1.0.0` và lock có `@1.1.0`, When mở ảnh, Then A05 chạy lại, thành phần brush tinh của người dùng giữ nguyên, thông báo hiển thị đúng một lần, sidecar lưu `@1.1.0` sau lần ghi kế tiếp; khóa đĩa giống nhau khi chạy CPU và GPU.
  - Kiểm chứng: TC-INT-SEG-003, TC-INT-AI-010
- **AC-M05-07** (REQ-M05-08, REQ-M05-11)
  - Given ảnh chưa có cache, When `mask_ai_generate{task:'subject'}`, Then trả `{maskId, jobId}` ≤ 50 ms, mask `pending` hiển thị ngay, `ai://mask-ready` tới sau; Given GPU ép lỗi, Then job hoàn tất trên CPU, `ai://runtime-changed{reason:'cpu_fallback'}` một lần; Given hủy giữa chừng, Then dừng ≤ 200 ms, không panic.
  - Kiểm chứng: TC-INT-SEG-004, TC-INT-AI-007, TC-INT-AI-014
- **AC-M05-08** (REQ-M05-12)
  - Given 60 ảnh, When chạy CPU fp32 hai lần và DirectML fp32, Then CPU bit-identical; DirectML vs CPU IoU ≥ 0,98 mọi lớp ≥ 1 % diện tích; `classic_sky` bit-identical CPU.
  - Kiểm chứng: TC-UNIT-SEG-001, TC-INT-SEG-005
- **AC-M05-09** (REQ-M05-14)
  - Given bộ eval người phân nhóm Monk (n ≥ 30 người/nhóm hoặc ghi "không đủ dữ liệu"), When chạy `person_seg`/`subject`, Then chênh IoU giữa nhóm ≤ 5 điểm % (gate), báo cáo CI95 bootstrap và đánh dấu nếu > 3.
  - Kiểm chứng: TC-GOLD-SEG-004, TC-INT-AI-011
- **AC-M05-10** (REQ-M05-15, REQ-M05-13)
  - Given ảnh 24MP Tier B (DirectML) và CPU Tier B, When đo p95 `A05` tổng (người + chủ thể + refine), Then ≤ 0,5 s GPU và ≤ 2,5 s CPU (≪ NFR-011 < 2 s / < 8 s); trong khi A05 chạy CPU, kéo slider p95 khung ≤ 1,1 × baseline.
  - Kiểm chứng: TC-PERF-SEG-001, TC-PERF-SEG-002
- **AC-M05-11** (REQ-M05-16)
  - Given proxy đếm mạng + log `trace` + crash bundle giả lập, When tạo 20 mask M05, Then 0 byte mạng, log không có toạ độ/thống kê màu/đường dẫn đầy đủ.
  - Kiểm chứng: TC-INT-SEG-006
- **AC-M05-12** (REQ-M05-17)
  - Given UI vi và en, When duyệt nút Chọn chủ thể/trời/nền/người bằng bàn phím, Then mỗi nút có tooltip ≤ 80 ký tự, trạng thái `pending`/gợi ý/chưa khả dụng đọc được bằng trình đọc màn hình; không mặt/không trời → hướng dẫn hiển thị, không lỗi.
  - Kiểm chứng: TC-E2E-SEG-001, TC-E2E-011

## 5. Ngân sách phi chức năng
Đề xuất — DirectML **chưa đo** (F03); số CPU suy từ F03 (Selfie 256² ≈ 110–134 ms p95/lượt). 24MP, ảnh có 1–2 người, mask res 4096, session ấm, p95.
| Chỉ số | Tier A GPU | Tier B GPU | Tier C | CPU (Tier B) | TC |
|---|---|---|---|---|---|
| `person_seg`: 1 lượt toàn ảnh + 2 ROI (3 × 256²) | ≤ 15 ms | ≤ 40 ms | ≤ 100 ms | ≤ 450 ms | TC-PERF-SEG-001 |
| `classic_sky` @2048 (CPU, rayon) | ≤ 150 ms | ≤ 250 ms | ≤ 400 ms | ≤ 400 ms | TC-PERF-SEG-001 |
| `classic_focus_saliency` @2048 | ≤ 100 ms | ≤ 200 ms | ≤ 350 ms | ≤ 350 ms | TC-PERF-SEG-001 |
| Guided refine 1 plane @4096 | ≤ 30 ms | ≤ 80 ms | ≤ 250 ms | ≤ 900 ms | TC-PERF-SEG-001 |
| **Tổng một task (người/chủ thể/trời)** | **≤ 0,2 s** | **≤ 0,5 s** | **≤ 1,0 s** | **≤ 2,5 s** | TC-PERF-SEG-001 |
| Cache hit → `ai://mask-ready` | ≤ 50 ms | | | | TC-PERF-SEG-003 |
| Ảnh hưởng tới slider khi A05 chạy nền CPU | ≤ +10 % p95 | | | | TC-PERF-SEG-002 |
- **VRAM:** Segmenter fp32 ≤ 40 MB resident; refine ≤ 200 MB đỉnh (dùng chung buffer A04); trong `ai_budget` (REQ-M02-14) và NFR-018. **RAM:** đỉnh ≤ 250 MB ở 61MP. **Đĩa:** plane nén ≤ 2 MB/task/ảnh. **Kích thước model:** Segmenter ≈ 0,5 MB (bundled theo M04); không model M05 mới nào bắt buộc tải ở 1.0.
- **Chất lượng (IoU nhị phân α ≥ 0,5):**
| Task | Nguồn 1.0 | Mục tiêu | Ship floor (áp tự động) | Nguồn ngưỡng |
|---|---|---|---|---|
| `subject` (có người) | segmenter/multiclass + chọn người chính | ≥ 0,90 | ≥ 0,85 | FR-065 (TC-INT-AI-005 ghi 0,92 — Q3) |
| `person_seg` | segmenter/multiclass đa ROI | ≥ 0,90 | ≥ 0,85 | FR-065 |
| `subject` (không người) | classic_focus_saliency | ≥ 0,70 trên 70 % ảnh | không áp tự động (luôn "gợi ý") | — |
| `sky` | classic_sky | ≥ 0,88 | ≥ 0,85 | FR-066 (0,92 — chỉ đạt với Track B; Q2) |
| `sky` | model Track B (v1.1) | ≥ 0,92 | ≥ 0,90 | FR-066, TC-INT-AI-005 (0,93 — Q3) |
| Boundary-F 2 px (subject/person) | | ≥ 0,80 | ≥ 0,75 | — |
| Bias Monk (person/subject) | | ≤ 3 điểm % | ≤ 5 điểm % | DEC-031 |
| GPU vs CPU IoU | | ≥ 0,98 | ≥ 0,98 | DEC-033 |

## 6. UX, i18n, tooltip, hướng dẫn
- **Key hiện có:** `edit.mask.subject`, `edit.mask.sky`, `edit.mask.background`. **Key mới (DEC-007):** `edit.mask.person_all` (Chọn mọi người), `edit.mask.ai_suggestion` (nhãn "gợi ý"), `edit.mask.ai_regenerated`, `edit.mask.sky_none` (không tìm thấy trời), `edit.mask.subject_none`; dùng chung `edit.mask.ai_pending`, `edit.mask.ai_unavailable` (M01) — mỗi key đủ 4 trường.
- **Tooltip mẫu:** `edit.mask.sky.tooltip_long` cập nhật: "Bản này dùng thuật toán phát hiện trời chạy hoàn toàn trên máy; kiểm tra viền cây, dây điện; tinh bằng cọ Trừ." — không hứa "AI" khi `source = classic` (Constitution 7.2 mô tả trung thực).
- **Sổ hướng dẫn:** `05-mask-chinh-cuc-bo#mask-ai` (chủ thể/trời/người, giới hạn từng loại, nhãn "gợi ý"), mục mới `#mask-ai-tao-lai` (vì sao mask được tạo lại khi model đổi), `12-cau-hoi-thuong-gap#ai-chay-cham` (CPU nền).
- **Rào chắn thẩm mỹ:** mask không đổi pixel; "gợi ý" không bao giờ được preset/Một chạm áp tự động (Constitution 7.3/7.4).
- **A11y:** trạng thái có văn bản + `aria-live=polite` khi mask sẵn sàng; nút điều hướng bàn phím.

## 7. Dữ liệu & hợp đồng
- `contracts/models.lock.m05.json` — entry dùng lại (Segmenter/Multiclass tham chiếu M04) + ứng viên đánh giá (`dev_only`, YELLOW) + chỗ cho Track B `literaw-sky-seg`.
- `contracts/seg_types.rs` — trait `SceneSegmenter`, `SkyDetector`, `SaliencyFallback`, struct `SegOptions`, `SegResult`, lớp `MaskClass::{Subject, Sky}` bổ sung cho M04 `MaskClass`.
- `contracts/sky-classic.md` — đặc tả thuật toán `classic_sky` và `classic_focus_saliency` (clean-room từ bài báo công khai), tham số, tất định.
- `contracts/ipc-seg.md` — `mask_ai_generate` (task M05), event, vòng đời trạng thái, tham chiếu sidecar.

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** M02 (gate/cache/scheduler), M03 (FaceSet cho ROI người), M04 (entry Segmenter/Multiclass, `MaskSet`, A04, guided filter), M01 (thành phần `ai`, pending), P02 (node A05 — CHG mở rộng CHG-001), P11 (pyramid/tile), F03/ADR-013 (provider; DirectML chưa đo), BLK-002 (ảnh eval có release), BLK-007 (máy GPU).
- **License (chi tiết `contracts/models.lock.m05.json`):** Segmenter weights GREEN có điều kiện (#6404), dataset không công bố → verdict YELLOW trong lock M04 (Legal cần ký chấp nhận rủi ro dataset); MODNet (Apache code+weights, dataset PPM-100/train **?**), U²-Net (DUTS **?**), IS-Net (DIS5K Terms of Use), BiRefNet (dataset gồm NC), SAM/SAM2 (SA-1B research license; SA-V **?**), RMBG (NC **?**), RVM (GPL) → **không ship**. Không có model trời mở đã xác minh → cổ điển + Track B.
- **Rủi ro:** (1) `classic_sky` không đạt FR-066 0,92 trên cảnh khó (cây dày, sương, đêm) → floor 0,85 + "gợi ý" + Track B. (2) Selfie Segmenter huấn luyện cho selfie cận cảnh → toàn thân/người xa kém → ROI thân theo mặt; người không thấy mặt (quay lưng) chỉ có lượt toàn ảnh. (3) Dataset Segmenter không công bố → bias chưa biết → gate Monk. (4) DirectML chưa đo → CPU nền vẫn trong NFR-011. (5) Guided filter thuộc rà soát FTO (RISK-018). (6) Ảnh không người không có subject chất lượng cao ở 1.0 (thua kỳ vọng "Select Subject" của Lightroom) — PO quyết (Q1).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q1 — PO chấp nhận 1.0: "Chọn chủ thể" chỉ đạt FR-065 khi ảnh có người; ảnh không người chỉ có "gợi ý" cổ điển? Phương án khác: xin Legal duyệt YELLOW (MODNet/BiRefNet) — trái chính sách §1 của ma trận license (không dựa lập luận "privity"). — PO + Legal — S4
- [ ] Q2 — FR-066 (IoU ≥ 0,92, "không nuốt cây/mây mỏng") không bảo đảm với `classic_sky`. Đề xuất: floor 0,85 cho 1.0 + Track B model trời tự huấn luyện (≥ 3 000 ảnh phong cảnh sở hữu/có license, gán nhãn bán tự động). Cần CHG FR-066 hoặc PO chấp nhận ngoại lệ có hạn. — PO + AI Eng — S4
- [ ] Q3 — Ngưỡng mâu thuẫn: FR-065 subject 0,90 vs TC-INT-AI-005 0,92; FR-066 sky 0,92 vs TC-INT-AI-005 0,93. Spec theo FR (0,90/0,92) — QA sửa 03_INTEGRATION_TEST_PLAN. — QA + BA — S4
- [ ] Q4 — Track B trời/chủ thể: dùng SAM2 (Apache weights, SA-1B research) làm **công cụ gán nhãn** cho ảnh sở hữu — nhãn sinh ra có bị ràng buộc bởi điều khoản dataset? (cùng câu hỏi M04 appendix Track B). — Legal — trước S7
- [x] Q5 — Đã đóng bởi DEC-156: A05 định nghĩa trong SPEC-P02 REQ-P02-23 (bảng nút phụ, `path-to-node.md`). Ghi chú gốc: Node mới `A05 SceneSegmentation` cần mở rộng CHG-001 (P02) — Tech Lead tạo CHG bổ sung hoặc gộp. — Tech Lead — S3
- [ ] Q6 — Event: DEC-030 yêu cầu tác vụ dài dùng `job://*`; M04 đã định nghĩa `ai://mask-ready`. Spec dùng cả hai (`job://progress{kind:'ai_seg'}` + `ai://mask-ready` cho trạng thái mask). Cần DEC xác nhận `ai://mask-ready` là ngoại lệ hợp lệ. — Tech Lead — S3
- [ ] Q7 — M02 REQ-M02-20 đưa `provider_class` vào khóa cache, trái DEC-033/CHG-001 (không đưa vào khóa đĩa). Spec theo DEC-033; M02 cần sửa. — AI Eng + Tech Lead — S3
- [ ] Q8 — Có cho phép "ghim" phiên bản model cũ để mask không đổi khi model cập nhật (ảnh đã giao khách)? Spec 1.0: không ghim; tạo lại + thông báo; export dùng cache nếu còn. — PO + Tech Lead — S4
- [ ] Q9 — Segmenter verdict trong lock M04 là YELLOW (dataset không công bố): Legal cần ký `approval` chấp nhận rủi ro dataset trước khi ship (MODEL_UNAPPROVED). — Legal — trước M-Beta
- [ ] Q10 — Bộ eval: ≥ 200 chân dung (dùng chung M04) + ≥ 150 phong cảnh có nhãn trời + 50 ảnh sản phẩm — nguồn có release/license (BLK-002), chi phí gán nhãn. — QA + PM — S3
