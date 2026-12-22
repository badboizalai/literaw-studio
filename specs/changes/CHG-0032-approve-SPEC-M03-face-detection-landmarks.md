---
id: CHG-0032
title: Duyệt SPEC-M03-face-detection-landmarks (đóng câu hỏi mở Q1..Q12, đồng bộ hợp đồng, Draft→Approved)
spec: SPEC-M03-face-detection-landmarks
status: Approved
owner: Tech Lead
---
# CHG-0032 — Duyệt SPEC-M03-face-detection-landmarks (Gate S1/S2)

> Thực hiện theo ủy quyền duyệt của chủ dự án (tiền lệ `8dd2b61` / `CHG-0001`, `CHG-0029`). Đã đóng toàn bộ câu hỏi mở Q1…Q12 trong `specs/features/SPEC-M03-face-detection-landmarks/spec.md`. Đã đối chiếu với mã đã merge (`crates/literaw-core/src/graph/{registry,cache}.rs`, `crates/literaw-core/src/params/`, `crates/literaw-app/src/ipc/{jobs,frames}.rs`, `locales/*.json`, `tools/check-crate-graph.sh`), DEC-031/033/069/081/108/151 và các spec `Approved` (`SPEC-F03`, `SPEC-F04`, `SPEC-M02`, `SPEC-P02`, `SPEC-P10`, `SPEC-P11`, `SPEC-P13`, `SPEC-U01`, `SPEC-U05`, `SPEC-U06`). Sau đó chuyển `SPEC-M03` sang `Approved` (`spec.md` v0.2, `plan.md` v0.2; `tasks.md` → `Active` theo luật speclint), 14 task giữ `Todo`. Không sửa spec đã `Approved` nào. Không sửa `specs/README.md` hay `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md` (để đợt đồng bộ sau).

## 1. Quyết định đóng câu hỏi mở (Q1…Q12)

| Câu hỏi | Quyết định | Căn cứ & tác động |
|---|---|---|
| **Q1** (I/O, chuyển đổi) | Lấy kết quả F03: không có op tùy biến. Detector nhận `[1,128,128,3]` NHWC, chuẩn hóa `[-1,1]`, trả `regressors [1,896,16]` + `scores [1,896,1]` (logit). Landmark nhận `[1,256,256,3]`, chuẩn hóa `[0,1]`, trả 3 output (`[1,1,1,1434]` + 2 flag), batch ghim 1. **fp32 là mặc định**, vì fp16 trên DirectML làm logit detector lệch tới 14,8–64,8. | F03 `inference-backend.md` §3, `verification.md` SQ6. Tác động: REQ-M03-12, plan §2.3–2.4, `models.lock.m03.json` (`norm`, shape, output thứ 3). Tên tensor và output nào là presence sẽ điền ở T-M03-01. |
| **Q2** (ngân sách §5) | Giữ số §5 làm mục tiêu chấp nhận. Đường GPU đo xác nhận ở T-M03-14; nếu lệch thì mở CHG. | F03 đo một lượt: p95 3,08 ms (dGPU), 10,57 ms (iGPU), 9–25 ms (CPU). Cách làm giống CHG-0001 và CHG-0029 Q5. |
| **Q3** (tập điểm NME) | **Theo đề xuất, dùng 34 điểm.** Danh sách được bổ sung cho đủ 34: thêm nasion và subnasale. Tập con: mắt 8 điểm, **môi 6 điểm** (không phải 8). Ánh xạ sang chỉ số MediaPipe do generator T-M03-03 sinh (`nme34`). | Bản Draft chỉ liệt kê 32 điểm kèm "…", và "môi (8 điểm)" không khớp với 6 điểm môi đã liệt kê. Tác động: §5, `landmark-regions.md`, T-M03-03/12. |
| **Q4** (BlazeFace full-range) | **Không ship ở 1.0.** Entry giữ `dev_only:true` và `ship:false`. T-M03-09 chỉ đo để so sánh. Muốn ship phải có Legal và một CHG. | License weights của full-range chưa được xác minh riêng; `02_AI_MODEL_LICENSE_MATRIX` §2 chỉ nêu short-range. Đây là phương án thận trọng nhất. Tác động: §2, REQ-M03-01, plan §1/§2.3. |
| **Q5** (`max_landmark_faces`) | Mặc định 16. Chế độ "Ảnh nhóm" nâng giới hạn hiệu lực lên **32** (không phải 64). Mặt vượt giới hạn chỉ có hộp. Retouch hàng loạt mọi mặt (FR-138) thuộc R0x/U08. | P02 REQ-P02-31 và mã đã merge giới hạn `ai.face.max_landmark_faces` trong 1..32. Tác động: REQ-M03-06/14, AC-M03-03 (ảnh 40 người: 32 mặt có landmark, 8 mặt chỉ có hộp), `face_types.rs` (`u8`), `ipc-face.md`. |
| **Q6** (node A01/A02) | **Đóng.** Node đã có trong P02 (Approved) và trong `literaw-core::graph::registry`; `/ai/face/*` đã trỏ tới A02. M03 chỉ hiện thực executor thật. | REQ-P02-23…32. T-M03-08 bỏ file `graph/nodes_ai.rs` (dự kiến khai báo lại node) và tham chiếu treo `T-P02-CHG1-04`. |
| **Q7** (`face_ref`) | **Đóng.** Theo P13 REQ-P13-27…29 và DEC-151, ghép theo thứ tự: `faceId` → IoU ≥ 0,5 (hòa thì lấy confidence cao hơn) → `unbound`, không xóa. M03 cung cấp `match_faces`; P13 dùng nó trong `FaceRefResolver` (T-P13-CHG2-03). | Viết lại REQ-M03-15 theo REQ-P13-29. T-M03-08 **không** phụ thuộc T-P13-CHG2-03, vì T-P13-CHG2-03 đã phụ thuộc T-M03-08 (nếu giữ sẽ thành vòng). `faceId` là 16 ký tự hex. |
| **Q8** (không gian analysis) | Dùng **khung O của `GeomMap` P10**: đã khử méo và áp orientation, trước phối cảnh và crop. | P10 (Approved) đã quy định Mask/AI dùng khung O, với `oriented_to_source`/`source_to_oriented` (REQ-P10-15, T-P10-08). Khớp với `bboxNorm` của P13. Tác động: REQ-M03-02, plan §2.2, `face_types.rs`, T-M03-04 phụ thuộc T-P10-08. |
| **Q9** (thiếu Monk 1–2/8–10) | **Theo đề xuất:** gate chỉ chạy trên nhóm có n ≥ 30. Nhóm thiếu dữ liệu ghi "không đủ dữ liệu" và không được tính là đạt. QA và PM ghi quyết định phát hành. Việc tìm nguồn dữ liệu theo dõi ở T-M03-13. | Hiến chương 7.4. |
| **Q10** (ngưỡng bias) | **Theo DEC-031:** gate phát hành là chênh recall ≤ 5 điểm %, **và** mọi nhóm có n ≥ 30 phải tự đạt ngưỡng §5. Hai ngưỡng M03 đề xuất (recall ≤ 2 điểm %, NME ≤ 0,5% IOD) thành mục tiêu thiết kế: vượt thì mở issue và QA/PM ký. | DEC-031 đã chốt chuẩn chung. Tác động: REQ-M03-13, AC-M03-05, §5, plan §5.3, T-M03-12/14, verification §4. |
| **Q11** (Legal) | Không chặn duyệt spec. Entry giữ `ship:false` và flag `face_analysis` tắt ở bản phát hành cho đến khi có `approval` của Legal bằng văn bản và kết luận về thông báo dữ liệu sinh trắc. | DEC-026, BLK-011; xử lý giống CHG-0029 Q4. Tác động: DoD của T-M03-01, đầu `tasks.md`. |
| **Q12** (chỉ số landmark) | Spec không ghi cứng chỉ số. Generator T-M03-03 sinh bảng từ MediaPipe (Apache-2.0), kiểm bằng TC-UNIT-FACE-006 và overlay golden. Các chỉ số 33/263 và 468/473 chỉ là giá trị dự kiến. | Hiến chương 4.4 và 9. |

## 2. Đồng bộ với mã đã merge & spec Approved

- **Khóa cache (DEC-033/069, REQ-P02-26):** REQ-M03-08 sửa khóa thành `analysis_key(A02, params_hash(ai.face), analysis_ctx_hash, model@version[])` và dùng hàm `literaw_core::graph::analysis_ctx_hash` đã merge. Tùy chọn phân tích nằm trong `params_hash` chứ không nằm trong ctx hash. Khóa không chứa provider.
- **REQ-M03-11 (DEC-081, DEC-108):** bổ sung rằng việc bảo vệ nhận dạng khi liquify là kiểm tra hình học trên landmark của M03 (Procrustes/IOD ≤ 0,05). Embedding, nếu có, nằm ngoài M03.
- **REQ-M03-12 (M02 Q1, ADR-013):** CPU fp32 là mặc định. Chỉ dùng DirectML khi entry lock có `providers ∋ directml` sau gate parity. Chỉ dùng fp16 khi qua parity và `ai.force_fp32 = false`. AC-M03-04/09 và verification bỏ cụm "GPU fp16" cố định. `models.lock.m03.json`: `providers: [cpu]`, fp16 `bundled:false`, `ort_min` 1.24.4.
- **Khung nhị phân (F04 `binary-frames.md`):** khung `LANDMARKS` dùng header chung 16 B (`kind` là `u8`, không phải `u16`, và không chứa `sessionId`), `kind = 5`. T-M03-10 đăng ký kind này theo quy tắc của bảng registry F04. `ret_face_landmarks_stream` nhận `Channel<Bin>` làm tham số top-level (CHG-010). Job chưa có cache dùng `JobKind` `ai` (REQ-F04-21). Mã lỗi `E_INVALID_STATE`/`E_NOT_FOUND` đã có trong `error-codes.json`.
- **Đường dẫn file:** `src-tauri/**` (không tồn tại) đổi thành `crates/literaw-app/src/ipc/**` và `crates/literaw-app/tests/`. `crates/literaw-pipeline/**` (không tồn tại) đổi thành `crates/literaw-core/src/analysis/**`. Trait `AnalysisSource` khai báo ở `literaw-ai::face`, vì `tools/check-crate-graph.sh` chỉ cho phép `core → ai`. UI đổi sang `ui/src/lib/panels/retouch/` (giống R01). `tools/literaw-eval` và `tools/gen-landmark-regions` là crate mới, cần thêm vào `Cargo.toml`.
- **i18n/guide:** anchor `07-retouch-chan-dung#…` không tồn tại, đổi thành `06-retouch-da#{phan-tich-khuon-mat,anh-nhom,khi-khong-tim-thay-mat}`. Anchor dùng slug vi ở cả hai locale, giống key `retouch.*` hiện có. `common.error.no_face` đã có. Namespace `retouch.face.*` đã có (R04); các key mới không trùng. Phím `Shift+KeyL` chưa trùng với `SPEC-U01/contracts/shortcuts.default.json`.
- **Truy vết:** AC-M03-09 trỏ nhầm `TC-UNIT-FACE-002` (là test anchors), sửa thành `TC-UNIT-FACE-005` (CPU bit-identical, T-M03-07). Bảng unit trong plan sửa thành 001…007.
- **`tasks.md`:** đã viết lại các Depends cho đúng ID có thật: `T-F03-02`, `T-M02-01/09/10`, `T-P11-02`, `T-P10-08`, `T-P02-18/19/20`. Đã bỏ các phụ thuộc không phải task ("P11 pyramid API", "CHG-001 Approved", `T-P02-CHG1-04`). Mermaid được vẽ lại cho khớp với Depends. T-M03-12 phụ thuộc thêm T-M03-03 (mapping `nme34`). T-M03-14 có thêm mục "Test trước". Mọi task đều có Files, Routing/effort và trạng thái `Todo`.

## 3. Rủi ro còn lại & hạng mục theo dõi

1. **Gate bias nới về 5 điểm % (DEC-031)** so với mức 2 điểm % trong bản Draft. Điều kiện bù lại là mọi nhóm Monk có n ≥ 30 phải tự đạt ngưỡng §5. Nếu PM/QA muốn giữ 2 điểm % làm gate thì phải sửa DEC-031 và mở CHG.
2. **Ảnh nhóm 40–50 người:** landmark chỉ có cho 32 mặt lớn nhất (giới hạn P02). Nếu muốn retouch tự động mọi mặt thì phải mở CHG vào P02 để nâng mức tối đa.
3. **Thiếu số đo GPU:** 1.0 có thể chỉ chạy CPU cho M03 nếu parity DirectML trên M-B chưa đạt. Ngân sách CPU §5 vẫn đạt, theo số đo F03.
4. **Legal (Q11)** và **dữ liệu Monk cực trị (Q9)** chưa xong. Hai việc này chặn ship và chặn gate bias đầy đủ, nhưng không chặn việc hiện thực.
5. **Đăng ký `kind = 5` trong F04 `binary-frames.md`** sẽ được làm ở T-M03-10 theo quy tắc "đăng ký bằng PR sửa bảng này" của chính F04. Nếu một spec khác giành số 5 trước thì lấy số dự phòng kế tiếp.
6. **Tài liệu lệch:** `specs/README.md` và 06_CONSISTENCY_DECISIONS chờ đợt sync. `07_TEST_DATA_MANAGEMENT` vẫn trích NĐ 13/2023, cần thay theo DEC-026.
