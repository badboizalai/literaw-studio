---
id: CHG-0074
title: Duyệt SPEC-M05-subject-sky-person-seg (đóng câu hỏi mở Q1..Q10, đồng bộ hợp đồng, Draft→Approved)
spec: SPEC-M05-subject-sky-person-seg
status: Approved
owner: Tech Lead
---
# CHG-0074 — Duyệt SPEC-M05-subject-sky-person-seg (Gate S1/S2)

> Thực hiện theo ủy quyền duyệt của chủ dự án (tiền lệ `8dd2b61` / `CHG-0001`, `CHG-0052`). Đã đóng Q1…Q10 trong `specs/features/SPEC-M05-subject-sky-person-seg/spec.md` và chuyển `SPEC-M05` sang `Approved` (`spec.md` v0.2, `plan.md` v0.2; `tasks.md` → `Active` theo luật speclint, 12 task giữ `Todo`; `verification.md` giữ `Draft`). Phạm vi theo chủ dự án: hoàn tất v1 trước, không thêm tính năng; phần không cần cho v1 ghi **hoãn**. Không sửa spec `Approved` nào, không sửa `specs/README.md` hay `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md` (đợt sync sau).

## 1. Quyết định đóng câu hỏi mở (Q1…Q10)

| Câu hỏi | Quyết định | Căn cứ & tác động |
|---|---|---|
| **Q1** (chủ thể không người ở v1) | V1 ưu tiên chủ thể là người (FR-065); ảnh không có người chỉ nhận gợi ý thủ công qua `classic_focus_saliency` (`confidence ≤ 0,6`, không áp tự động). Hoãn đánh giá MODNet/BiRefNet. | DEC-065, Hiến chương 8.3, phạm vi v1. REQ-M05-03/05/13, AC-M05-04. |
| **Q2** (trời cổ điển vs FR-066 ≥ 0,92) | V1 dùng `classic_sky` theo Concept Q-12 & DEC-065. Ngoại lệ v1 cho phép áp tự động khi đạt ship floor IoU ≥ 0,85, cây/cành bị gán trời ≤ 5 %, mây mỏng bỏ sót ≤ 10 % và có bằng chứng QA; dưới floor chỉ gợi ý. FR-066 giữ nguyên mức 0,92 (dưới 0,92 không đánh dấu FR-066 đạt); Track B hoãn sau v1. | Concept Q-12, DEC-065, phạm vi v1. REQ-M05-04/13, AC-M05-03, T-M05-11. |
| **Q3** (ngưỡng FR vs TC-INT-AI-005) | Giữ ngưỡng FR-065 (0,90) và FR-066 (0,92) làm chuẩn truy vết; dùng `TC-GOLD-SEG-001/002` kiểm AC M05 và ghi riêng kết quả ngoại lệ Q2 cho trời. Đồng bộ ngưỡng `TC-INT-AI-005/011` trong đợt sync QA. | SDD §1, FR-065/066. AC-M05-02/03/09, `verification.md`. |
| **Q4** (SAM2 gán nhãn cho Track B) | Hoãn Track B và công cụ gán nhãn bên thứ ba sang sau v1. V1 chỉ dùng ảnh/nhãn có quyền sử dụng rõ ràng; rà soát pháp lý công cụ gán nhãn là điều kiện của CHG sau này. | Hiến chương 8–9, phạm vi v1. Plan §5, T-M05-08. |
| **Q5** (node `A05 SceneSegmentation`) | Đã đóng bởi DEC-156: dùng trực tiếp `A05 SceneSegmentation` trong `SPEC-P02` REQ-P02-23 và `literaw-core::graph::registry`, input A01 (+ A02 khi cần), đầu ra qua A04, không thêm path Develop. | DEC-070, DEC-156, REQ-P02-23. REQ-M05-07, plan §2.1, T-M05-05. |
| **Q6** (event `ai://mask-ready` vs `job://*`) | Bỏ `ai://mask-ready`; dùng JobKind `ai`, `job://progress` và `job://done` với `summary.kind = "ai.mask"` theo F04/M04. Giữ `ai://runtime-changed` hiện có của M02 chỉ khi provider đổi. | DEC-030, DEC-068, REQ-F04-10/21, `SPEC-M04` `ipc-parsing.md`. REQ-M05-08, `contracts/ipc-seg.md`. |
| **Q7** (`provider_class` trong khóa cache) | Không đưa provider/precision vào khóa đĩa: dùng `literaw_core::graph::analysis_key` + `AiCachePort` (M02). Hash đầu vào gồm task/tùy chọn và `faceset_hash` (khi dùng A02), `analysis_ctx_hash`, danh sách `model@version` theo thứ tự cố định. | DEC-033, DEC-069, REQ-P02-26, `crates/literaw-core/src/graph/cache.rs`. REQ-M05-07, AC-M05-06. |
| **Q8** (ghim phiên bản model theo ảnh) | Hoãn sau v1. Khi mở ảnh có tham chiếu M05 mà cache trống hoặc phiên bản thay đổi: tạo lại bằng đường hiện hành đủ điều kiện, giữ cọ/tinh chỉnh/điều chỉnh, cập nhật tham chiếu ở lần lưu kế tiếp và báo một lần; dùng cache cũ hợp lệ khi chưa có bản thay thế. | DEC-033, REQ-M02-19, REQ-P13-28. REQ-M05-10, AC-M05-06. |
| **Q9** (Segmenter YELLOW `ship:false`) | Duyệt spec nhưng giữ `mediapipe-selfie-segmenter` ở trạng thái YELLOW `ship:false` theo `models/models.lock.json`. Chỉ bật sau khi Legal ghi `approval` chấp nhận rủi ro dataset chưa công bố và T-M04-01 hoàn tất chuyển ONNX fp32 + parity. Khi chưa đạt gate, nhánh người/chủ thể có người không khả dụng (trời cổ điển vẫn chạy); `mediapipe-selfie-multiclass-256` giữ `ship:false` và nằm ngoài đường v1 của M05. | Hiến chương 8.3, `models/models.lock.json`, `CHG-0052` Q1. REQ-M05-01/09, `contracts/models.lock.m05.json`, T-M05-01. |
| **Q10** (bộ eval & quyền sử dụng) | Không chặn duyệt spec; thực hiện ở T-M05-08: ≥ 200 ảnh chân dung dùng chung M04 (đủ nhóm Monk n ≥ 30/nhóm), ≥ 150 phong cảnh có nhãn trời (đủ lát cắt khó), 50 ảnh sản phẩm/động vật/hoa có release/license; chỉ lưu metadata + hash trong repo. Thiếu mẫu hoặc bằng chứng quyền sử dụng thì chặn áp tự động. | DEC-031, Hiến chương 7.4, BLK-002. REQ-M05-13/14, AC-M05-09, T-M05-08/10/11. |

## 2. Đồng bộ với mã đã merge & spec Approved

- **Loại bỏ Multiclass & Track B khỏi đường v1:** `models/models.lock.json` đã ghi rõ `mediapipe-selfie-multiclass-256` không được duyệt cho v1 (`ship:false`); `contracts/models.lock.m05.json` rút về lock rỗng hợp lệ schema v2 (`models: []`), chỉ dùng lại `mediapipe-selfie-segmenter` từ lock chính qua gate M02, hoãn toàn bộ ứng viên `dev_only` và Track B.
- **Tinh biên: bỏ guided filter, dùng joint bilateral M01/M04:** đồng bộ với DEC-040/067 (RISK-018) và `CHG-0052`; tái dùng `EdgeAwareSmoother`/joint bilateral của `literaw-core::mask::refine` và `MaskRefine` (A04) đã merge trong `crates/literaw-core/src/analysis/mask_refine.rs`.
- **Tên task & hợp đồng IPC/sidecar:** bỏ tên dây `person_seg` (chỉ còn là tên cũ); dây IPC và sidecar dùng `task: "person"` (`options: { classes: ["person"] }`) cùng `subject`, `sky`, `background` (`background` lưu `ai.task: "subject"` + `invert: true` cấp mask). Không tạo event `ai://mask-ready`; dùng `job://done` với `summary.kind = "ai.mask"` và `JobKind::Ai` (`crates/literaw-app/src/ipc/jobs.rs`). Mã lỗi dùng đúng tập đóng `ErrorCode` (`common.error.*`, DEC-011/154); `E_MODEL_REQUIRED` giữ tham số `modelId`/`sizeMb` theo `crates/literaw-app/src/ipc/ai.rs`.
- **Không gian, kiểu & crate:** bỏ `literaw-pipeline` và `src-tauri`; điều phối tại `literaw-core::analysis::seg`, dùng `literaw-ai::parsing::{SelfieSegmenter, PersonSegmenter, MaskSet, MaskPlane, ParseError}` và `literaw-ai::face::{AnalysisSource, FaceSet}` đã merge (không tạo phụ thuộc `ai -> core`, CHG-0037). `MaskClass` giữ `Person = 8`, nối cuối `Subject = 25` và `Sky = 26` vào định dạng LRMK. Sidecar v3 theo `SPEC-P13` (`sidecar.schema.json#/$defs/ai_mask_ref`, `capability: "lite"`, vắng `face_ref` theo DEC-151).
- **P02 `params.schema.json`:** xác nhận không thêm path Develop cho A05; A05 đăng ký sẵn trong `crates/literaw-core/src/graph/registry.rs` (`sections: &[]`), bất biến trước `exposure.ev`, `hsl`, `look.lut_id`.
- **i18n & hướng dẫn:** giữ 3 nút có sẵn `edit.mask.{subject,sky,background}`, thêm `edit.mask.person_all` (4 trường theo DEC-007/010); chuỗi trạng thái dùng `common.mask.{ai_pending,ai_unavailable}` (M01), `common.mask.ai_low_confidence` (M04), bổ sung `common.mask.{ai_suggestion,ai_regenerated,sky_none,subject_none}`. Giữ anchor `05-mask-chinh-cuc-bo#mask-ai`, thêm `#mask-ai-tao-lai`.
- **`tasks.md`:** chuyển `status: Active`, 12 task `Todo` (bỏ task benchmark dev-only/Track B), mỗi task đủ `Depends` (chỉ ID tồn tại), `Files` (khớp bố cục repo thực tế), `Routing` hợp lệ và `Test trước`; `T-M05-06` phụ thuộc `T-M04-10` cho CHG `AiRef.capability` của M01.

## 3. Rủi ro còn lại & hạng mục theo dõi

1. **Nhánh người chưa sẵn sàng phát hành:** `mediapipe-selfie-segmenter` hiện là YELLOW `ship:false` và mới có tệp `.tflite` trong `models/models.lock.json` — cần Legal ký `approval` dataset chưa công bố và T-M04-01 hoàn tất chuyển ONNX fp32 + parity IoU ≥ 0,98. Nếu không đạt trước khi phát hành, v1 không có mask người/chủ thể có người (chỉ còn trời cổ điển và gợi ý không người).
2. **Chất lượng `classic_sky` trên cảnh khó:** dù có ngoại lệ v1 floor 0,85, cảnh đêm/sương/cành thưa/dây điện vẫn có rủi ro tụt dưới floor; cần xác minh sớm ở S-M05-1 (T-M05-03) và đánh giá đầy đủ ở T-M05-10 trước khi T-M05-11 cho bật áp tự động.
3. **Chất lượng biên joint bilateral và chủ thể toàn thân/nhóm đông:** độ nét biên khi nâng mask 256² bằng joint bilateral chưa đo; mô hình selfie có thể bỏ sót người xa/toàn thân/quay lưng (kiểm ở S-M05-2 / T-M05-02).
4. **Phụ thuộc chéo chưa xong:** ghi sidecar P13 phụ thuộc CHG thêm `AiRef.capability` vào M01 (theo dõi bởi T-M04-10); chưa có số đo GPU/DirectML (BLK-007) và bộ eval có release/nhãn Monk (BLK-002).
5. **Đợt sync tài liệu sau:** `specs/README.md`, `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md`, đối chiếu ngưỡng `TC-INT-AI-005/011` trong `docs/08-qa/03_INTEGRATION_TEST_PLAN.md` và cập nhật `FR-066` nếu cần sau số đo T-M05-10.
