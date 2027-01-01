---
id: VER-M04
spec: SPEC-M04
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-M04 (Face/skin parsing Track A)

> Skeleton. Ô `…` = chưa đo. Không đưa ảnh người thật vào báo cáo; overlay minh họa dùng ảnh tổng hợp/CC0.

## 0. Cấu hình & quyết định
| Mục | Giá trị |
|---|---|
| Model (id@ver, sha256 rút gọn) | Multiclass … · Segmenter … |
| Xác nhận văn bản Multiclass (Q1) | có/không — link … — ngày … |
| Cấp phát hành mặc định 1.0 | Full / Reduced / Basic — quyết định PO ngày … |
| Provider/precision | CPU fp32 … · provider GPU được bật … (ADR-013, DEC-052) |
| Bộ eval (manifest, số ảnh/người) | asian … · monk … · hard … · teeth … |

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-M04-01 | 01, 09 | TC-INT-PARSE-001 | Một phần: phần gate và chọn cấp đạt (mock); UI & Segmenter ONNX chưa xong | `crates/literaw-core/tests/ai_gate.rs` `parsing_entries_are_gated_until_approved` (2026-12-24) và T-M04-06 `crates/literaw-core/tests/parsing_compose.rs` (`capability_tiers_reduced_basic_and_none_follow_license_gate`, `capability_tier_full_param_lite_and_runtime_degradation`, `runtime_failure_degrades_and_cancel_propagates`: kiểm đủ Full/Reduced/Basic/None qua `ModelRegistry`/`LicenseGate`, `ai.parsing.capability`, hạ cấp khi runtime lỗi bằng mock session). UI thông báo cấp (T-M04-11) chưa kiểm; Segmenter chưa có ONNX; chuyển đổi và parity IoU Segmenter CHƯA CHẠY. Quyết định licence của phiên chính (owner uỷ quyền) 2026-12-24: Segmenter duyệt (model card ghi Apache-2.0); Multiclass KHÔNG duyệt (không có tuyên bố văn bản rõ cho file), pending, `ship:false`, tính năng v1 không được phụ thuộc. Pipeline `model-qa/convert` (`fetch_upstream`, `convert`, `parity`, `canary`) đạt sau khi sửa chuỗi `derived_from` (`.task` → `.tflite` → `fp32.onnx` → `fp16.onnx`) cho 2 entry khuôn mặt của T-M03-01 và cập nhật `mediapipe-face-detector-short` `tol_max_abs` 0,01 → 0,1 (đo CPU canary seed 3001: fp32 6,1e-5, fp16 0,0678) |
| AC-M04-02 | 02, 05, 14 | TC-INT-AI-001, TC-GOLD-PARSE-001 | … | … |
| AC-M04-03 | 03, 04 | TC-GOLD-PARSE-002 | … | … |
| AC-M04-04 | 06 | TC-INT-PARSE-002, TC-GOLD-PARSE-003 | Một phần (`TC-INT-PARSE-002` đạt trên CPU, `TC-GOLD-PARSE-003` thuộc T-M04-15) | T-M04-08, `crates/literaw-core/tests/mask_refine.rs` `probability_tiles_equal_the_full_frame`: mọi tile 8×7 kèm halo `⌈2σ_s⌉ + 1` trên lưới xoay khớp bit-identical với toàn khung và giữa 2 lần chạy. T-M04-09, `crates/literaw-core/tests/parsing_nodes.rs`: R8 qua A04 trên ảnh tổng hợp 61.005.568 px, tile 1024² và dải cắt qua biên tile khớp toàn khung sau mock R01 (ΔE00 max = 0,000000, ngưỡng 0,1). |
| AC-M04-05 | 07, 12 | TC-UNIT-PARSE-001, TC-INT-PARSE-003 | Đạt (executor CPU và Segmenter giả lập) | T-M04-07, `crates/literaw-ai/tests/parsing_format.rs`: LRMK v1 round-trip bit-identical, payload lỗi hoặc bị cắt trả `BadCache`. `crates/literaw-core/src/analysis/parsing/service.rs` kiểm 50 lần đổi exposure vẫn dùng một kết quả suy luận, đổi `FaceSet` tính lại đúng một lần và ghi đè cùng khóa, payload hỏng được thay thế. `cargo +nightly fuzz run maskset` (AddressSanitizer, `-max_total_time=600 -max_len=4096`): 93.255.048 lượt trong 601 giây, không crash. T-M04-09, `crates/literaw-core/tests/parsing_nodes.rs`: cache đĩa LRMK v1 trả dữ liệu bit-identical. 50 lần đổi exposure/HSL/LUT sinh 0 span A03. Đổi `FaceSet` sinh đúng 1 span, ghi đè cùng khóa A03 và đổi khóa đầu vào A04. N14/N15 dùng R8 qua executor Develop. Điểm gọi A03 từ IPC ứng dụng thuộc T-M04-10. |
| AC-M04-06 | 08 | TC-INT-PARSE-004 | Một phần (pipeline `low_confidence` đạt; `ret_apply_auto` thuộc R0x) | T-M04-06, `crates/literaw-core/tests/parsing_compose.rs` `occluded_or_low_light_face_sets_low_confidence_flag`: mặt bị che (`occluded_partial`) và ánh sáng yếu (`low_light`) đánh dấu `low_confidence = true` (`confidence < 0,6`) trên `face_skin` và plane bộ phận; mặt rõ `low_confidence = false`. |
| AC-M04-07 | 10, 15 | TC-GOLD-PARSE-004 | … | … |
| AC-M04-08 | 11 | TC-GOLD-PARSE-005 | … | … |
| AC-M04-09 | 13 | TC-UNIT-PARSE-002, TC-INT-PARSE-005, TC-INT-AI-002 | Một phần (`TC-UNIT-PARSE-002` và `TC-INT-PARSE-005` trên llvmpipe đạt; WARP chạy trên Windows CI; `TC-INT-AI-002` chờ DirectML ở lock) | T-M04-06, `crates/literaw-core/tests/parsing_compose.rs` `cpu_parse_twice_is_bit_identical_across_capabilities`: CPU chạy 2 lần bit-identical trên Full/Reduced/Basic (mock/tổng hợp); `faceset_hash` bất biến theo `timings_ms` và đổi khi `FaceSet` đổi. T-M04-08, `crates/literaw-gpu/tests/mask_refine_parity.rs` (`LITERAW_REQUIRE_GPU=1`, llvmpipe Vulkan): `TC-INT-PARSE-005` GPU vs CPU R8 mean `0,000000/255`, max `0/255` (≤ 1/255 và ≤ 3/255) cho cả 4 ca (probability full, probability tile, box mip, polygon); Naga xác thực WGSL và kiểm offset/span `MaskRefineParams`; 4096 peak payload `142.082.144 B` và live allocation `142.606.680 B` (≤ 200 MB). Nhánh `#[cfg(windows)]` ép adapter DX12 WARP nhưng chưa chạy trên máy Windows trong phiên này. |
| AC-M04-10 | 15 | TC-GOLD-PARSE-006 | … | … |
| AC-M04-11 | 16, 17 | TC-INT-PARSE-006 | Một phần (đạt với nguồn A01/A02 và model giả lập, chờ host app desktop) | `cargo test -p literaw-app --test parsing_ipc`: ghép bbox vào mặt thứ hai, một mục History `mask_add`, `job://done.summary.kind = "ai.mask"`, sidecar đạt `$defs/ai_owner` với `full`/`lite`, A04 qua M01 cho alpha giống từng pixel khi mở lại với cache rỗng (IoU = 1 trên fixture). Ảnh không mặt cho `E_NO_FACE` ở `face_parts` và mask rỗng ở `person` với Segmenter giả lập. Đọc/ghi giữ capability có sẵn và giữ vắng với sidecar cũ. |
| AC-M04-12 | 18 | TC-INT-PARSE-007 | Đạt trên fixture tổng hợp với Segmenter giả lập | `cargo test -p literaw-app --test parsing_ipc`: 20 lượt A03 có trace, proxy localhost ghi nhận 0 kết nối, kiểm tọa độ mẫu, trường landmark/thống kê da và đường dẫn ảnh trong trace và gói chẩn đoán với báo cáo crash giả lập. Chưa chạy với ONNX trong app desktop. |
| (unit) | 02, 09 | TC-UNIT-PARSE-003 | Đạt (mock/tổng hợp) | T-M04-03, `crates/literaw-ai/tests/parsing_fuse.rs`: proptest `fuse_probs` `Σ_c = 1 ± 1e-5`, `P ∈ [0,1]`; `roi_weight` = 1 trong 80% và giảm đơn điệu tới 0 ở biên; hình học ROI xoay `−roll` và warp nghịch bilinear `≤ 0,5 px`; stretch 256² (không letterbox), dùng trực tiếp tensor softmax tổng hợp và kiểm tổng kênh `= 1 ± 1e-3`; `max_parse_faces` (mặc định 8, kẹp 1..16); streaming fusion khớp `fuse_probs`; hủy giữa lượt ROI `≤ 200 ms`; `LicenseGate` release chặn Multiclass (`ship:false`) và hạ về Reduced/Basic. **Không có phép đo nào chạy trên model Multiclass thật** (chỉ tensor softmax tổng hợp + mock session). |
| (unit) | 05, 06 | TC-UNIT-PARSE-004 | Đạt (CPU) | T-M04-02, `crates/literaw-core/tests/mask_joint_bilateral.rs`: từng plane ≤ 1e-6 so `JointBilateral`; guide hằng = Gauss; mask hằng giữ nguyên; tile + halo bit-identical; lưới 1/4 so với đầy đủ: xem §8. T-M04-08, `crates/literaw-core/tests/mask_refine.rs`: A04 `MaskRefine::mask_at` tile + halo = toàn khung bit-identical; plane polygon cục bộ song tuyến bằng 0 ngoài affine và không gọi guide; mức thô hơn dùng mip box không gọi guide; `PyramidSource` (`GuideSource`) trả Oklab trung tính theo A01 độc lập tile. |
| (unit) | 03, 07 | TC-UNIT-PARSE-005 | Đạt | T-M04-04, `crates/literaw-ai/tests/parsing_polygon.rs`: diện tích hình chuẩn (hình chữ nhật/thoi/tam giác/tròn) ±0,5%, CW = CCW; AA đơn điệu theo khoảng cách; bất biến tỉ lệ 2 độ phân giải IoU ≥ 0,99; plane cục bộ chặn `IOD_local ≤ 256` và round-trip affine; `iris ∩ eye`, `protect`, dẫn xuất `SkinAll`/`Sclera*` |
| (unit) | 09, 10 | TC-UNIT-PARSE-006 | Đạt | T-M04-05, `crates/literaw-core/tests/parsing_classic.rs`: khôi phục Gauss tổng hợp biết trước (μ, Σ) kèm loại 10% hai đầu; Monk 1–10 tổng hợp recall ≥ 0,95 và FPR < 0,02; không ngưỡng màu cố định ngoài nhánh YCbCr; neon cast (`det Σ > 2,5e-7`) → `low_confidence`; YCbCr dự phòng chỉ khi `< 200` mẫu (`conf ≤ 0,5`, giới hạn bbox mặt); cấp Reduced `Segmenter × classic` |
| (unit) | 04, 08, 11 | TC-UNIT-PARSE-007 | Đạt | T-M04-06, `crates/literaw-core/tests/parsing_compose.rs`: proptest + `MaskSet` `face_skin ≤ 1 − protect` từng pixel (f32 và R8 u8); `teeth < 5%` `mouth_inner` → rỗng, loại lưỡi/lợi đỏ và khoang miệng tối, không vượt `mouth_inner`; `confidence` giảm theo cờ M03 (`0,7` cho `occluded_partial|cut_by_frame|low_light`, `0,5` cho `profile`) và biên bất định `u`; Voronoi trọng số `face_owner`; dải `neck` Q10 thẳng và xoay `roll` (chờ Imaging duyệt overlay). |
| (unit) | 14, 15 | TC-UNIT-PARSE-008 | Đạt | T-M04-12, `cargo test --offline -p literaw-eval --test parse_metrics` (5 ca tổng hợp). Kiểm IoU 1/3, soft-IoU 382/511, leakage 1/2, Boundary-F tóc 2/3 tại mask res và 1 tại full-res; polygon/brush CVAT và Label Studio; CI95 bootstrap theo người, nhóm dưới 30, chênh 6,67 điểm % chặn gate và chênh 4 điểm % chỉ vượt mục tiêu thiết kế. Kiểm JSON/Markdown tổng hợp. Số liệu trên bộ eval thực thuộc T-M04-14/15. |
| (e2e) | — | TC-E2E-PARSE-001 | … | … |

## 2. Hiệu năng (p95, ms; `A03` không gồm M03)
| Chỉ số | Tier A | Tier B | Tier C | CPU | Đạt |
|---|---|---|---|---|---|
| Multiclass 2 lượt | … / ≤10 | … / ≤30 | … / ≤70 | … / ≤200 | … |
| Hợp nhất + polygon | … / ≤25 | … / ≤60 | … / ≤150 | … / ≤400 | … |
| Tinh biên (joint bilateral) @4096 | … / ≤30 | … / ≤80 | … / ≤250 | … / ≤900 | … |
| Tổng A03 24MP | … / ≤80 | … / ≤200 | … / ≤500 | … / ≤1600 | … |
| Tổng A03 61MP | … / ≤100 | … / ≤250 | … / ≤600 | … / ≤2000 | … |
| Mỗi mặt thêm | … / +8 | … / +20 | … / +50 | … / +150 | … |
| A04 preview / tile 1024² | … | … | … | … | … |
| Cache hit | … / ≤10 | | | | … |
| M03+M04 vs NFR-011 | | … / < 2000 | | … / < 8000 | … |
| VRAM resident / đỉnh refine | … / ≤200 MB · 142,1 MB payload (142,6 MB llvmpipe, A04 @4096) / ≤200 MB | | | | Một phần (A04 đạt trên llvmpipe; Multiclass resident + GPU thật chờ T-M04-13) |

## 3. Chất lượng (IoU α ≥ 0,5)
| Lớp | Mục tiêu / floor | Full CPU | Full GPU | Reduced | Basic | Đạt |
|---|---|---|---|---|---|---|
| face_skin | 0,90 / 0,85 | … | … | … (≥0,85) | … (≥0,80) | … |
| skin_all | 0,88 / 0,85 | … | … | … | — | … |
| body_skin | 0,85 / 0,80 | … | … | … | — | … |
| hair | 0,85 / 0,80 | … | … | — | — | … |
| clothes | 0,85 / 0,75 | … | … | — | — | … |
| eye | 0,85 / 0,75 | … | … | … | … | … |
| iris | 0,85 / 0,75 | … | … | … | … | … |
| brow | 0,85 / 0,65 | … | … | … | … | … |
| lips | 0,85 / 0,80 | … | … | … | … | … |
| mouth_inner | 0,80 / 0,70 | … | … | … | … | … |
| teeth | 0,85 / 0,70 | … | … | … | … | … |
| mIoU bộ phận | 0,85 / 0,75 | … | … | … | … | … |
| Leakage mắt/mày/môi | ≤ 1% / ≤ 2% | … | … | … | … | … |
| Boundary-F hair / face_skin | 0,80 / 0,85 | … | … | — | — | … |
| GPU vs CPU IoU / mean Δα | ≥ 0,98 / ≤ 2/255 | — | … | … | … | … |

## 4. Bias theo Monk (IoU, CI95)
| Nhóm | n người | face_skin | skin_all | hair | lips | eye | Cấp |
|---|---|---|---|---|---|---|---|
| 1–3 | … | … | … | … | … | … | Full |
| 4–5 | … | … | … | … | … | … | Full |
| 6–7 | … | … | … | … | … | … | Full |
| 8–10 | … | … | … | … | … | … | Full |
| **Chênh max** (gate ≤ 5 mọi lớp; mục tiêu ≤ 3 cho da — DEC-031) | | … | … | … | … | … | |
| Mỗi nhóm n ≥ 30 đạt ship floor §5 | | … | … | … | … | … | |
Lặp bảng cho Reduced và Basic nếu ship. Lát cắt báo cáo: ngược sáng, tungsten, neon, makeup cô dâu, kính, râu, tuổi > 60.

## 5. i18n / Tooltip / Guide / A11y
- [ ] `edit.mask.person_*`, `common.mask.ai_capability_*`, `common.mask.ai_low_confidence` vi/en  - [ ] tooltip ≤ 80  - [ ] guide `05-mask-chinh-cuc-bo#mask-bo-phan-nguoi`  - [ ] bàn phím/AA

## 6. Hiến chương
- [ ] 1 không mask/polygon ra mạng/log  - [ ] 4.2 joint bilateral CPU tham chiếu, GPU parity  - [ ] 7.1 bảo vệ mắt/môi mặc định  - [ ] 7.4 bias mọi cấp ship  - [ ] 8 approval Multiclass/Segmenter  - [ ] 9 clean-room, không guided filter; Legal rà joint bilateral (RISK-018)  - [ ] 12 hạ cấp thay vì lỗi

## 7. BLK-008 (02_AI_MODEL_LICENSE_MATRIX §8.4)
| Điều kiện | Trạng thái | Bằng chứng |
|---|---|---|
| #1 Xác nhận văn bản Multiclass + Landmarker (hoặc chuyển Segmenter) | … | … |
| #2 face_skin IoU ≥ 0,90 trên 200 ảnh người Á | … | … |
| #3 lock đủ checklist mọi model | … | … |
| #4 Kế hoạch Track B có ngân sách + nguồn ảnh (appendix-track-b.md) | Hoãn v1.1 (Q12), không chặn đóng BLK-008 | … |
→ BLK-008: Mở / Mitigating / Closed — …

## 8. Vấn đề tồn đọng & ngoại lệ
- Q1–Q13 đã đóng ở spec §9 (CHG-0052). Còn theo dõi: xác nhận Multiclass (Q1), approval dataset Segmenter, số đo GPU/VRAM (Q3), bộ eval (Q6). NFR-034 không áp cho mask AI (DEC-033).
- T-M04-02, bench `mask_refine` (5 plane 4096×2731, r = 32/24, 8 luồng, Ryzen 9 9950X3D, WSL2; trung bình Criterion 20 mẫu, máy có tải khác): mask dạng chân dung tổng hợp 315 ms, xấu nhất (không vùng phẳng) 774 ms; ngân sách 900 ms. Chưa đo trên CPU Tier B và chưa có p95 → T-M04-13.
- T-M04-03: licence `mediapipe-selfie-multiclass-256` chưa được duyệt nên giữ `ship:false` và không tải/commit model thật; mọi kiểm thử suy luận và hợp nhất ở T-M04-03 chỉ chạy trên tensor softmax tổng hợp và mock session — **chưa có bất kỳ số đo chất lượng hay hiệu năng nào trên model thật**. Đường phát hành (release) luôn đi qua `LicenseGate` và hạ cấp về Reduced/Basic theo REQ-M04-09.
- T-M04-06: toàn bộ kiểm thử `PersonParsingPipeline` chạy trên dữ liệu tổng hợp + mock session (không dùng model thật); DoD duyệt overlay `neck` (Q10) cần Imaging rà trực quan trên ảnh mẫu trước khi đóng mục này.
- T-M04-08: `TC-INT-PARSE-005` đã chạy với `LITERAW_REQUIRE_GPU=1` trên llvmpipe Vulkan (WSL2): mean `0,000000/255`, max `0/255`, 4096 peak payload `142.082.144 B` và live allocation `142.606.680 B` (≤ 200 MB); nhánh `#[cfg(windows)]` yêu cầu tường minh DX12 WARP (`force_fallback_adapter: true`), chưa chạy thực tế trên Windows runner hoặc GPU phần cứng trong phiên này (xem T-M04-13).
- **Câu hỏi mở (T-M04-02, Imaging):** ΔIoU ≤ 0,005 giữa lưới 1/4 và tính đầy đủ hiểu hai chiều hay chỉ "không kém hơn"? Ảnh tổng hợp, IoU so biên thật: r = 8 (mặt 400 px) lệch ≤ 0,003; ở sàn r = 4 (mặt 200 px) lưới 1/4 **cao hơn** 0,018 (biên guide yếu) và 0,025 (biên rõ), vì bước nâng của plan §2.6 dùng σ_s = 1 px lưới = 4 px mask, lớn hơn σ_s = 2 px của bản đầy đủ. Test đang kiểm hai chiều ở r = 8 và "không kém hơn" ở r = 4. Muốn hai chiều ở mọi r thì cần CHG cho plan §2.6 (vd. mặt nhỏ chạy thẳng ở mask res).

## 9. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  PO: ___  AI Eng: ___  Imaging: ___  Legal: ___
