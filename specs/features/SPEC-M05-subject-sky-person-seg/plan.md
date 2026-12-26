---
id: PLAN-M05
spec: SPEC-M05
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-M05 (Mask AI chủ thể / trời / người)

## 1. Kiểm tra hiến chương

| Điều | Cách đáp ứng |
|---|---|
| 1–2 Riêng tư và không phá hủy | Toàn bộ xử lý cục bộ; sidecar v3 lưu tham chiếu; cọ và chỉnh tay giữ nguyên khi tái tạo |
| 3 Hiệu năng | Worker nền, hủy qua F04/M02, `AiCachePort`; ngân sách §5 spec cần số đo T-M05-10/12 |
| 4.2 Tham chiếu | A05 CPU fp32; A04 dùng CPU/WGSL joint bilateral đã merge |
| 7.4 Đa dạng | Gate Monk DEC-031; kết quả chưa đủ bằng chứng chỉ dùng thủ công |
| 8 License | Segmenter lấy từ lock chính, chờ approval dataset và parity ONNX; Multiclass giữ `ship:false` |
| 9 Clean-room | Dùng mô tả công khai cho biên trời theo cột/GMM và độ nét/tương phản |
| 12 Ổn định | Hạ cấp tường minh, CPU fallback qua M02, hủy không để lại mask mới |

## 2. Thiết kế

### 2.1 Vị trí và đồ thị

- `literaw-core::analysis::seg` điều phối A05, chọn chủ thể, trời/saliency Oklab, tinh biên, cache. Dùng `literaw-ai::parsing::{SelfieSegmenter, PersonSegmenter}` và các hàm fuse đã merge, `FaceSet`/`AnalysisSource` của `literaw-ai::face`. AI không phụ thuộc core.
- Dùng A05 `NodeKind::Ai`, `CacheClass::High`, `sections: &[]` trong `literaw-core::graph::registry`. A01 cấp ảnh analysis sRGB8 cạnh dài ≤ 2048; A02 chỉ cần ở đường người/chủ thể. Cấp plane qua `literaw_core::analysis::mask_refine::MaskRefine::mask_at` của A04 với `face = None`, rồi đến N14.
- Tinh biên dùng `EdgeAwareSmoother`/joint bilateral của core (`mask::refine`, M01/M04). A05 dùng guide Oklab trung tính; A04 dùng guide trung tính của level đích và halo như REQ-M04-06. Guided filter hoãn theo RISK-018.
- `analysis_key(A05, params_hash, analysis_ctx_hash, models)` là khóa RAM/đĩa. Hash đầu vào A05 từ tác vụ và tùy chọn nội bộ cố định theo phiên bản, kèm `faceset_hash` nếu dùng A02, phân biệt rõ A02 chưa có và FaceSet rỗng. Danh sách model@version chứa các model thực sự tham gia đường tính, theo thứ tự cố định; với trời cổ điển dùng danh sách rỗng, `A05.impl_version` phân biệt bản thuật toán. Tái dùng `literaw_core::graph::analysis_ctx_hash` cho hash nguồn, định hướng, hash lens đã resolve từ `lens.profile_id`, kích thước analysis và phiên bản A01. `ai.face.*` có thể đổi A02; `ai.parsing.*` thuộc A03, không điều khiển budget 6 ROI của A05. Kết quả A04 dùng `mask_key` từ khóa A05 và tọa độ tile.
- P02 lưu tham số Developing, P13 lưu mask ở gốc sidecar v3 và M01 sở hữu thao tác mask. T-M04-10 theo dõi CHG đồng bộ `AiRef.capability` cho schema P13; T-M05-06 phụ thuộc việc đó.

### 2.2 Vòng đời

| Trạng thái | Xử lý và UI |
|---|---|
| Đang tính | M04/F04 trả `jobId`. UI theo dõi job; khi tái tạo tham chiếu đã lưu, dùng cache cũ hợp lệ nếu còn hoặc α = 0 theo M01 |
| Sẵn sàng | Cache hit trả kết quả ngay, job thành công phát `job://done` (`summary.kind = "ai.mask"`). Mask mới ghi một lần; gợi ý có nhãn |
| Tạo lại | Tự tái tạo khi mở ảnh/cache miss hoặc ngữ cảnh A01 đổi; giữ cọ/chỉnh tay. Khi model/phiên bản được thay thế hợp lệ, báo một lần và lưu ở lần ghi kế tiếp |
| Chưa khả dụng | Chỉ đề nghị tải khi file của model hợp lệ bị thiếu. Model bị khóa license hoặc thu hồi hiển thị lý do. Cache cục bộ xử lý theo REQ-M02-19 |
| Hủy hoặc lỗi | Terminal F04, không ghi mask mới. Bảo toàn tham chiếu cũ khi tái tạo thất bại; lỗi dùng `common.error.*` |

### 2.3 Người và chủ thể

- Dùng một lượt toàn ảnh qua `SelfieSegmenter` (sRGB8 stretch 256² NHWC RGB [0,1]), cùng tối đa 6 ROI vuông thân người theo diện tích mặt A02. Dùng `AnalysisSource::sample_affine` cho ROI xoay và hợp nhất xác suất bằng feather M04. Full/Multiclass hoãn. Đường chuyển đổi, canary và parity Segmenter do T-M04-01 sở hữu.
- Chọn thành phần chính với liên thông 8 hướng trên α ≥ 0,5 ở 1/4 độ phân giải mask, gán mặt theo tâm; dùng ngưỡng 25 %/60 % của REQ-M05-03. Ảnh có mặt nhưng mask người dưới ngưỡng cho kết quả rỗng, tin cậy thấp. Gợi ý cổ điển chỉ khi A02 chạy được và không có mặt, và Segmenter dưới ngưỡng người hoặc không khả dụng. Chọn nền dùng cùng kết quả chủ thể, đảo ở cấp mask.
- Dùng `InferenceService` với `Priority::Interactive` khi người dùng chờ, chạy nền khi tái tạo. M02 quản lý provider, fallback và VRAM; khi CPU chạy A05, nhường ở ranh giới stage để bảo vệ render tương tác.

### 2.4 Trời và saliency cổ điển

Xem `contracts/sky-classic.md`. Trời độc lập A02/Segmenter; cả hai thuật toán cổ điển dùng A01 → Oklab. Nguồn, nhãn gợi ý và confidence được giữ nhất quán giữa cache hit/miss.

## 3. Contracts

- `contracts/{models.lock.m05.json,seg_types.rs,sky-classic.md,ipc-seg.md}`; dùng cùng một `mask_ai_generate` với M04. Task `person` chọn mọi người bằng lớp `person`; `background` lưu `task:"subject"` và `invert:true`. Sidecar v3 dùng `capability:"lite"`; từ khóa capability hiển thị giữ nghĩa M04.
- JobKind `ai`, F04 `job://progress` và một terminal. `job://done` chứa `summary.kind = "ai.mask"`; dùng chung `IpcError` với F04/M02. i18n theo §6 spec.

## 4. Chiến lược kiểm thử

| Lớp | Nội dung | TC |
|---|---|---|
| Unit | Tất định CPU; ROI thân; fixture trời; chọn người chính/saliency | TC-UNIT-SEG-001…004 |
| Golden | IoU subject/người/trời/saliency, Boundary-F, lát cắt và bias Monk | TC-GOLD-SEG-001…004 |
| Integration | Gate, tile seam, cache, phiên bản, job, hủy, parity provider khi đủ điều kiện, riêng tư | TC-INT-SEG-001…006 |
| E2E | Bàn phím, trạng thái vi/en, không người/không trời | TC-E2E-SEG-001 |
| Perf | Một tác vụ theo tier, ảnh hưởng slider, cache hit | TC-PERF-SEG-001…003 |

TC-INT-AI-007/010/014 là kiểm chứng dùng chung. TC-INT-AI-005/011 cần đối chiếu ngưỡng trong đợt sync QA; M05 ghi bằng TC-GOLD-SEG-001/002/004.

## 5. Rollout

- Gắn nút ảnh người với khả dụng thực tế từ gate M02; chỉ cho tải khi đủ điều kiện. Trời cổ điển có đường phát hành riêng. Áp tự động mặc định tắt tới khi T-M05-11 ghi đủ bằng chứng theo từng tác vụ. Tách kết quả đạt floor v1 của trời khỏi kết quả FR-066.
- Bộ eval dùng ≥ 200 ảnh chân dung có release chung M04, ≥ 150 phong cảnh có nhãn và 50 ảnh sản phẩm/động vật/hoa. Manifest `testdata/eval/seg/MANIFEST.json` chỉ chứa metadata và hash; ảnh/nhãn lưu ở kho riêng theo 07_TEST_DATA_MANAGEMENT.
- Track B, bộ ứng viên dev và DirectML chưa đủ điều kiện không thuộc rollout v1. Mọi bổ sung model cho v1.x cần CHG và bằng chứng license/dataset.

## 6. Rủi ro & kiểm chứng sớm

- Rủi ro chính: Segmenter đang `YELLOW`/`ship:false` (thiếu approval dataset và ONNX parity ở T-M04-01); `classic_sky` có thể dưới floor trên cảnh đêm/sương/cành thưa; độ chính xác biên joint bilateral khi nâng từ 256² chưa đo; `AiRef.capability` (M01) chờ CHG của T-M04-10; chưa có số đo DirectML (BLK-007) và bộ eval có release (BLK-002).
- S-M05-1 (T-M05-03): đo `classic_sky` trên 50 ảnh phong cảnh. Nếu IoU < 0,80, rà đặc trưng và báo Tech Lead trước khi bật đường trời tự động.
- S-M05-2 (T-M05-02): khi có Segmenter hợp lệ, đo toàn thân và nhóm 10+ người với ROI thân. Nếu IoU < 0,85, báo Tech Lead; thêm lượt tile hay model khác cần CHG.
