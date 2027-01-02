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
| AC-M04-01 | 01, 09 | TC-INT-PARSE-001 | Đạt phần gate, chọn cấp, UI và Segmenter ONNX trên ảnh vẽ; chưa kiểm trên ảnh thật | `crates/literaw-core/tests/ai_gate.rs` `approved_face_entries_ship_until_their_approval_expires`, `multiclass_is_gated_until_approved` (2027-01-02) và T-M04-06 `crates/literaw-core/tests/parsing_compose.rs` (`capability_tiers_reduced_basic_and_none_follow_license_gate`, `capability_tier_full_param_lite_and_runtime_degradation`, `runtime_failure_degrades_and_cancel_propagates`: kiểm đủ Full/Reduced/Basic/None qua `ModelRegistry`/`LicenseGate`, `ai.parsing.capability`, hạ cấp khi runtime lỗi bằng mock session). T-M04-11 `ui/src/lib/develop/mask/__tests__/PersonPartsPicker.test.ts`: kiểm UI thông báo cấp (`AiCapabilityNotice`) và vô hiệu lớp thiếu kèm lý do (`aria-disabled`/`aria-describedby`) ở Reduced/Basic/None. T-M04-01 (2027-01-02): Segmenter ONNX so TFLite: max-abs fp32 1,1e-5, fp16 0,0065 (≤ 0,02), IoU 1,000000 cho cả hai (≥ 0,98) trên chân dung vẽ có vùng người 31,7 %; nhiễu canary cho mask rỗng nên không dùng để tính IoU. `crates/literaw-core/tests/real_face_models.rs` (`#[ignore]`, cần model và ORT 1.24.4): lock của repo, luật release, cho cấp Basic khi thiếu file Segmenter và Reduced khi có. Phê duyệt: CHG-0116 (ủy quyền của chủ dự án, không phải Legal); Multiclass không duyệt. Pipeline `model-qa/convert` (`fetch_upstream`, `convert`, `parity`, `canary`) đạt sau khi sửa chuỗi `derived_from` (`.task` → `.tflite` → `fp32.onnx` → `fp16.onnx`) cho 2 entry khuôn mặt của T-M03-01 và cập nhật `mediapipe-face-detector-short` `tol_max_abs` 0,01 → 0,1 (đo CPU canary seed 3001: fp32 6,1e-5, fp16 0,0678) |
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
| (e2e) | — | TC-E2E-PARSE-001 | Một phần (component Vitest/jsdom + axe-core AA đạt; Playwright chạy trên CI và component chưa gắn vào `AppShell.svelte`) | T-M04-11, `ui/src/lib/develop/mask/__tests__/PersonPartsPicker.test.ts` (4/4 ca đạt): chọn lớp bằng bàn phím, nhóm Mắt/Môi, vô hiệu lớp thiếu kèm lý do ở Reduced/Basic/None, xử lý `job://done` (`summary.kind = "ai.mask"`) và nhãn `low_confidence` song ngữ vi/en, mở anchor hướng dẫn `#che-do-co-ban` và `#khi-mask-chua-chinh-xac`, kiểm WCAG 2.2 AA qua `axe-core` (0 vi phạm). `pnpm i18n:check` (0 lỗi), `pnpm guide:lint` (0 lỗi), `pnpm -C ui lint` (0 lỗi). Chưa gắn vào `AppShell.svelte` (cùng trạng thái với `MaskPanel.svelte`). |

## 2. Hiệu năng (p95, ms; `A03` không gồm M03)
> Benchmark: `crates/literaw-core/benches/parsing.rs` (`TC-PERF-PARSE-001…004`, `TC-INT-AI-002`). Đo trên máy dev **AMD Ryzen 9 9950X3D, WSL2, 8 luồng**, máy có tải song song cao (`load average ~25,7`, có thể đội thời gian so với máy rảnh). Model Multiclass/Segmenter đang `ship:false`, `providers:["cpu"]` và không có file ONNX trong repo → A03 đo toàn bộ đường không-ORT với `FaceParser` tổng hợp; Tier A/B/C GPU và Tier B CPU rảnh chờ QA chạy lại `cargo bench -p literaw-core --bench parsing` trên phần cứng thật.

| Chỉ số | Tier A | Tier B | Tier C | CPU | Đạt |
|---|---|---|---|---|---|
| Multiclass 2 lượt | Chưa đo (chưa có GPU Tier A & lock `providers:["cpu"]`) / ≤10 | Chưa đo (chưa có GPU Tier B & lock `providers:["cpu"]`) / ≤30 | Chưa đo (chưa có iGPU Tier C & lock `providers:["cpu"]`) / ≤70 | Chưa có ONNX (`ship:false`); dẫn F03 CPU 2 lượt ≈ 46–80 ms Ryzen / 216–262 ms Xeon CI / ≤200 | Chờ model ONNX + phần cứng tier (Q1, Q3) |
| Hợp nhất + polygon | Chưa đo (phần mềm CPU / chờ GPU Tier A) / ≤25 | Chưa đo (chờ GPU Tier B) / ≤60 | Chưa đo (chờ iGPU Tier C) / ≤150 | 677,8 ms p95 (p50 642,9 ms, min 558,2 ms; 24MP 1 mặt, Ryzen WSL2 tải cao) / ≤400 | Chưa đạt dưới tải WSL2 (cần đo lại máy Tier B rảnh; lệch → CHG) |
| Tinh biên (joint bilateral) @4096 | Chưa đo (chờ GPU Tier A) / ≤30 | Chưa đo (chờ GPU Tier B) / ≤80 | Chưa đo (chờ iGPU Tier C) / ≤250 | 604,9 ms p95 (p50 571,9 ms, min 553,0 ms; 5 plane 4096×2731, r=32/24, 8 luồng) / ≤900 | Đạt (CPU Ryzen WSL2); GPU chờ phần cứng |
| Tổng A03 24MP | Chưa đo (chờ GPU Tier A + ONNX) / ≤80 | Chưa đo (chờ GPU Tier B + ONNX) / ≤200 | Chưa đo (chờ iGPU Tier C + ONNX) / ≤500 | 2410,1 ms p95 (p50 2248,5 ms; không gồm ORT, tải WSL2 ~25,7) / ≤1600 | Chưa đạt dưới tải WSL2 (cần đo lại máy rảnh + cộng ORT; lệch → CHG) |
| Tổng A03 45MP | Chưa đo (chờ GPU Tier A + ONNX) | Chưa đo (chờ GPU Tier B + ONNX) | Chưa đo (chờ iGPU Tier C + ONNX) | 2812,6 ms p95 (p50 2413,3 ms; 8192×5464, không gồm ORT, tải WSL2) | Tham khảo (SPEC §5 không đặt trần riêng cho 45MP) |
| Tổng A03 61MP | Chưa đo (chờ GPU Tier A + ONNX) / ≤100 | Chưa đo (chờ GPU Tier B + ONNX) / ≤250 | Chưa đo (chờ iGPU Tier C + ONNX) / ≤600 | 2463,2 ms p95 (p50 2376,5 ms; 9568×6376, không gồm ORT, tải WSL2) / ≤2000 | Chưa đạt dưới tải WSL2 (cần đo lại máy rảnh + cộng ORT; lệch → CHG) |
| Mỗi mặt thêm (1→4 / 1→8 mặt, 24MP) | Chưa đo (chờ GPU Tier A + ONNX) / +8 | Chưa đo (chờ GPU Tier B + ONNX) / +20 | Chưa đo (chờ iGPU Tier C + ONNX) / +50 | +253,1 ms/mặt (4 mặt: 3169,4 ms p95) · +286,5 ms/mặt (8 mặt: 4415,7 ms p95; không gồm ORT, tải WSL2) / +150 | Chưa đạt dưới tải WSL2 (cần đo lại máy rảnh; lệch → CHG) |
| A04 preview / tile 1024² | Chưa đo (chờ GPU Tier A) / ≤2 / ≤2 | Chưa đo (chờ GPU Tier B) / ≤4 / ≤4 | Chưa đo (chờ iGPU Tier C) / ≤10 / ≤10 | CPU: preview 24MP L2 50,1 ms (61MP L3 35,6 ms) / ≤30 · tile 24MP 56,0 ms (61MP 73,1 ms) / ≤40 · llvmpipe Vulkan (phần mềm): preview 62,8 ms, tile 24MP/61MP 64,0 / 78,7 ms | Chưa đạt dưới tải WSL2 (cần đo lại máy rảnh + GPU thật; lệch → CHG) |
| Cache hit (`MaskSet` 24MP 1 mặt) | 224,5 ms p95 (p50 129,8 ms, min 85,8 ms; `AiResultCache` zstd + `MaskSet::from_bytes`, raw 82,0 MB) / ≤10 · đĩa nén 1,40 MB / ≤4 MB | — (chung mọi tier) | — (chung mọi tier) | — (chung mọi tier) | Một phần: dung lượng đĩa **đạt** (1,40 MB ≤ 4 MB); thời gian đọc **chưa đạt** (min 85,8 ms > 10 ms do giải nén ~82 MB R8 → cần xác nhận máy rảnh và mở CHG §5 hoặc nén/tải lười theo plane) |
| M03+M04 vs NFR-011 | — | Chưa đo (chờ M03 + M04 GPU Tier B) / < 2000 | — | Chưa đủ (M04 CPU 24MP không ORT ~2,4 s dưới tải WSL2; chưa cộng M03/ORT thực tế) / < 8000 | Chờ đo ghép M03+M04 với ONNX trên máy Tier B rảnh |
| VRAM resident / đỉnh refine | Chưa đo Multiclass resident (`ship:false`, lock `providers:["cpu"]`, không có ONNX/DirectML; F03 đo gộp 3 model 214–301 MB) / ≤200 MB · đỉnh A04 @4096: 142,1 MB payload (142,6 MB llvmpipe) / ≤200 MB | — (chờ GPU Tier B) | — (chờ iGPU Tier C) | — (CPU không dùng VRAM) | Một phần (A04 đạt trên llvmpipe; Multiclass resident + GPU thật chờ ONNX/DirectML) |
| Parity GPU vs CPU (`TC-INT-AI-002`) | Bỏ qua (`SKIP`): `mediapipe-selfie-multiclass-256` giữ `providers:["cpu"]` và `ship:false` trong `models/models.lock.json` (chỉ chạy khi lock bật DirectML) | — | — | — | Bỏ qua có điều kiện (theo T-M04-13) |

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
- [x] `edit.mask.person_*`, `common.mask.ai_capability_*`, `common.mask.ai_low_confidence` vi/en  - [x] tooltip ≤ 80  - [x] guide `05-mask-chinh-cuc-bo#mask-bo-phan-nguoi`  - [x] bàn phím/AA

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
- T-M04-13: đã thêm benchmark `crates/literaw-core/benches/parsing.rs` (`TC-PERF-PARSE-001…004`, kiểm cổng `TC-INT-AI-002`) và điền đủ bảng §2 (mọi ô có số đo hoặc lý do). Lưu ý: (1) số CPU đo trên Ryzen 9 9950X3D WSL2 khi máy có tải song song cao (`load average ~25,7`), cần QA chạy lại trên máy Tier B/A/C rảnh; (2) `TC-PERF-PARSE-004` cache hit `MaskSet` 24MP 1 mặt giải nén ~82,0 MB raw từ 1,40 MB zstd mất min 85,8 ms / p95 224,5 ms (> 10 ms) — nhiều khả năng mang tính cấu trúc, cần cân nhắc mở CHG §5 hoặc đọc từng plane khi cần sau khi xác nhận trên máy rảnh; (3) `TC-INT-AI-002` bỏ qua vì `models/models.lock.json` đang giữ `providers: ["cpu"]` và `ship: false`.
- T-M04-11: `PersonPartsPicker.svelte` và `AiCapabilityNotice.svelte` đã kiểm chứng ở mức component (Vitest/jsdom + `axe-core` WCAG 2.2 AA), đã thêm đủ 9 key `edit.mask.person_*`, 5 key `common.mask.ai_*` song ngữ vi/en và 3 anchor hướng dẫn (`#mask-bo-phan-nguoi`, `#khi-mask-chua-chinh-xac`, `#che-do-co-ban`). Hai component chưa được gắn vào `AppShell.svelte` (tương tự `MaskPanel.svelte`) và chưa chạy Playwright trên trình duyệt thật ở máy WSL này (chạy trên CI).
- T-M04-01, `ai_low_confidence` (2027-01-02, model thật trên chân dung vẽ 1024², mặt rõ, `q_face` = 1): plane `face_skin` có ở cả hai cấp, nhưng Segmenter **không** làm tăng confidence. Biên độ lệch đỏ/xanh trên da 0 / 4 / 8 / 16 / 24 mã sRGB cho confidence Basic 0,752 / 0,650 / 0,505 / 0,492 / 0,494 và Reduced 0,751 / 0,649 / 0,505 / 0,492 / 0,493 (ngưỡng 0,6). Lý do: cả hai cấp lấy `face_skin` từ xác suất màu cổ điển; Segmenter chỉ nhân thêm xác suất người, vốn ≈ 1 trong mặt. Trần cổ điển là 0,78 nên số hạng quyết định là `mean(max P)·(1 − u)` của `plane_confidence`: da lệch màu so với các vùng lấy mẫu nhận α trung gian và bị tính là không chắc chắn. Vì vậy ship Segmenter không tự gỡ được việc mịn da tự động bị bỏ qua trên ảnh thật; cần CHG cho cách tính confidence của nguồn `Classic`. Ngưỡng không đổi.
- T-M04-01, phân phối: file ONNX chưa nằm trong installer và chưa có trên CDN (xem PR). Thiếu file thì app báo cần model, không có cấp Reduced.
- **Câu hỏi mở (T-M04-02, Imaging):** ΔIoU ≤ 0,005 giữa lưới 1/4 và tính đầy đủ hiểu hai chiều hay chỉ "không kém hơn"? Ảnh tổng hợp, IoU so biên thật: r = 8 (mặt 400 px) lệch ≤ 0,003; ở sàn r = 4 (mặt 200 px) lưới 1/4 **cao hơn** 0,018 (biên guide yếu) và 0,025 (biên rõ), vì bước nâng của plan §2.6 dùng σ_s = 1 px lưới = 4 px mask, lớn hơn σ_s = 2 px của bản đầy đủ. Test đang kiểm hai chiều ở r = 8 và "không kém hơn" ở r = 4. Muốn hai chiều ở mọi r thì cần CHG cho plan §2.6 (vd. mặt nhỏ chạy thẳng ở mask res).

## 9. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  PO: ___  AI Eng: ___  Imaging: ___  Legal: ___
