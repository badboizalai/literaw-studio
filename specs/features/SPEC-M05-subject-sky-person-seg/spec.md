---
id: SPEC-M05
title: "Mask AI subject / sky / person: Selfie Segmenter qua gate cho người, trời cổ điển, gợi ý chủ thể không người, node A05, vòng đời mask AI (cache, phiên bản, CPU fallback), mIoU + latency + bias"
status: Approved
version: 0.2
owner: AI/Retouch Engineer (A/R) · Imaging Lead (C — trời cổ điển, guided refine) · Tech Lead (C — node A05/cache) · QA (C — eval/bias) · Legal (C — license model/dataset) · PO (C — phạm vi phát hành 1.0)
refs:
  fr: [FR-065, FR-066, FR-067, FR-068, FR-070]
  us: [US-051, US-052, US-053]
  nfr: [NFR-004, NFR-011, NFR-018, NFR-021, NFR-034, NFR-045, NFR-046, NFR-064]
  adr: [ADR-006, ADR-013]
  dec: [DEC-001, DEC-004, DEC-007, DEC-010, DEC-011, DEC-030, DEC-031, DEC-033, DEC-035, DEC-040, DEC-052, DEC-065, DEC-068, DEC-069, DEC-070, DEC-151, DEC-154, DEC-156]
  imp: [IMP-AI-007, IMP-MSK-006, IMP-AI-012]
  risk: [RISK-004, RISK-005, RISK-008, RISK-013, RISK-018]
  blk: [BLK-002, BLK-007, BLK-008]
  depends: [SPEC-M02, SPEC-M03, SPEC-M04, SPEC-M01, SPEC-P02, SPEC-P11, SPEC-P13, SPEC-F03, SPEC-F04]
  consumers: [SPEC-M01, SPEC-R07, SPEC-L05, SPEC-U04]
---
# SPEC-M05 — Mask AI chủ thể / bầu trời / người

> Hiến chương 1 (offline), 2 (không phá hủy), 3, 4.2, 7.4 (đa dạng màu da), 8.3 (license thương mại), 9 (clean-room), 12. Hợp đồng nền: M02 (license/runtime/cache), M04 (`MaskSet`, R8, khung O, A04), M01 (kết hợp/cọ/overlay), P13 (sidecar v3).

## 1. Bối cảnh & mục tiêu
"Chọn chủ thể" (US-051), "Chọn bầu trời" (US-052) và "Chọn mọi người" (US-053) tạo vùng chỉnh cục bộ trên máy. V1 dùng Selfie Segmenter 2 lớp cho người khi đã qua gate M02, `classic_focus_saliency` để gợi ý chủ thể không người, và `classic_sky` cho trời (Concept Q-12). `A05 SceneSegmentation` tính mask nền, A04 cấp plane cho M01 và sidecar chỉ lưu tham chiếu.

## 2. Phạm vi
- V1: `person` (mọi người, một plane), `subject` (chủ thể chính), `sky`, chọn nền bằng đảo mask chủ thể. Dùng cấp Reduced của đường phân tích người (Segmenter); nếu Segmenter chưa đủ điều kiện thì đường người không khả dụng và M04 có thể dùng Basic cho các tác vụ riêng của M04.
- Tinh biên qua joint bilateral của M01/M04, cache theo DEC-033/069, tái tạo từ sidecar, hủy, CPU fp32 và fallback do M02. Đánh giá IoU, Boundary-F, latency theo tier và bias Monk.
- **Ngoài phạm vi:** Sky replacement (ghép/thay nền trời); tách bộ phận người (M04), kết hợp/cọ/overlay mask (M01). **Hoãn sau v1:** Track B cho trời/chủ thể, công cụ gán nhãn bằng model bên thứ ba, benchmark model thử nghiệm, chọn đối tượng bằng click/prompt, dùng Multiclass cho M05, ghim model theo ảnh, và guided filter (chỉ xét qua CHG khi rõ RISK-018).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-M05-01 | Ubiquitous | Mọi suy luận SHALL qua `ModelRegistry` và `license_gate` (M02). V1 chỉ dùng `mediapipe-selfie-segmenter` từ lock chính. `ship:true` cần đủ bằng chứng ba lớp license, verdict GREEN hoặc YELLOW có `approval` còn hiệu lực, cùng ONNX fp32 đã xác nhận parity. | DEC-001, REQ-M02-02, REQ-M04-01, Constitution 8.3, BR-032 |
| REQ-M05-02 | Event | WHEN cần plane `person`, hệ thống SHALL chạy `SelfieSegmenter`: một lượt toàn ảnh analysis stretch 256² và tối đa 6 ROI thân theo diện tích mặt M03, hợp nhất xác suất bằng feather của M04. ROI vuông cạnh `8·face_h`, tâm dịch xuống `2,5·face_h` theo roll rồi kẹp trong ảnh. Khi A02 không có mặt dùng được, chỉ chạy lượt toàn ảnh. | FR-065, REQ-M04-02 |
| REQ-M05-03 | Ubiquitous | `subject` SHALL lấy từ plane `person` nếu diện tích (α ≥ 0,5) ≥ 1 % ảnh: hợp các thành phần chứa mặt có diện tích ≥ 25 % mặt lớn nhất, cộng thành phần không có mặt nhưng diện tích ≥ 25 % thành phần lớn nhất và giao vùng trung tâm 60 %. Nếu diện tích người dưới ngưỡng và A02 thành công với FaceSet rỗng, hoặc thuộc nhánh gợi ý REQ-M05-09, dùng `classic_focus_saliency`. Nếu có mặt nhưng plane người dưới ngưỡng, trả mask rỗng với `lowConfidence`. | FR-065, US-051 |
| REQ-M05-04 | Ubiquitous | `sky` SHALL dùng `classic_sky` trong v1 theo `contracts/sky-classic.md`: biên trời theo cột, GMM trời/đất trong Oklab, xác suất từ màu/kết cấu/liên thông, tinh biên joint bilateral để giữ cành và mây mỏng. | FR-066, US-052, Concept Q-12 |
| REQ-M05-05 | Ubiquitous | `classic_focus_saliency` SHALL kết hợp độ nét (Laplacian đa tỉ lệ, chuẩn hóa nhiễu), tương phản Oklab với dải biên và tiên nghiệm trung tâm, lấy ngưỡng Otsu, giữ thành phần lớn nhất có tâm trong 80 % giữa ảnh và tinh biên theo contract. Kết quả có `confidence ≤ 0,6` và luôn là gợi ý thủ công. | FR-065 |
| REQ-M05-06 | Ubiquitous | Mọi plane M05 SHALL dùng `MaskSet` và `MaskPlane` R8 tuyến tính của M04 (khung O, cạnh dài min(cạnh gốc, 4096)), lớp toàn cục `person`, `subject`, `sky`, `confidence ∈ [0,1]`, `MaskSource::{Segmenter, Classic}`. Preview/export SHALL lấy qua A04, sample song tuyến và joint bilateral theo REQ-M04-06, với halo đủ kín đường nối tile. Nền dùng `invert:true` trên mask chủ thể có kết quả hợp lệ. | REQ-M04-06, REQ-M04-07, REQ-M01-12 |
| REQ-M05-07 | Ubiquitous | `A05 SceneSegmentation` SHALL đọc A01 và A02 khi cần mặt. Khóa dùng `literaw_core::graph::analysis_key` với hash task/tùy chọn và `faceset_hash` nếu dùng A02, `analysis_ctx_hash` và danh sách model@version theo thứ tự cố định. Khóa đĩa qua `AiCachePort` độc lập provider/precision. Thay đổi chỉnh sáng tạo SHALL không chạy lại A05. | DEC-033, DEC-069, DEC-156, REQ-P02-23, REQ-P02-26, REQ-M02-20 |
| REQ-M05-08 | Event | WHEN `mask_ai_generate` nhận tác vụ M05 (§7), hệ thống SHALL trả `{jobId}` ≤ 20 ms nếu tính nền (UI hiển thị pending), hoặc kết quả cache ≤ 50 ms. Tạo mask và một entry History khi có kết quả; mỗi job kết thúc bằng đúng một event terminal F04. Kết quả nền thành công phát `job://done` với `summary.kind = "ai.mask"`. | FR-065, FR-066, REQ-F04-10, REQ-M04-16, DEC-030, DEC-068 |
| REQ-M05-09 | State | WHILE Segmenter không chạy được, `person` và `subject` có mặt hoặc chưa biết có người SHALL báo chưa khả dụng. `E_MODEL_REQUIRED` và hộp tải chỉ dùng cho model đủ điều kiện nhưng thiếu tệp, `E_AI_FAILED` với `reason:license_gate/revoked` khi bị chặn. `subject` chỉ vào nhánh gợi ý khi A02 thành công và không có mặt. `sky` vẫn chạy cổ điển. Mask đã có trong sidecar có thể tiếp tục render từ cache cục bộ theo REQ-M02-19. | REQ-M02-03, REQ-M02-06, REQ-M02-19 |
| REQ-M05-10 | Event | WHEN mở ảnh có tham chiếu M05 mà cache trống hoặc phiên bản thay đổi, hệ thống SHALL tính lại bằng đường hiện hành đủ điều kiện, giữ nguyên cọ/tinh chỉnh/tên/điều chỉnh, cập nhật tham chiếu ở lần lưu kế tiếp và báo một lần nếu phiên bản đổi. Khi không thể tạo lại, giữ tham chiếu cũ; dùng cache cũ hợp lệ nếu còn hoặc hiển thị chưa khả dụng. | DEC-033, REQ-M02-19, REQ-M04-16, REQ-P13-28 |
| REQ-M05-11 | Unwanted | IF provider GPU đủ điều kiện nhưng suy luận lỗi/NaN/mất thiết bị THEN M02 SHALL chạy lại trên CPU fp32 ở nền. IF người dùng hủy hoặc đóng ảnh THEN job SHALL dừng ≤ 200 ms, không ghi mask mới hoặc History, và giữ nguyên tham chiếu đã lưu khi hủy tạo lại. | REQ-M02-13, REQ-M02-16, DEC-052 |
| REQ-M05-12 | Ubiquitous | Suy luận SHALL dùng fp32. CPU và đường cổ điển SHALL bit-identical giữa các lần chạy. Nếu bật provider GPU cho model sau khi qua gate M02, SHALL đạt IoU ≥ 0,98 so với CPU fp32 cho mọi lớp chiếm ≥ 1 % ảnh. | DEC-033, DEC-052, NFR-034 |
| REQ-M05-13 | Ubiquitous | Áp tự động trong Một chạm/preset SHALL chỉ bật khi đạt ngưỡng §5, có dữ liệu kiểm chứng và qua các gate liên quan. Mask thấp tin cậy hoặc nhánh gợi ý chỉ tạo theo yêu cầu và có nhãn gợi ý. Nền kế thừa điều kiện của chủ thể. | FR-065, FR-066 |
| REQ-M05-14 | Ubiquitous | `person` và `subject` có người SHALL được kiểm thử theo Monk (1–3, 4–5, 6–7, 8–10). Chênh IoU giữa nhóm ≤ 5 điểm % là gate, mục tiêu ≤ 3; mỗi nhóm cần ≥ 30 người và đạt floor của lớp. Thiếu dữ liệu hoặc không đạt SHALL chặn áp tự động. | DEC-031, Constitution 7.4 |
| REQ-M05-15 | Ubiquitous | M05 SHALL dùng `InferenceService` với `Priority::Interactive` và `VramBudgeter` của M02. A05 trên CPU SHALL chạy nền, nhường render tương tác và giữ p95 khung ≤ 1,1 × baseline đạt NFR-004. | DEC-035, REQ-M02-14, REQ-M02-16, NFR-004 |
| REQ-M05-16 | Ubiquitous | Ảnh, tensor, mask và thống kê M05 SHALL chỉ tồn tại cục bộ (RAM/GPU/`AiResultCache`); không log toạ độ/thống kê màu; không gửi mạng/telemetry/crash. | Constitution 1.3–1.4, REQ-M02-17, NFR-046 |
| REQ-M05-17 | Ubiquitous | Mọi nút M05 SHALL có `ToolKey` 4 trường theo §6 (tooltip ngắn ≤ 80 ký tự); trạng thái có văn bản cục bộ hóa và đọc được bằng trình đọc màn hình. | Constitution 5, 6, 11, DEC-007, DEC-010 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-M05-01** (REQ-M05-01, REQ-M05-09)
  - Given fixture Segmenter đủ điều kiện, When chọn trời và chủ thể trên ảnh chân dung, Then `sky.source = Classic`, `subject.source = Segmenter`. Given model thiếu tệp nhưng được phép tải, Then tác vụ người trả `E_MODEL_REQUIRED` + hộp thoại. Given license bị chặn hoặc thu hồi, Then nhánh người bị vô hiệu và không đề nghị tải. Trời vẫn dùng cổ điển; ảnh có A02 rỗng hợp lệ có thể tạo gợi ý chủ thể. Kiểm lock chính qua `speclint models --profile release`.
  - Kiểm chứng: TC-INT-SEG-001
- **AC-M05-02** (REQ-M05-02, REQ-M05-03, REQ-M05-13)
  - Given bộ eval chân dung ≥ 200 ảnh (plan §5; gồm nhóm cưới/kỷ yếu 10+ người, toàn thân, ngược sáng), When chạy CPU fp32, Then IoU `subject` ≥ 0,90 (FR-065), `person` ≥ 0,90, Boundary-F (2 px) ≥ 0,75; ảnh 1 người: subject = người đó (IoU ≥ 0,90).
  - Kiểm chứng: TC-GOLD-SEG-001
- **AC-M05-03** (REQ-M05-04, REQ-M05-13)
  - Given bộ eval phong cảnh ≥ 150 ảnh (trời xanh, mây dày, hoàng hôn, sương, đêm, tán cây, đường dây, kiến trúc), When chạy `classic_sky`, Then IoU trung bình ≥ 0,85 (ship floor cổ điển) và báo cáo theo lát cắt; tỉ lệ pixel cây/cành (nhãn) bị gán trời (α ≥ 0,5) ≤ 5 %, mây mỏng (nhãn trời) bị bỏ sót ≤ 10 %; ảnh trong nhà/không trời → mask rỗng + `lowConfidence`. Ngoại lệ v1 theo Q2 chỉ chấp nhận floor 0,85 cùng các ngưỡng cây/mây ở trên; kết quả dưới 0,92 không đánh dấu FR-066 đạt.
  - Kiểm chứng: TC-GOLD-SEG-002
- **AC-M05-04** (REQ-M05-05)
  - Given 50 ảnh sản phẩm/thú cưng/hoa có DoF nông, When `subject` không người, Then IoU ≥ 0,70 trên ≥ 70 % ảnh, mọi kết quả `confidence ≤ 0,6`, UI ghi "gợi ý", Một chạm không tự áp.
  - Kiểm chứng: TC-GOLD-SEG-003
- **AC-M05-05** (REQ-M05-06)
  - Given ảnh 61MP có `subject`, When export tile 1024² và áp exposure +0,5 qua mask, Then ΔE00 max ≤ 0,1 tại biên tile so với toàn khung; Boundary-F full-res ≥ 0,75.
  - Kiểm chứng: TC-INT-SEG-002
- **AC-M05-06** (REQ-M05-07, REQ-M05-10)
  - Given ảnh đã có `sky` cache, When đổi `exposure.ev`, nhóm `hsl` và `look.lut_id` 50 lần, Then span `A05` = 0; Given sidecar ghi `model …@1.0.0` và lock có `@1.1.0`, When mở ảnh, Then A05 chạy lại, thành phần brush tinh của người dùng giữ nguyên, thông báo hiển thị đúng một lần, sidecar lưu `@1.1.0` sau lần ghi kế tiếp; khóa đĩa giống nhau khi chạy CPU và GPU.
  - Kiểm chứng: TC-INT-SEG-003, TC-INT-AI-010
- **AC-M05-07** (REQ-M05-08, REQ-M05-11)
  - Given ảnh chưa có cache, When `mask_ai_generate{task:'subject'}`, Then trả `{jobId}` ≤ 20 ms, UI hiện đang phân tích và `job://done{summary:{kind:'ai.mask',…}}` tới sau; cache hit ≤ 50 ms có kết quả ngay. Given provider GPU đủ điều kiện bị ép lỗi, Then job hoàn tất trên CPU và phát `ai://runtime-changed{reason:'cpu_fallback'}` khi đổi provider. Given hủy giữa chừng, Then dừng ≤ 200 ms, nhận `job://cancelled` và không phát sinh mask/History.
  - Kiểm chứng: TC-INT-SEG-004, TC-INT-AI-007, TC-INT-AI-014, TC-PERF-SEG-003
- **AC-M05-08** (REQ-M05-12)
  - Given 60 ảnh, When chạy CPU fp32 hai lần, Then CPU và `classic_sky` bit-identical. Trước khi bật DirectML cho Segmenter, chạy đối chứng IoU ≥ 0,98 cho mọi lớp ≥ 1 % diện tích.
  - Kiểm chứng: TC-UNIT-SEG-001, TC-INT-SEG-005
- **AC-M05-09** (REQ-M05-14)
  - Given bộ eval người phân nhóm Monk (n ≥ 30 người/nhóm hoặc ghi "không đủ dữ liệu"), When chạy `person`/`subject`, Then để bật áp tự động, tất cả nhóm phải đủ mẫu, đạt floor và chênh IoU ≤ 5 điểm %; báo cáo CI95 bootstrap và đánh dấu nếu > 3.
  - Kiểm chứng: TC-GOLD-SEG-004
- **AC-M05-10** (REQ-M05-15, REQ-M05-13)
  - Given ảnh 24MP trên Tier B, When đo p95 tổng mỗi tác vụ A05 gồm tinh biên, Then ≤ 2,5 s CPU và ≤ 0,5 s khi model đủ điều kiện bật GPU; trong khi A05 chạy CPU, kéo slider p95 khung ≤ 1,1 × baseline đạt NFR-004.
  - Kiểm chứng: TC-PERF-SEG-001, TC-PERF-SEG-002
- **AC-M05-11** (REQ-M05-16)
  - Given proxy đếm mạng + log `trace` + crash bundle giả lập, When tạo 20 mask M05, Then 0 byte mạng, log không có toạ độ/thống kê màu/đường dẫn đầy đủ.
  - Kiểm chứng: TC-INT-SEG-006
- **AC-M05-12** (REQ-M05-17)
  - Given UI vi và en, When duyệt nút Chọn chủ thể/trời/nền/người bằng bàn phím, Then mỗi nút có tooltip ngắn ≤ 80 ký tự, trạng thái `pending`/gợi ý/chưa khả dụng đọc được bằng trình đọc màn hình; không mặt/không trời → hướng dẫn hiển thị, không lỗi.
  - Kiểm chứng: TC-E2E-SEG-001

## 5. Ngân sách phi chức năng
Ngân sách kiểm chứng, chưa có số đo Segmenter ONNX hoặc DirectML. Lock hiện chỉ khai báo CPU cho Segmenter. Chỉ đo luồng model GPU để xét bật provider khi đủ điều kiện M02. Đầu vào 24MP, ảnh có 1–2 người, mask res 4096, session ấm, p95.
| Chỉ số | Tier A GPU | Tier B GPU | Tier C | CPU (Tier B) | TC |
|---|---|---|---|---|---|
| `person`: 1 lượt toàn ảnh + 2 ROI (3 × 256²) | ≤ 15 ms | ≤ 40 ms | ≤ 100 ms | ≤ 450 ms | TC-PERF-SEG-001 |
| `classic_sky` @2048 (CPU, rayon) | ≤ 150 ms | ≤ 250 ms | ≤ 400 ms | ≤ 400 ms | TC-PERF-SEG-001 |
| `classic_focus_saliency` @2048 | ≤ 100 ms | ≤ 200 ms | ≤ 350 ms | ≤ 350 ms | TC-PERF-SEG-001 |
| Tinh biên joint bilateral 1 plane @4096 | ≤ 30 ms | ≤ 80 ms | ≤ 250 ms | ≤ 900 ms | TC-PERF-SEG-001 |
| **Tổng một task (người/chủ thể/trời)** | **≤ 0,2 s** | **≤ 0,5 s** | **≤ 1,0 s** | **≤ 2,5 s** | TC-PERF-SEG-001 |
| Cache hit → trả kết quả IPC | ≤ 50 ms | | | | TC-PERF-SEG-003 |
| Ảnh hưởng tới slider khi A05 chạy nền CPU | ≤ +10 % p95 | | | | TC-PERF-SEG-002 |
- **VRAM:** Segmenter fp32 ≤ 40 MB resident; refine ≤ 200 MB đỉnh (dùng chung buffer A04); trong `ai_budget` (REQ-M02-14) và NFR-018. **RAM:** đỉnh ≤ 250 MB ở 61MP. **Đĩa:** plane nén ≤ 2 MB/task/ảnh. **Model:** dùng entry Segmenter của M04; kích thước ONNX lấy từ lock sau T-M04-01.
- **Chất lượng (IoU nhị phân α ≥ 0,5):**
| Task | Nguồn 1.0 | Mục tiêu | Ship floor (áp tự động) | Nguồn ngưỡng |
|---|---|---|---|---|
| `subject` (có người) | Segmenter + chọn người chính | ≥ 0,90 | ≥ 0,90 | FR-065, Q3 |
| `person` | Segmenter đa ROI | ≥ 0,90 | ≥ 0,90 | AC-M05-02 |
| `subject` (không người) | classic_focus_saliency | ≥ 0,70 trên 70 % ảnh | không áp tự động (luôn "gợi ý") | — |
| `sky` | classic_sky | ≥ 0,88 | ≥ 0,85 và đạt ngưỡng cây/mây | Ngoại lệ v1 Q2; FR-066 ≥ 0,92 |
| Boundary-F 2 px (subject/person) | | ≥ 0,80 | ≥ 0,75 | — |
| Bias Monk (person/subject) | | ≤ 3 điểm % | ≤ 5 điểm % | DEC-031 |
| GPU vs CPU IoU | | ≥ 0,98 | ≥ 0,98 | DEC-033 |

## 6. UX, i18n, tooltip, hướng dẫn
- Nút hiện có `edit.mask.{subject,sky,background}`; T-M05-07 thêm `edit.mask.person_all`. Mỗi nút có `{label, tooltip_short, tooltip_long, guide_anchor}` trong cả vi/en. Sửa nhãn/tooltip trời cho thuật toán cổ điển cục bộ và chủ thể/nền cho giới hạn gợi ý khi không có người.
- Chuỗi trạng thái dùng `common.mask.{ai_pending,ai_unavailable}` (M01), `common.mask.ai_low_confidence` (M04), bổ sung `common.mask.{ai_suggestion,ai_regenerated,sky_none,subject_none}`. Lỗi dùng `common.error.*` theo F04. Dùng `aria-live="polite"` và điều hướng bàn phím.
- Guide vi/en `05-mask-chinh-cuc-bo#mask-ai` mô tả các loại mask, giới hạn và cách tinh bằng Thêm/Trừ; thêm `#mask-ai-tao-lai` cho vòng đời. Các gợi ý chỉ áp khi người dùng chủ động thao tác.

## 7. Dữ liệu & hợp đồng
- `contracts/models.lock.m05.json`: M05 không thêm entry, dùng lock chính và gate M02. `contracts/seg_types.rs`: tái dùng kiểu M04. `contracts/sky-classic.md`: thuật toán và tinh biên cổ điển.
- `contracts/ipc-seg.md`: mở rộng command M04 với `subject`, `sky`, `background`; chọn mọi người dùng `person` với `options.classes = ["person"]`. Dùng cùng loại job và kiểu thành công của M04/F04, lưu `masks[]` theo P13.
- P02 `params.schema.json` (params/2): không thêm path Develop cho A05. A02 đọc `ai.face.*`, A03 đọc `ai.parsing.*`. Định hướng nguồn và hash lens đã resolve từ `lens.profile_id` đi qua ngữ cảnh A01. `masks` là envelope tham số P02; P13 lưu `masks[]` cấp gốc sidecar, chỉnh qua lệnh mask của M01. Cấu hình Develop sáng tạo như `exposure.ev`, `hsl`, `look.lut_id` không thay đổi khóa A05.

## 8. Rủi ro & phụ thuộc
- **Người:** Segmenter YELLOW, `ship:true` theo ủy quyền của chủ dự án tới 2027-07-02 (CHG-0118), có ONNX fp32 đạt parity (T-M04-01). Multiclass giữ `ship:false` và nằm ngoài đường v1 của M05. Mô hình selfie có thể bỏ sót người xa/toàn thân hoặc quay lưng, nên kiểm chứng theo nhóm ảnh và Monk trước khi bật.
- **Trời:** cảnh đêm, sương, cành thưa và đường dây có thể dưới floor. Áp dụng ngoại lệ Q2 và báo cáo theo lát cắt. Guided filter hoãn vì RISK-018; dùng joint bilateral M01/M04 trong v1.
- **Tích hợp:** A05 có trong registry P02. IPC/persist chờ T-M04-10 vì `AiRef` M01 đã merge còn thiếu `capability` bắt buộc của P13. Các số đo provider/tier và tập eval có quyền sử dụng còn chờ BLK-007/BLK-002; xem `verification.md`.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q1 — V1 ưu tiên chủ thể là người (FR-065); ảnh không người chỉ nhận gợi ý cổ điển thủ công. Giữ phạm vi v1 và license gate, hoãn đánh giá MODNet/BiRefNet.
- [x] Q2 — Theo Concept Q-12, v1 dùng `classic_sky`; ngoại lệ v1 cho phép áp tự động từ IoU 0,85 nếu đạt ngưỡng cây/mây và có bằng chứng QA. Dưới floor chỉ gợi ý. FR-066 vẫn ghi 0,92; Track B hoãn sau v1.
- [x] Q3 — Giữ FR-065 0,90 và FR-066 0,92 làm chuẩn truy vết; TC-INT-AI-005 đang ghi 0,92/0,93. TC-GOLD-SEG-001/002 kiểm AC M05, kết quả trời theo ngoại lệ Q2 ghi riêng. Đợt sync QA cập nhật bảng test chung.
- [x] Q4 — Hoãn Track B và gán nhãn bằng SAM2 sau v1. Chỉ dùng ảnh/nhãn có quyền sử dụng cho v1; đánh giá pháp lý công cụ và nhãn sinh ra là điều kiện của CHG sau này.
- [x] Q5 — Dùng A05 `SceneSegmentation` đã có trong P02 REQ-P02-23 và registry, theo DEC-156. Input A01 (+ A02 khi cần), đầu ra qua A04, không thêm tham số Develop.
- [x] Q6 — Theo DEC-030/068 và M04/F04, tiến trình dùng JobKind `ai`, hoàn tất dùng `job://done` với `summary.kind = "ai.mask"`. Dùng event đổi runtime hiện có của M02 chỉ khi provider đổi.
- [x] Q7 — DEC-033/069 và REQ-M02-20 đã đồng bộ: dùng `analysis_key` của P02 và cache M02. Provider/precision không vào khóa đĩa, FaceSet và task vào phần hash theo §3.
- [x] Q8 — V1 không ghim model theo ảnh. Dùng cache cục bộ của tham chiếu cũ khi còn và chưa có bản tạo lại hợp lệ; tạo lại với phiên bản hiện hành và báo một lần khi đổi bản, giữ mọi chỉnh tay.
- [x] Q9 — Duyệt spec, giữ Segmenter YELLOW `ship:false` như lock chính. Chỉ bật sau khi Legal ghi `approval` dataset chưa công bố và T-M04-01 có ONNX fp32 qua parity. Nếu gate chưa đạt, mask người không khả dụng; Multiclass cũng giữ `ship:false`. **Cập nhật CHG-0118 (2027-01-02):** rủi ro dataset được chấp nhận theo ủy quyền của chủ dự án, không phải bởi Legal; Segmenter `ship:true`.
- [x] Q10 — Giữ ≥ 200 ảnh chân dung dùng chung M04 (đa nhóm Monk), ≥ 150 cảnh có nhãn trời và 50 ảnh sản phẩm/động vật/hoa có release hoặc license. T-M05-08 ghi nguồn và hash; ảnh ở kho riêng. Thiếu nhóm hoặc bằng chứng thì không bật áp tự động.
