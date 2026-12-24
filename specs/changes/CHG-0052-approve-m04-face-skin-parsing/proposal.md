---
id: CHG-0052
title: Duyệt SPEC-M04-face-skin-parsing (đóng câu hỏi mở Q1..Q13, đồng bộ hợp đồng, Draft→Approved)
spec: SPEC-M04-face-skin-parsing
status: Approved
owner: Tech Lead
---
# CHG-0052 — Duyệt SPEC-M04-face-skin-parsing (Gate S1/S2)

> Thực hiện theo ủy quyền duyệt của chủ dự án (tiền lệ `8dd2b61` / `CHG-0001`, `CHG-0032`). Đã đóng Q1…Q13 trong `specs/features/SPEC-M04-face-skin-parsing/spec.md` và chuyển `SPEC-M04` sang `Approved` (`spec.md` v0.2, `plan.md` v0.2; `tasks.md` → `Active` theo luật speclint, 15 task giữ `Todo`). Phạm vi theo chủ dự án: làm xong v1 trước, không thêm tính năng; phần không cần cho v1 ghi **hoãn**. Không sửa spec `Approved` nào. Không sửa `specs/README.md` hay `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md` (để đợt đồng bộ sau).

## 1. Quyết định đóng câu hỏi mở (Q1…Q13)

| Câu hỏi | Quyết định | Căn cứ & tác động |
|---|---|---|
| **Q1** (license weights Multiclass) | Không chặn duyệt spec. Multiclass giữ `ship:false` tới khi Google xác nhận bằng văn bản cho đúng file này. Không có trước M-Beta → **1.0 phát hành cấp Reduced, không có tách tóc/quần áo AI**. Segmenter cũng `ship:false` tới khi Legal chấp nhận dataset; thiếu cả hai → cấp **Basic**. | Hiến chương 8.3, DEC-004, BLK-008 §8.4. Model card ghi Apache-2.0 không thay được xác nhận (F03). REQ-M04-01/09, AC-M04-01, T-M04-01/15. |
| **Q2** (chuyển đổi ONNX) | Theo F03: 0 op tùy biến; input `[1,256,256,3]` stretch, `[0,1]`; output `[1,256,256,6]` đã softmax. **fp32 mặc định**, fp16 `bundled:false`. | F03 parity fp32 IoU ≥ 0,99994; fp16 DirectML kéo lớp `others` còn 0,94–0,95 < 0,97. DEC-052. REQ-M04-02, plan §2.3/§2.9. |
| **Q3** (ngân sách §5) | Giữ số §5 làm mục tiêu chấp nhận; đo GPU/VRAM ở T-M04-13, lệch → CHG. VRAM Multiclass sửa 80 → **200 MB**. | F03 đo 3 model 214–301 MB, chưa tách từng model. |
| **Q4** (ngưỡng IoU) | Ngưỡng §5 của M04 thay FR-067 và TC-INT-AI-001. Mục tiêu 0,85; ship floor `brow` 0,65, `teeth` 0,70. | DEC-032. Sửa chữ trong SRS/kế hoạch test ở đợt đồng bộ. |
| **Q5** (ngưỡng bias) | Gate ≤ 5 điểm % mọi lớp **và** mỗi nhóm Monk n ≥ 30 tự đạt ship floor. ≤ 3 điểm % cho `face_skin`/`skin_all` là mục tiêu thiết kế. | DEC-031, giống CHG-0032 Q10. REQ-M04-15, AC-M04-07/10. |
| **Q6** (bộ eval) | Không chặn duyệt spec; làm ở T-M04-14, dùng chung ảnh có release với M03. Nhóm thiếu dữ liệu ghi "không đủ dữ liệu". Cấp chưa qua eval → **áp tự động tắt**. | Hiến chương 7.4. |
| **Q7** (node A03/A04) | Đóng. Node đã có trong P02 và registry; M04 chỉ gắn executor. Bỏ "mask atlas 1/2 res". | REQ-P02-23…32, M01 Q4, REQ-M01-03. |
| **Q8** (NFR-034) | Không áp cho mask AI; giữa provider yêu cầu IoU ≥ 0,98. Không cần ADR riêng. | DEC-033. REQ-M04-13. |
| **Q9** (sidecar) | Theo P13: `capability` ghi Full → `full`, Reduced/Basic → `lite`. | REQ-P13-27…30, DEC-151. `AiRef` đã merge (M01) thiếu `capability` → xem §3 mục 4. |
| **Q10** (`neck`) | Theo đề xuất: `body_skin` ∩ dải dưới hàm (0–0,6·`face_h`, rộng 1,1·`face_w`), cấp Full/Reduced. | R03/R06 cần. Imaging duyệt overlay ở T-M04-06. |
| **Q11** (`max_parse_faces`) | Mặc định 8, khoảng 1..16 (đã đóng trước). | DEC-158, REQ-P02-31. |
| **Q12** (Track B) | **Hoãn sang v1.1.** B-Q1…B-Q5 xử lý khi mở spec v1.1. | Phạm vi v1; BLK-008 §8.4 đóng được bằng điều kiện 1–3. |
| **Q13** (công cụ) | Không thêm dependency. `zstd` và `models/scripts/requirements.lock` đã merge; CVAT/Label Studio chỉ là công cụ dev tự host. | T-M02-10, T-M02-15. |

## 2. Đồng bộ với mã đã merge & spec Approved

- **Tinh biên: bỏ guided filter, dùng joint bilateral.** Bản Draft dùng guided filter + fast guided upsampling. DEC-040/067 đưa kỹ thuật này vào RISK-018, M01 Q6 và Q-P05-06 đã chọn joint bilateral cho 1.0. M04 dùng lại `JointBilateral`/`EdgeAwareSmoother` đã merge. Tác động: REQ-M04-05/06, plan §2.6, `parsing_types.rs`, T-M04-02/08.
- **Bố cục crate:** `literaw-pipeline` và `src-tauri` không tồn tại. Model, polygon, LRMK ở `literaw-ai::parsing`; phần cần toán màu và executor ở `literaw-core::analysis`; shader ở `literaw-gpu/shaders/mask/`; IPC ở `literaw-app/src/ipc/`; UI ở `ui/src/lib/develop/mask/` (theo `tools/check-crate-graph.sh` và T-M01-12).
- **Không gian toạ độ:** khung O của `GeomMap` P10 (M03 Q8). `mask_at` nhận `RenderRegion` của M01.
- **Cache:** `analysis_key`/`mask_key` theo REQ-P02-26, không chứa provider (DEC-069). `faceset_hash` nằm trong payload LRMK, khác → miss. Payload không tự nén vì cache M02 đã zstd.
- **Sự kiện:** bỏ `ai://mask-ready`; dùng `job://done` với `summary.kind = "ai.mask"` và JobKind `ai` (DEC-030/068, REQ-F04-21). Không mã lỗi mới. Bỏ `parts` khỏi `ret_analyze_faces` (M03 Approved), thay bằng `ai_parsing_capability`.
- **i18n/guide:** chuỗi trạng thái chuyển sang `common.mask.ai_*`; `edit.mask.person_*` giữ 4 trường. Anchor quyền riêng tư sửa thành `13-ai-va-quyen-rieng-tu#mo-hinh-ai`.
- **`models.lock.m04.json`:** sha256/size Multiclass lấy từ `models/models.lock.json` đã merge; `providers: [cpu]`; fp16 `bundled:false`; `norm: rgb01`. Tên tensor và số liệu Segmenter điền ở T-M04-01.
- **`tasks.md`:** Depends chỉ còn ID có thật. T-M04-08/09/10 không phụ thuộc T-M01-06/07 hay T-P13-CHG2-03 để tránh vòng. T-M04-13 và T-M04-15 có mục "Test trước".

## 3. Rủi ro còn lại & hạng mục theo dõi

1. **1.0 có thể không có tách tóc/quần áo AI (Reduced), hoặc chỉ còn Basic**, tùy xác nhận của Google và Legal. Hiện cả hai entry đều `ship:false`.
2. **Chất lượng biên của joint bilateral chưa đo** trên mask 256² nâng lên. Boundary-F tóc ≥ 0,80 là mục tiêu, chưa có bằng chứng đạt; không đạt → CHG đổi bộ lọc sau trait `EdgeAwareSmoother`. Joint bilateral vẫn nằm trong rà soát FTO RISK-018.
3. **Gate bias nới từ 3 lên 5 điểm %** cho da so với bản Draft (DEC-031). Bù lại, mỗi nhóm Monk n ≥ 30 phải tự đạt ship floor.
4. **`AiRef` của M01 thiếu `capability`** mà schema P13 bắt buộc. T-M04-10 mở CHG cộng thêm cho SPEC-M01 và chờ duyệt trước khi code. CHG-0052 không sửa M01.
5. **SPEC-M05 (Draft) còn trỏ tới guided filter và `literaw-pipeline::refine` của M04.** Sửa khi duyệt M05.
6. **Chưa có số GPU/VRAM trên máy Tier B** và chưa có bộ eval có release; hai việc này chặn phát hành và áp tự động, không chặn hiện thực.
