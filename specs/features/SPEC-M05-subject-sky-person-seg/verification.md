---
id: VER-M05
spec: SPEC-M05
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-M05 (Mask AI chủ thể / trời / người)

> Gate S1/S2 duyệt phạm vi và hợp đồng theo CHG-0074. Ô `…` là bằng chứng còn chờ thực thi; giữ trạng thái kiểm chứng Draft. Ảnh eval ở kho riêng.

## 0. Cấu hình & quyết định
| Mục | Giá trị |
|---|---|
| Model (id@ver, sha256 rút gọn) | `mediapipe-selfie-segmenter@1.0.0` (ONNX fp32 `2f5752f0`, T-M04-01); trời cổ điển `classic@1` |
| Approval (dataset Segmenter, Q9) | Theo ủy quyền của chủ dự án, 2027-01-02 tới 2027-07-02 (CHG-0118); không có chữ ký Legal |
| Provider/precision | CPU fp32 …; DirectML cho Segmenter chưa đủ điều kiện trong lock |
| Bộ eval | chân dung … · phong cảnh … · sản phẩm … · Monk … |
| Quyết định phát hành (T-M05-11) | người/chủ thể có người: … · chủ thể không người: chỉ gợi ý · trời: … |

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-M05-01 | 01, 09 | TC-INT-SEG-001 | Đạt phần gate (T-M05-01); phần còn lại của AC chưa kiểm | `cargo test -p literaw-ai --test seg_license`: 4/4; lock chính (từ 2027-01-02): qua gate, thiếu file thì `E_MODEL_REQUIRED`; `speclint models` dev và release 0 lỗi (2026-12-26). Approval trong test chỉ là fixture. T-M05-06: fixture `ipc_mask_ai` phân biệt thiếu tệp hợp lệ, chặn license và thu hồi; nhánh lỗi license/thiếu tệp chưa kiểm qua command của app. |
| AC-M05-02 | 02, 03, 13 | TC-GOLD-SEG-001 | … | … |
| AC-M05-02 (fixture) | 02 | TC-UNIT-SEG-002 | Đạt | T-M05-02, `cargo test -p literaw-core --test seg_person`: kiểm ROI thân xoay và dịch theo roll, kẹp biên giữ hình vuông, chọn 6 ROI theo diện tích mặt trong nhóm 10 người và chỉ chạy lượt toàn ảnh khi thiếu mặt dùng được. Kiểm warp ngược, feather và plane Person R8. |
| AC-M05-02 (fixture) | 03 | TC-UNIT-SEG-004 | Đạt | T-M05-04, `cargo test -p literaw-core --test seg_subject`: chọn đúng 2/3 người theo diện tích mặt, giữ liên thông chéo và biên mềm của người được chọn, áp ngưỡng diện tích 25 %/giao vùng trung tâm 60 % cho vùng không có mặt. Kiểm ngưỡng người 1 % trên plane R8. |
| AC-M05-02 (spike) | 02 | S-M05-2 | Chờ T-M04-01 | Chưa đo IoU trên ảnh toàn thân và nhóm 10+ người. Lock chính chỉ có tệp TFLite fp16, chưa có ONNX fp32 đã xác nhận parity và qua gate. |
| AC-M05-03 | 04, 13 | TC-GOLD-SEG-002 | … | … |
| AC-M05-03 (fixture) | 04 | TC-UNIT-SEG-003 | Đạt | T-M05-03, `cargo test -p literaw-core --test seg_sky -- --include-ignored --nocapture`: cảnh 2048×1536 có chân trời răng cưa và lỗ trời liên thông đạt IoU 0,9767 (≥ 0,97), recall lỗ 88,78 %. Cảnh trong nhà và ảnh hằng cho mask rỗng, confidence 0. |
| AC-M05-03 (spike) | 04 | S-M05-1 | IoU TB 0,8378 trên 50 cảnh tổng hợp | 10 cảnh mỗi lát cắt: trời xanh 0,9381 · lỗ kín 0,9347 · sương 0,9284 · hoàng hôn 0,9365 · đêm 0,4513. Kết quả đêm dưới 0,80 cần xem lại trước khi bật áp tự động. Phép đo 50 ảnh phong cảnh thật chờ bộ ảnh có quyền sử dụng (T-M05-08 / BLK-002). |
| AC-M05-04 | 05 | TC-GOLD-SEG-003 | … | … |
| AC-M05-04 (fixture) | 05 | TC-UNIT-SEG-004 | Đạt | T-M05-04, `cargo test -p literaw-core --test seg_subject`: A02 rỗng hợp lệ cho gợi ý Classic với confidence ≤ 0,6, IoU ≥ 0,70 trên ảnh sản phẩm tổng hợp, plane và bit confidence giống nhau ở 1/4 luồng. Kiểm mask rỗng tin cậy thấp khi có mặt và giữ lỗi Segmenter khi A02 chưa có kết quả. |
| AC-M05-05 | 06 | TC-INT-SEG-002, TC-UNIT-PARSE-001 | Đạt phần seam tile; Boundary-F chưa đo | T-M05-05, `cargo test -p literaw-core --test seg_node`: plane `subject` tổng hợp, khung 9568×6376, tile 1024² và dải cắt ngang đường nối so với toàn khung, ΔE00 max 0,000000 (exposure +0,5 mô phỏng trên xám giữa, không qua đường export thật). `--test parsing_format` (literaw-ai): LRMK v1 round-trip lớp 8/25/26; `cargo fuzz run maskset` 61 s, 7,56 triệu lượt, không lỗi. |
| AC-M05-06 | 07, 10 | TC-INT-SEG-003, TC-INT-AI-010 | Đạt với fixture; mở lại ảnh qua đường app đã kiểm (sky) | T-M05-05, `cargo test -p literaw-core --test seg_node`: 0 span A05 sau 50 lần đổi `exposure.ev`/`hsl`/`look.lut_id`; miss khi đổi task, FaceSet, phiên bản model; khóa đĩa CPU = GPU. T-M05-06, `cargo test -p literaw-app --test ipc_mask_ai`: gọi job tái tạo trực tiếp với fixture đổi phiên bản; giữ nét cọ, không thêm History và cập nhật sidecar ở lần lưu kế tiếp. Mở ảnh nay tự gọi job tái tạo: `--test open_image_ipc production_scene_mask` mở lại DNG tổng hợp có tham chiếu `classic@0` không có plane, nhận `regenerated:true`, khung preview và PNG export trùng byte với trước khi đóng. |
| AC-M05-07 | 08, 11 | TC-INT-SEG-004, TC-INT-AI-007, TC-INT-AI-014, TC-PERF-SEG-003 | Đạt phần fixture + đường app (sky); chưa kiểm với model/ORT thật | `cargo test -p literaw-app --test ipc_mask_ai --test parsing_ipc`: 5/5 và 4/4. Kiểm terminal, hủy, lỗi, nền pending, sidecar P13, cache hit dưới 50 ms và payload CPU fallback với provider giả lập. App mount dịch vụ mask lúc khởi động. Sau khi gộp main, chạy `LITERAW_TEST_SCENE_IPC_TIMING=1 cargo test -p literaw-app --test open_image_ipc production_scene_mask -- --nocapture` trên DNG tổng hợp 64×48 qua Tauri mock IPC (sky cổ điển): trả job 0,31 ms (≤ 20 ms), cache hit 1,20 ms (≤ 50 ms); preview khớp export (ΔE00 p95 0,6921, SSIM 0,99997). Event fallback đã nối từ runtime ra `ai://runtime-changed` nhưng chưa kích hoạt bằng ORT thật. Subject/person qua app chưa kiểm (cần model được duyệt). |
| AC-M05-08 | 12 | TC-UNIT-SEG-001, TC-INT-SEG-005 | Đạt phần CPU 60 ảnh + harness parity; DirectML thật chờ BLK-007 | T-M05-02 (`seg_person`), T-M05-03 (`seg_sky`) và T-M05-09 (`cargo test -p literaw-core --test seg_parity`: 3/3): 60 ảnh tổng hợp (20 phong cảnh, 20 chân dung đa ROI xoay, 20 sản phẩm) bit-identical giữa 1 và 4 luồng cho `classic_sky`, `person` (fixture fp32) và `subject` (gồm `classic_focus_saliency`); đối chứng giả lập GPU vs CPU fp32 đạt min IoU 0,9993 (≥ 0,98 trên 20 lớp ≥ 1 % diện tích, đối chứng âm bắt lệch) và khóa đĩa A05 trùng CPU/GPU. Đối chứng DirectML thật bỏ qua trên Linux/WSL vì lock chính đang `ship:false`, `providers:["cpu"]` và chưa có ONNX fp32 (BLK-007 / T-M04-01). |
| AC-M05-09 | 14 | TC-GOLD-SEG-004 | … | … |
| AC-M05-10 | 15, 13 | TC-PERF-SEG-001, TC-PERF-SEG-002 | Đạt phần lập lịch & đo cục bộ TC-PERF-SEG-002 (T-M05-12); TC-PERF-SEG-001 chờ T-M05-10 | T-M05-12, `cargo test -p literaw-core --lib analysis::seg` (2/2) và `cargo test -p literaw-app --test seg_interactive` (4/4): kiểm trần `max(1, physical_cores − 2)` trên pool Rayon A05, nhường ở biên stage qua `PriorityGate` (`SETTLE`), hủy ≤ 200 ms khi đang nhường, đầu ra `classic_sky` bit-identical và đường `generate_scene_mask` qua `SessionRegistry`. Đo cục bộ (`--ignored --nocapture`, 2048×1365 `classic_sky` nền, 14/16 lõi vật lý, WSL2, khung mô phỏng 1024×683): baseline p95 0,812 ms, concurrent p95 0,837 ms (tỉ lệ 1,032× ≤ 1,10×). Chưa đo khung GPU thật trên cửa sổ app Tier B (chờ T-M05-10). |
| AC-M05-11 | 16 | TC-INT-SEG-006 | Đạt | T-M05-09, `cargo test -p literaw-app --test seg_privacy`: 3/3. Proxy TCP cục bộ (đã kiểm canary) ghi nhận 0 kết nối và 0 byte mạng khi tạo 20 mask M05 (5 `sky`, 5 `person`, 5 `subject` chân dung, 3 `subject` saliency, 2 `background`) ở mức log `trace` kèm crash/diagnostics bundle giả lập; 23 blob lưu cục bộ trong `AiResultCache`, 8 artefact log/crash/zip không lộ đường dẫn đầy đủ, PII, tọa độ mặt/keypoint, thống kê màu hay payload ảnh/mask; `literaw-core` không có dependency mạng và `Settings::default().privacy` tắt mặc định (`pii-scan.ps1` bỏ qua cục bộ do thiếu PowerShell, chạy trên CI). |
| AC-M05-12 | 17 | TC-E2E-SEG-001 | Đạt phần component/i18n/guide; E2E Chromium chạy trên CI | T-M05-07: `AiMaskButtons.svelte` gắn trong `MaskPanel.svelte` (đăng ký `edit.mask` trong `AppShell.svelte`). `vitest` (`tests/develop/aiMaskButtons.test.ts` + `maskPanel.test.ts`: 9/9) kiểm 4 nút `edit.mask.{subject,sky,background,person_all}` (`tooltip_short` ≤ 80 ký tự cả vi/en), khóa chỉ `person_all` (`aria-disabled="true"`) khi Segmenter không khả dụng trong khi `sky` vẫn chạy cổ điển, `aria-live="polite"` cho `pending`/gợi ý/tạo lại/chưa khả dụng và hướng dẫn `sky_none`/`subject_none` không báo lỗi. `i18n:check` 0 lỗi, `guide:lint` 0 lỗi (`#mask-ai`, `#mask-ai-tao-lai`). `ui/e2e/develop/seg.spec.ts` chờ chạy Chromium trên CI (máy cục bộ thiếu `libnspr4.so`). |

## 2. Ngân sách (p95)
| Chỉ số | Tier A | Tier B | Tier C | CPU | Đạt |
|---|---|---|---|---|---|
| person 3 lượt | … / ≤15 ms | … / ≤40 | … / ≤100 | … / ≤450 | … |
| classic_sky @2048 | … | … / ≤250 | … | 284,52 ms / ≤400 | Đạt trên máy đo cục bộ. `cargo bench -p literaw-core --bench seg_sky`, 2048×1365, Ryzen 9 9950X3D, WSL2, 25 mẫu đơn. Pool 8 luồng ghim vào 8 lõi vật lý (`taskset -c 16,18,20,22,24,26,28,30`). Lần không ghim: trung vị 182,89 ms, p95 980,20 ms khi tải máy dao động. Chờ đo Tier B (T-M05-10). |
| saliency @2048 | … | … / ≤200 | … | … / ≤350 | … |
| Refine @4096 | … / ≤30 | … / ≤80 | … / ≤250 | … / ≤900 | … |
| Tổng một task | … / ≤0,2 s | … / ≤0,5 s | … / ≤1,0 s | … / ≤2,5 s | … |
| Cache hit | … / ≤50 ms | | | | … |
| Slider khi A05 nền CPU | ≤ +10 % | | | +3,2 % (1,032×) | Đạt đo cục bộ (T-M05-12, `seg_interactive --ignored`, 14/16 lõi vật lý WSL2, 2048×1365 `classic_sky` nền, khung CPU mô phỏng 1024×683); chờ đo Tier B thật (T-M05-10). |

## 3. Chất lượng (IoU α ≥ 0,5)
| Task | Mục tiêu / floor | CPU | GPU | Đạt |
|---|---|---|---|---|
| subject (có người) | 0,90 / 0,90 | … | … | … |
| person | 0,90 / 0,90 | … | … | … |
| subject (không người, ≥ 70 % ảnh IoU ≥ 0,70) | gợi ý | … | — | … |
| sky classic (ngoại lệ v1) | 0,88 / 0,85 | … | — | … |
| Boundary-F subject/person | 0,80 / 0,75 | … | … | … |
| Cây bị gán trời / mây mỏng bỏ sót | ≤ 5 % / ≤ 10 % | … | — | … |
| GPU vs CPU IoU | ≥ 0,98 | — | … | … |
Lát cắt trời: xanh, mây dày, hoàng hôn, sương, đêm, tán cây, dây điện, kiến trúc → …

## 4. Bias Monk (person/subject, IoU, CI95)
| Nhóm | n | person | subject |
|---|---|---|---|
| 1–3 | … | … | … |
| 4–5 | … | … | … |
| 6–7 | … | … | … |
| 8–10 | … | … | … |
| Chênh max (gate ≤ 5, mục tiêu ≤ 3 điểm %) | | … | … |

## 5. i18n / Tooltip / Guide / A11y
- [x] vi/en `edit.mask.{subject,sky,background,person_all}` + trạng thái `common.mask.*` (spec §6)  - [x] tooltip ngắn ≤ 80, mô tả đúng đường cổ điển  - [x] guide `#mask-ai`, `#mask-ai-tao-lai`  - [x] aria-live

## 6. Hiến chương
- [x] 1 không mạng/log  - [ ] 4.2 tham chiếu CPU  - [ ] 7.4 bias  - [ ] 8 không model YELLOW ship thiếu approval  - [ ] 9 clean-room (bài báo)  - [ ] 12 hạ cấp/fallback

## 7. Vấn đề tồn đọng & ngoại lệ
- Q1–Q10 đã đóng trong spec và CHG-0074. Ghi đo trời theo floor v1 và ghi riêng FR-066 ≥ 0,92; đối chiếu TC-INT-AI-005/011 trong đợt sync QA.
- Segmenter còn thiếu approval dataset, ONNX/parity và số đo provider; IPC ghi sidecar chờ đồng bộ `AiRef.capability` qua T-M04-10. Kết quả các nhóm Monk thiếu mẫu phải ghi thiếu dữ liệu và chặn áp tự động.
- T-M05-05: `classic_sky` trả plane ở kích thước analysis (cạnh dài ≤ 2048), chưa phải `min(cạnh gốc, 4096)` của REQ-M05-06; A04 lấy mẫu lên qua `to_analysis`. Cần đối chiếu khi đo Boundary-F.

## 8. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  PO: ___  AI Eng: ___  Legal: ___
