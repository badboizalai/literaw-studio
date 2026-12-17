---
id: SPEC-L05
title: "Lens blur theo độ sâu (Should, v1.1): node N15B sau retouch, trước hiệu ứng — bản đồ độ sâu tương đối từ mask chủ thể/người M05 + gợi ý gradient/brush M01 (mặc định, không model mới) hoặc model depth chỉ khi qua LicenseGate; CoC theo độ sâu, tích chập chuẩn hóa nhiều lớp trong ánh sáng tuyến tính, khẩu độ tròn/lá, bokeh highlight, không inpainting; preview ≡ export, golden"
status: Draft            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
owner: Imaging Lead (A/R — toán CoC/bokeh, golden) · AI/Retouch Engineer (C — nguồn độ sâu, M05/M02) · Tech Lead (C — node N15B, GPU, tile) · UX (C — chọn điểm nét, brush độ sâu) · QA (C — golden, viền, bias) · Legal (C — license model depth, FTO synthetic DoF) · PO (C — phạm vi v1.1)
refs:
  fr: [FR-116]
  us: [US-076]
  nfr: [NFR-004, NFR-011, NFR-016, NFR-018, NFR-034, NFR-038, NFR-039, NFR-045, NFR-046, NFR-051, NFR-054, NFR-056, NFR-057, NFR-064]
  br: []
  imp: [IMP-GPU-013, IMP-AI-002]
  adr: []
  dec: [DEC-007, DEC-010, DEC-019, DEC-023, DEC-031, DEC-033, DEC-035, DEC-040, DEC-045, DEC-052, DEC-061, DEC-062, DEC-063, DEC-064, DEC-067, DEC-093, DEC-120, DEC-121, DEC-122, DEC-123, DEC-124]
  risk: [RISK-018, RISK-013]
  blk: [BLK-002, BLK-012]
  depends: [SPEC-M05, SPEC-M01, SPEC-M02, SPEC-M04, SPEC-P02, SPEC-P10, SPEC-P11, SPEC-P13, SPEC-L03, SPEC-F05]
  consumers: [SPEC-L01, SPEC-L04, SPEC-P12, SPEC-U03]
---
# SPEC-L05 — Lens blur theo độ sâu

> **Trạng thái phát hành:** spec **ngoài 1.0** (spec map: Should, v1.1, exec-spec Golden) — giữ **Draft** (`specs/README.md`). SRS ghi FR-116 = **W/v2**, US-076 = W/v2 → mâu thuẫn ưu tiên/release, đề xuất **DEC-120 (đề xuất)**, PO chốt ở **Q-17 (đề xuất)**.
>
> Thuật ngữ: Concept Clarity §2 (scene-referred, Non-destructive). Hiến chương 1 (offline), 3, **4** (linear, không clip ngầm, CPU tham chiếu, golden), **8.3** (model không có license thương mại rõ → không phát hành), **9** (clean-room), 10, 11, 12. Quyết định áp dụng: DEC-019 (linear Rec.2020), DEC-023 (slider p95), DEC-033 (kết quả AI cache theo (hash ảnh, model@version)), DEC-035 (VRAM nạp tuần tự), DEC-045 (tile ≤ 0,1), DEC-052 (fp32), DEC-061 (toạ độ khung O), DEC-062 (nét brush `lrs1`), DEC-063 (mẫu ID node mở rộng), DEC-064/BLK-012 (không inpainting sạch), DEC-040/DEC-067/RISK-018 (FTO), DEC-093 (thứ tự N16 không đổi). Toán: `contracts/lensblur-math.md`; nguồn độ sâu: `contracts/depth-sources.md`. Nguồn license: `13-open-source/02_AI_MODEL_LICENSE_MATRIX.md` §7 (Depth Anything V2: **Small** weights Apache-2.0 nhưng dataset **?** ⇒ **YELLOW**; Base/Large/Giant CC-BY-NC-4.0), `01_OSS_CATALOG.md` (Depth: Optional).
>
> **Clean-room:** CoC theo mô hình thấu kính mỏng (sách quang học cơ bản; Potmesil & Chakravarty 1981), tích chập chuẩn hóa (Knutsson & Westin 1993 — đã dùng ở DEC-072), pull-push (Gortler et al. 1996), hợp lớp "over" (Porter & Duff 1984). Không đọc mã lens blur của darktable/GIMP (GPL) hay phần mềm thương mại; "Lens Blur"/"Portrait mode" của Adobe/Apple/Google chỉ mô tả hành vi quan sát.

## 1. Bối cảnh & mục tiêu
Creator và photographer chân dung muốn "xóa phông" sau khi chụp (US-076) khi ống kính/khẩu độ không đủ tách nền — trend phổ biến ở VN/CN (ảnh kỷ yếu, du lịch, sản phẩm). Hai rào cản: (1) **license**: model độ sâu mạnh công khai đều YELLOW/RED (Depth Anything V2 Small có weights Apache-2.0 nhưng dataset chưa xác minh; bản lớn CC-BY-NC); (2) **viền**: mờ nền theo mask dễ tạo quầng màu chủ thể lan ra nền và "vùng hở" sau viền chủ thể — vốn cần inpainting, mà BLK-012 chưa có model sạch.

L05 chọn đường phát hành được: **nguồn độ sâu theo lớp** từ mask chủ thể/người M05 (đã có chuỗi license) + gợi ý gradient/brush của người dùng (M01), model depth chỉ là **tùy chọn sau LicenseGate**; thuật toán **tích chập chuẩn hóa nhiều lớp** trong ánh sáng tuyến tính — nền được làm mờ chỉ từ pixel nền nên không lan màu chủ thể, vùng hở được lấp bằng chính phép chuẩn hóa + pull-push cổ điển (không inpainting model). Kết quả tất định, preview ≡ export, CoC tính theo tỉ lệ cạnh dài nên độc lập độ phân giải.

Người hưởng lợi: creator/người mới (P6), chân dung/kỷ yếu, sản phẩm; Legal (không phụ thuộc model YELLOW); QA (golden với cảnh tổng hợp có độ sâu chuẩn).

## 2. Phạm vi
- **Trong phạm vi:**
  - Section mới `lens_blur.*` trong DevelopParams (CHG P02 đề xuất, `contracts/schema-extension.md`): `amount`, `focus_mode` (`subject` | `point`), `focus_x/focus_y`, `focal_range`, `depth_source` (`layers` | `ai_depth`), `bg_near` (gradient gần–xa), `shape` (`circle` | `blades`), `blades` 5–9, `blade_rotation`, `highlight_boost`, `highlight_threshold`, `feather_px`, tham chiếu mask gợi ý (`gradient_mask_id`, `focus_strokes`, `blur_strokes`).
  - Nguồn độ sâu `layers` (mặc định, không model mới): chủ thể = mặt phẳng nét, nền = xa; gradient tuyến tính M01 cho nền gần–xa; brush "giữ nét"/"làm mờ" sửa độ sâu.
  - Nguồn `ai_depth` (Optional): model độ sâu tương đối chỉ khi có trong `models.lock.json` và qua `LicenseGate` (M02); kết quả cache DEC-033.
  - Node **N15B Lens blur** sau N15, trước N16 (DEC-122 (đề xuất)); CoC, phân lớp, tích chập chuẩn hóa với kernel khẩu độ thủ tục, hợp lớp, bokeh highlight tuyến tính, lấp vùng hở pull-push.
  - CPU tham chiếu, WGSL, tile/halo, preview giảm độ phân giải với CoC tỉ lệ, golden SYN-DOF, perf, UI (panel Hiệu ứng → nhóm "Xóa phông"), overlay bản đồ độ sâu.
- **Ngoài phạm vi (Out of scope):**
  - Huấn luyện/đóng gói model độ sâu; model YELLOW/RED trong bản phát hành khi chưa có `approval` Legal bằng văn bản (Depth Anything V2 Base/Large/Giant: CC-BY-NC — không bao giờ); dùng bản đồ độ sâu nhúng của điện thoại (HEIF depth, Q4).
  - Inpainting/sinh nội dung sau chủ thể (BLK-012, DEC-064).
  - Soft focus (FR-117 — spec riêng), tilt-shift như hiệu ứng riêng (làm được bằng gradient `layers` nhưng không có preset UI riêng — Q5), quang sai bokeh (cat-eye, onion ring, CA dọc), mờ chuyển động.
  - Segmentation chủ thể/người (SPEC-M05), engine mask/brush (SPEC-M01), thứ tự N16 (SPEC-L03 — không đổi).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-L05-01 | Ubiquitous | Tham số lens blur SHALL nằm trong section `lens_blur.*` của DevelopParams theo `contracts/schema-extension.md`; `amount` = 0 (mặc định) SHALL làm N15B bị bỏ qua và đầu ra bit-identical với khi không có node. | FR-116, DEC-122 (đề xuất), NFR-034 |
| REQ-L05-02 | Ubiquitous | Hệ thống SHALL dựng bản đồ độ sâu tương đối `D(x)` ∈ [0, 1] (0 = gần, 1 = xa) ở analysis space khung O theo `contracts/depth-sources.md`, và lấy mẫu sang không gian pixel N15B qua `GeomMap` (P10) + nâng mẫu `A04 MaskRefine` (M04). | FR-116, DEC-061 |
| REQ-L05-03 | Optional | WHERE `depth_source` = `layers`, hệ thống SHALL tính `D = (1 − α_s)·D_bg` với α_s = mask `subject` (M05; `person` khi `focus_mode`=`subject` và ảnh có người), `D_bg = mix(bg_near_depth, 1, g)` với g = α của gradient tuyến tính M01 nếu có (không có → g = 1), rồi áp brush `focus_strokes` (D → D_f) và `blur_strokes` (D → 1). | FR-116, REQ-M05-03, REQ-M01-04 |
| REQ-L05-04 | Optional | WHERE `depth_source` = `ai_depth` và một model độ sâu có trong `models.lock.json` đã qua `LicenseGate` (M02), hệ thống SHALL chạy model qua `InferenceService` (fp32, DEC-052), chuẩn hóa đầu ra về `D` theo `depth-sources.md` §3, cache theo (hash ảnh, model@version) (DEC-033) và vẫn áp brush sửa độ sâu. | DEC-121 (đề xuất), NFR-045, Constitution 8.3 |
| REQ-L05-05 | Unwanted | IF model độ sâu vắng, chưa được đồng ý tải, không qua gate hoặc bị thu hồi THEN hệ thống SHALL hạ cấp `depth_source` về `layers` khi render, giữ giá trị `ai_depth` trong sidecar, hiển thị lý do i18n; hệ thống SHALL không tải/chạy model không có trong lock. | DEC-121 (đề xuất), REQ-M05-09 |
| REQ-L05-06 | Ubiquitous | Độ sâu nét `D_f` SHALL = trung vị `D` trên chủ thể (α_s ≥ 0,5) khi `focus_mode` = `subject`, hoặc `D` tại (`focus_x`, `focus_y`) (trung vị cửa sổ 0,01·cạnh dài) khi `focus_mode` = `point`; bán kính CoC SHALL là `c(x) = r_max·a·min(1, max(0, |D(x) − D_f| − w/2)/(1 − w/2))` với a = `amount`/100, w = `focal_range`/100, `r_max` = 0,025·cạnh dài ảnh đang render (`lensblur-math.md` §1). | FR-116, DEC-124 (đề xuất) |
| REQ-L05-07 | Ubiquitous | Hệ thống SHALL lượng tử CoC thành K = 8 lớp theo độ sâu, làm mờ từng lớp bằng **tích chập chuẩn hóa** (màu tiền nhân α_k và α_k với cùng kernel khẩu độ bán kính r_k) chỉ từ pixel thuộc lớp đó hoặc xa hơn, rồi hợp lớp từ xa tới gần bằng toán tử "over" (`lensblur-math.md` §2–3); pixel chủ thể (c ≤ 0,5 px) SHALL không nhận màu từ pixel nền. | DEC-123 (đề xuất), FR-116 |
| REQ-L05-08 | Unwanted | IF trọng số chuẩn hóa của một pixel nền sau tích chập < 1e-3 (vùng hở sau chủ thể) THEN hệ thống SHALL lấp bằng pull-push nhiều tầng trên chính lớp nền đã làm mờ (`lensblur-math.md` §4); hệ thống SHALL không gọi inpainting (cổ điển hay AI) và không sinh nội dung mới. | BLK-012, DEC-064, DEC-123 (đề xuất) |
| REQ-L05-09 | Ubiquitous | Kernel khẩu độ SHALL sinh thủ tục: `circle` (đĩa, biên làm mềm 1 px) hoặc `blades` (đa giác đều n ∈ [5, 9] cánh, xoay `blade_rotation`), năng lượng chuẩn hóa = 1; không dùng texture/ảnh kernel bên thứ ba. | FR-116, Constitution 8 |
| REQ-L05-10 | Ubiquitous | Mọi phép làm mờ SHALL thực hiện trong linear Rec.2020 scene-referred (DEC-019), f32; `highlight_boost` > 0 SHALL nhân phần năng lượng vượt `highlight_threshold` (luminance tuyến tính) trước khi làm mờ theo `lensblur-math.md` §5 với hệ số ≤ 4, không kẹp giá trị > 1 (không clip ngầm). | Constitution 4.1, 4.3, NFR-038 |
| REQ-L05-11 | Ubiquitous | N15B SHALL nằm sau N15 (retouch) và trước N16 (effects), cache `high` theo (khóa đầu vào N15, hash `lens_blur.*`, khóa bản đồ độ sâu); đổi tham số lens blur SHALL không làm dirty N00–N15 hay mask AI; thứ tự N16 (DEC-093) SHALL không đổi. | DEC-122 (đề xuất), DEC-093 |
| REQ-L05-12 | Ubiquitous | Hệ thống SHALL có hiện thực CPU tham chiếu f32; GPU SHALL khớp CPU với ΔE00 mean ≤ 0,3, p95 ≤ 1,0 trên golden; cùng ảnh + tham số + bản đồ độ sâu cache SHALL cho bit-identical giữa hai lần chạy cùng thiết bị. | Constitution 4.2, NFR-034, DEC-033 |
| REQ-L05-13 | Ubiquitous | Export theo tile SHALL dùng halo ⌈r_max⌉ + 2 px và cho ΔE00 max ≤ 0,1 tại biên tile so với full-frame; preview dừng (CoC tỉ lệ theo độ phân giải preview) vs export thu nhỏ cùng kích thước SHALL ΔE00 p95 ≤ 1,0 và SSIM ≥ 0,98. | DEC-045, NFR-039, DEC-124 (đề xuất) |
| REQ-L05-14 | State | WHILE người dùng kéo slider lens blur, N15B SHALL render ở độ phân giải preview với CoC tỉ lệ, p95 ≤ 12 ms Tier B (≤ 6 ms Tier A, ≤ 25 ms Tier C) và frame tổng trong ngân sách NFR-004/DEC-023. | NFR-004, DEC-023 |
| REQ-L05-15 | Event | WHEN mở ảnh có `lens_blur.amount` > 0 mà bản đồ độ sâu chưa sẵn (mask/model đang chạy nền), hệ thống SHALL hiển thị ảnh không lens blur kèm trạng thái "đang chuẩn bị độ sâu", áp ngay khi sẵn; export SHALL chờ bản đồ độ sâu (job nền, hủy được), không xuất ảnh thiếu hiệu ứng. | REQ-M05-10, Constitution 3.4 |
| REQ-L05-16 | Unwanted | IF `depth_source` = `layers`, `focus_mode` = `subject` và M05 không tìm thấy chủ thể (mask rỗng/độ tin cậy thấp) THEN hệ thống SHALL chuyển gợi ý sang `focus_mode` = `point` kèm thông báo i18n, không tự đổi tham số đã lưu; khi không có chủ thể, gradient hay brush, slider `amount` SHALL bị vô hiệu kèm lý do. | Constitution 12, REQ-M05-13 |
| REQ-L05-17 | Event | WHEN người dùng vẽ brush "giữ nét"/"làm mờ", hệ thống SHALL lưu nét theo định dạng `lrs1` (DEC-062) trong `lens_blur.focus_strokes`/`blur_strokes`, mỗi nét một bước lịch sử, và cập nhật preview trong ngân sách REQ-L05-14. | DEC-062, REQ-M01-08 |
| REQ-L05-18 | Ubiquitous | Hệ thống SHALL kiểm thử chất lượng viền trên bộ chân dung phân nhóm Monk (4 nhóm): tỉ lệ ảnh có lỗi viền (quầng/khuyết > ngưỡng `lensblur-math.md` §6) giữa các nhóm SHALL chênh ≤ 5 điểm % (gate, DEC-031) / ≤ 3 (mục tiêu). | DEC-031, REQ-M05-14 |
| REQ-L05-19 | Ubiquitous | Mọi control L05 SHALL có key i18n 4 trường (DEC-007) dưới `effects.lens_blur.*`, tooltip ngắn ≤ 80 ký tự (DEC-010), bàn phím, aria-label; overlay độ sâu SHALL có chú giải chữ (gần/xa), không chỉ dựa vào màu. | Constitution 5–6, 11, NFR-051, NFR-054, NFR-056, NFR-057 |
| REQ-L05-20 | Ubiquitous | Bản đồ độ sâu, mask và tensor SHALL chỉ tồn tại trong bộ nhớ/`AiResultCache` cục bộ; sidecar chỉ chứa tham số và tham chiếu mask/nét; log chỉ chứa số lượng/thời gian; không gửi mạng/telemetry. | Constitution 1.3–1.4, NFR-046, RISK-013 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-L05-01** (REQ-L05-01, REQ-L05-11, REQ-L05-20)
  - Given ảnh bất kỳ, When `amount` = 0, Then đầu ra bit-identical với pipeline không có N15B và N15B không dispatch; Given đổi `lens_blur.amount`, Then chỉ N15B…N18 dirty (đếm cache hit N00–N15, mask AI không tính lại); sidecar chỉ có tham số + tham chiếu (validate schema), không bản đồ độ sâu; 0 byte mạng.
  - Kiểm chứng: TC-UNIT-LBL-001, TC-INT-LBL-001
- **AC-L05-02** (REQ-L05-02, REQ-L05-03, REQ-L05-06)
  - Given SYN-DOF (cảnh tổng hợp có độ sâu chuẩn: chủ thể phẳng trước 3 mặt phẳng nền và sàn nghiêng), mask chủ thể chuẩn và gradient tuyến tính, When dựng `D` nguồn `layers`, Then `D` = 0 trên chủ thể, đơn điệu theo gradient trên nền, brush đổi đúng vùng; `D_f` đúng định nghĩa; `c(x)` khớp công thức (sai ≤ 1e-5·r_max), c = 0 trong dải nét; ảnh xoay/crop: `D` bám đúng vị trí qua `GeomMap` (≤ 1 px analysis).
  - Kiểm chứng: TC-UNIT-LBL-002, TC-UNIT-LBL-003
- **AC-L05-03** (REQ-L05-04, REQ-L05-05)
  - Given không có model độ sâu trong lock và sidecar có `depth_source` = `ai_depth`, When render, Then dùng `layers`, UI báo lý do i18n, sidecar giữ `ai_depth`; Given model mock qua gate, When render hai lần, Then lần hai lấy cache (không suy luận), brush vẫn áp; không model ngoài lock nào được nạp (kiểm log M02).
  - Kiểm chứng: TC-INT-LBL-002
- **AC-L05-04** (REQ-L05-07, REQ-L05-08)
  - Given SYN-DOF với chủ thể đỏ bão hòa trước nền xanh, `amount` 100, When render, Then pixel chủ thể (c ≤ 0,5 px) đổi ΔE00 ≤ 0,5; trên dải nền rộng r_max quanh chủ thể, thành phần đỏ lan ra (so tham chiếu nền-thuần) ΔE00 p95 ≤ 2; không pixel nào có trọng số chuẩn hóa < 1e-3 sau pull-push; so với tham chiếu scatter CPU chính xác (per-pixel, kernel đúng): ΔE00 mean ≤ 1,5, SSIM ≥ 0,95; không có bước inpainting nào được gọi.
  - Kiểm chứng: TC-GOLD-LBL-001, TC-UNIT-LBL-004
- **AC-L05-05** (REQ-L05-09, REQ-L05-10)
  - Given ảnh đèn điểm tổng hợp (giá trị tuyến tính 8,0), When `shape` = `circle` và `blades` 5/6/9 cánh xoay 0°/20°, Then hình bokeh đo được khớp đa giác/đĩa (IoU ≥ 0,95 với hình lý thuyết), tổng năng lượng bảo toàn ± 0,5 %; `highlight_boost` 100 tăng năng lượng vùng vượt ngưỡng đúng hệ số ≤ 4; không giá trị nào bị kẹp về 1 trong N15B.
  - Kiểm chứng: TC-UNIT-LBL-005, TC-GOLD-LBL-002
- **AC-L05-06** (REQ-L05-12)
  - Given G-DOF (≥ 20 ảnh có release: chân dung, sản phẩm, kỷ yếu) + SYN-DOF, When so CPU và GPU, Then ΔE00 mean ≤ 0,3, p95 ≤ 1,0; hai lần chạy bit-identical; golden được Imaging Lead duyệt.
  - Kiểm chứng: TC-GOLD-LBL-003
- **AC-L05-07** (REQ-L05-13)
  - Given ảnh 61MP `amount` 100, When export tile 1024² vs full-frame, Then ΔE00 max ≤ 0,1 tại biên tile; preview dừng vs export thu nhỏ cùng kích thước ΔE00 p95 ≤ 1,0, SSIM ≥ 0,98.
  - Kiểm chứng: TC-INT-LBL-003, TC-GOLD-LBL-004
- **AC-L05-08** (REQ-L05-14, REQ-L05-17)
  - Given 24MP, máy Tier A/B/C, When kéo `amount` và `focal_range` 100 lần, vẽ 20 nét brush, Then N15B preview p95 ≤ 6/12/25 ms, frame tổng trong NFR-004; mỗi nét một bước Ctrl+Z; nét lưu `lrs1`; export 24MP phần N15B ≤ 1,5 s Tier B.
  - Kiểm chứng: TC-PERF-LBL-001, TC-E2E-LBL-001
- **AC-L05-09** (REQ-L05-15)
  - Given ảnh có lens blur, cache AI trống, When mở ảnh, Then preview hiện ngay (không lens blur) với trạng thái "đang chuẩn bị độ sâu", áp khi mask sẵn mà không nhấp nháy ngược; When export trước khi mask sẵn, Then job chờ (tiến trình, hủy được) và ảnh xuất có lens blur.
  - Kiểm chứng: TC-INT-LBL-004, TC-E2E-LBL-002
- **AC-L05-10** (REQ-L05-16)
  - Given ảnh phong cảnh không có người/chủ thể rõ, When bật `focus_mode` = `subject`, Then gợi ý chuyển `point` hiện ra, tham số lưu không đổi; khi chưa có chủ thể/gradient/brush, slider `amount` vô hiệu với lý do i18n.
  - Kiểm chứng: TC-INT-LBL-005
- **AC-L05-11** (REQ-L05-18)
  - Given bộ chân dung phân nhóm Monk (n ≥ 30/nhóm; thiếu → "không đủ dữ liệu"), When `amount` 70, `focus_mode` = `subject`, Then chênh tỉ lệ lỗi viền giữa nhóm ≤ 5 điểm % với CI95 bootstrap (báo cáo so mục tiêu 3).
  - Kiểm chứng: TC-GOLD-LBL-005
- **AC-L05-12** (REQ-L05-19)
  - Given locale vi/en, When CI i18n + tooltip lint, Then mọi control có 4 trường, tooltip ≤ 80 ký tự; chọn điểm nét được bằng bàn phím (phím mũi tên di chuyển con trỏ điểm nét, Enter đặt); overlay độ sâu có chú giải chữ; NVDA đọc giá trị slider.
  - Kiểm chứng: TC-E2E-LBL-003

## 5. Ngân sách phi chức năng
Đề xuất — chốt sau spike T-L05-02 (Q6). Ảnh 24MP, `amount` 100 (r_max = 0,025·cạnh dài ≈ 150 px), p95.
| Chỉ số | Tier A | Tier B | Tier C | CPU (Tier B) | TC |
|---|---|---|---|---|---|
| N15B preview fit-screen (CoC tỉ lệ) | ≤ 6 ms | ≤ 12 ms | ≤ 25 ms | ≤ 150 ms | TC-PERF-LBL-001 |
| Dựng `D` nguồn `layers` (analysis 2048, mask sẵn) | — | — | — | ≤ 10 ms | TC-PERF-LBL-001 |
| Export 24MP phần N15B (tile) | ≤ 0,6 s | ≤ 1,5 s | ≤ 4 s | ≤ 12 s | TC-PERF-LBL-001 |
| Model độ sâu tùy chọn (một lần/ảnh, cache) | theo NFR-011 (< 2 s Tier B, < 8 s CPU) | | | | TC-PERF-LBL-001 |
- **VRAM:** 8 lớp × (RGBA f16) ở độ phân giải preview + bản đồ `D` R16 ≤ 160 MB @ preview 4K; export theo tile ≤ 256 MB @61MP (NFR-018); model độ sâu tuân DEC-035. **RAM CPU:** ≤ 120 MB thêm (NFR-016).
- **Chất lượng:** CPU vs GPU ΔE00 mean ≤ 0,3, p95 ≤ 1,0; tile ≤ 0,1; preview vs export p95 ≤ 1,0, SSIM ≥ 0,98; chủ thể ΔE00 ≤ 0,5; lan màu p95 ≤ 2; bias viền ≤ 5 điểm %.

## 6. UX, i18n, tooltip, hướng dẫn
### 6.1 Luồng
- Panel **Hiệu ứng** → nhóm **Xóa phông (Lens blur)** (trên nhóm Glow; ở mọi chế độ, Một chạm chỉ có `amount`). Bật `amount` > 0 lần đầu: nếu mask chủ thể chưa có → chạy M05 nền (đồng ý tải model theo M02 nếu cần) — trạng thái "đang chuẩn bị độ sâu".
- Control: `amount`, `focus_mode` (Chủ thể / Chọn điểm — click trên viewer), `focal_range`, `depth_source` (Theo lớp / AI — mục AI chỉ hiện khi có model qua gate), gradient nền gần–xa (tạo/sửa gradient M01 ngay trong nhóm), brush "Giữ nét"/"Làm mờ", `shape` + `blades` + `blade_rotation`, `highlight_boost` + `highlight_threshold`, `feather_px`, nút xem **bản đồ độ sâu** (overlay xám + chú giải gần/xa).
- Preset (L01): được mang `amount`, `shape`, `blades`, `highlight_*`, `focal_range`, `focus_mode` = `subject`; **không** mang điểm nét, gradient, nét brush (gắn ảnh).
### 6.2 i18n & tooltip (key mới, DEC-007)
`effects.lens_blur.amount`, `effects.lens_blur.focus_mode`, `effects.lens_blur.focus_point`, `effects.lens_blur.focal_range`, `effects.lens_blur.depth_source`, `effects.lens_blur.bg_gradient`, `effects.lens_blur.focus_brush`, `effects.lens_blur.blur_brush`, `effects.lens_blur.shape`, `effects.lens_blur.blades`, `effects.lens_blur.blade_rotation`, `effects.lens_blur.highlight_boost`, `effects.lens_blur.highlight_threshold`, `effects.lens_blur.feather`, `effects.lens_blur.show_depth`; thông báo `effects.lens_blur.info_preparing_depth`, `effects.lens_blur.info_no_subject`, `effects.lens_blur.info_ai_depth_unavailable`. Sổ hướng dẫn: `09-hieu-ung#xoa-phong` (nguồn độ sâu, sửa viền bằng brush, giới hạn với tóc/vật trong suốt).
### 6.3 A11y & trung thực
- Điểm nét chọn được bằng bàn phím; overlay độ sâu có chú giải chữ; slider bước 1/10.
- Tooltip nói rõ đây là **mô phỏng** dựa trên mask, có thể sai ở tóc/kính/vật trong suốt; không quảng cáo "như ống kính f/1.2".

## 7. Dữ liệu & hợp đồng
- `contracts/lensblur-math.md` — CoC, phân lớp, tích chập chuẩn hóa, hợp lớp, pull-push, kernel khẩu độ, bokeh highlight, chỉ số viền, preview/tile.
- `contracts/depth-sources.md` — nguồn `layers`, `ai_depth` (license, chuẩn hóa), brush sửa độ sâu, cache, hạ cấp.
- `contracts/lensblur_types.rs` — `LensBlurParams`, `FocusMode`, `DepthSource`, `ApertureShape`, `LensBlurUniforms` (bytemuck), trait `DepthProvider`.
- `contracts/schema-extension.md` — CHG đề xuất cho SPEC-P02/P13: section `lens_blur.*`, node `N15B`, mẫu ID node.
- IPC: `dev_set_params` (path `/lens_blur/*`), `mask_ai_generate{task:'subject'}` (M05), `lens_blur_depth_preview` (đề xuất — trả overlay độ sâu), sự kiện `job://progress{kind:'depth'}` (đề xuất).

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** M05 (`subject`/`person`, hạ cấp, cache), M01 (gradient tuyến tính, brush `lrs1`), M04 (`A04 MaskRefine` nâng mẫu), M02 (LicenseGate, InferenceService cho model độ sâu tùy chọn), P02 (node N15B — CHG đề xuất), P10 (`GeomMap`), P11 (tile/halo, pyramid), P13 (section mới), L03 (N16 ngay sau; không đổi thứ tự).
- **Rủi ro:**
  1. **License model độ sâu (Constitution 8.3):** Depth Anything V2 Small YELLOW (dataset **?**), bản lớn CC-BY-NC → v1.1 phát hành với `layers`; `ai_depth` chỉ `dev_only` tới khi Legal duyệt bằng văn bản (DEC-121 (đề xuất), Q2).
  2. **Không có inpainting sạch (BLK-012):** vùng hở sau chủ thể lấp bằng pull-push của nền đã mờ — chấp nhận "nhòe mềm" ở CoC lớn; không sinh nội dung.
  3. **FTO (RISK-018):** xóa phông tổng hợp theo độ sâu/mask (portrait mode) có thể có bằng sáng chế; tích chập chuẩn hóa/pull-push cũng cần rà soát → bổ sung phạm vi FTO (Q3).
  4. Chất lượng viền phụ thuộc mask M05 (tóc, kính, vật trong suốt) — bias theo tông da/kiểu tóc kế thừa M05 → gate REQ-L05-18; brush sửa tay.
  5. Hiệu năng với r_max lớn trên Tier C → preview CoC tỉ lệ + lớp giảm mẫu (spike).
  6. Thiếu ảnh có release cho G-DOF (BLK-002) → SYN-DOF tổng hợp là golden chính.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q1 — **Release & ưu tiên:** spec map L05 = Should/v1.1; SRS FR-116 + US-076 = W/v2. Đề xuất DEC-120 (đề xuất): L05 nhắm v1.1 với nguồn `layers`; sửa SRS FR-116 → S/v1.1 sau khi PO chốt (Q-17 (đề xuất)). — PO — trước Review
- [ ] Q2 — Legal xác minh dataset huấn luyện Depth Anything V2 Small (Hypersim/vKITTI/pseudo-label) và quyết YELLOW → GREEN/approval hay giữ `dev_only`; có ứng viên độ sâu khác có chuỗi license sạch (hoặc Track B tự huấn luyện) không? — Legal + AI Lead — trước Beta v1.1
- [ ] Q3 — Thêm "xóa phông tổng hợp theo độ sâu/mask", tích chập chuẩn hóa, pull-push vào phạm vi FTO RISK-018 (như DEC-067). — Legal — trước Beta v1.1
- [ ] Q4 — Đọc bản đồ độ sâu nhúng (HEIF/JPEG portrait của điện thoại)? Ngoài phạm vi RAW-first; để sau. — PO + Tech Lead — trước Review
- [ ] Q5 — Có preset UI "Tilt-shift" riêng (gradient đối xứng) không, hay chỉ hướng dẫn trong sổ tay? — UX + Trend Curator — trước Review
- [ ] Q6 — Ngân sách §5, K = 8 lớp, r_max = 2,5 % cạnh dài là đề xuất; chốt sau spike T-L05-02 (lớp vs scatter vs separable). — Tech Lead + Imaging Lead — S-v1.1
- [ ] Q7 — Vị trí node: N15B (sau retouch, trước effects — DEC-122 (đề xuất)) cần CHG P02 mở rộng mẫu ID node `^(N\d{2}[DNRB]?|A\d{2})$` (DEC-063) và CHG P13 cho section `lens_blur`. — Tech Lead — trước Review
- [ ] Q8 — Ảnh có lens blur được áp qua preset hàng loạt (U08) sẽ kích hoạt M05 cho mọi ảnh — chỉ cho phép khi M05 đạt "ship floor" áp tự động (REQ-M05-13)? — PO + AI Lead — trước Review
