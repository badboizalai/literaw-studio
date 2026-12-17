---
id: SPEC-R07
title: "Chỉnh dáng thân (body reshape, Could, v1.1): thon eo, hông, chân dài từ đường dẫn thân do người dùng đặt (pose model chỉ là gợi ý tùy chọn sau LicenseGate) + mask người M05 → MLS ngược dùng chung trường warp với R05 (một lần resample), neo khung ảnh/đầu/bàn chân, bảo toàn đường thẳng nền, trần tuyệt đối 6/6/5 %, không inpainting, không tự động"
status: Draft            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
owner: AI/Retouch Engineer (A/R) · Imaging Lead (C — warp, resample) · Trend Curator + UX (C — trần, mặc định, BAP) · QA (C — displacement %, line-bend, đa dạng vóc dáng) · Legal (C — license pose model, FTO MLS, quy định gắn nhãn ảnh chỉnh dáng) · PO (C — phạm vi v1.1)
refs:
  fr: [FR-106, FR-107, FR-108, FR-109]
  us: [US-070, US-071]
  nfr: [NFR-004, NFR-016, NFR-018, NFR-034, NFR-039, NFR-045, NFR-046, NFR-051, NFR-054, NFR-056, NFR-057, NFR-064]
  br: [BR-008, BR-009, BR-014]
  imp: [IMP-RET-012, IMP-RET-008]
  adr: []
  dec: [DEC-007, DEC-010, DEC-031, DEC-033, DEC-040, DEC-045, DEC-061, DEC-062, DEC-064, DEC-067, DEC-074, DEC-078, DEC-115, DEC-116, DEC-117, DEC-118, DEC-119]
  risk: [RISK-006, RISK-007, RISK-013, RISK-018]
  blk: [BLK-002, BLK-012]
  depends: [SPEC-R05, SPEC-M05, SPEC-M03, SPEC-M02, SPEC-M01, SPEC-P02, SPEC-P10, SPEC-P11, SPEC-P13, SPEC-F05]
  consumers: [SPEC-R06, SPEC-L01, SPEC-L04, SPEC-U08]
---
# SPEC-R07 — Chỉnh dáng thân (body reshape)

> **Trạng thái phát hành:** spec **ngoài 1.0** (spec map: Could, v1.1) — giữ **Draft** (`specs/README.md`). SRS ghi FR-106/107 = C/v2, FR-108/109 = W/v2 → mâu thuẫn release, đề xuất **DEC-115 (đề xuất)**, PO chốt ở **Q-16 (đề xuất)**.
>
> Thuật ngữ: Concept Clarity §2 (**Retouch**, **Guardrail**, **Context Profile**), §4.2 (trần liquify theo ngữ cảnh, cột thân). Hiến chương 1.3, 2, 4.2, **7.1** (giới hạn trên cho đổi dáng), 7.3, **7.4** (không tự động thay đổi cơ thể khi chưa xác nhận; tôn trọng đa dạng), **8.3** (model chưa có license thương mại rõ → không phát hành), **9** (clean-room), 10, 11, 12. Quyết định áp dụng: DEC-074 (thứ tự lớp retouch — R07 mở rộng, xem DEC-117 (đề xuất)), DEC-078 (tham số số nguyên), DEC-061 (toạ độ chuẩn hóa khung O), DEC-062 (định dạng nét — tham khảo cho guide), DEC-033 (kết quả AI cache), DEC-040/DEC-067/RISK-018 (FTO), DEC-064/BLK-012 (không có inpainting sạch). Toán warp dùng lại `SPEC-R05/contracts/warp-math.md` (MLS similarity ngược, lưới, B-spline, Jacobian, đường thẳng nền, resample); phần riêng thân: `contracts/body-models.md`, `contracts/body-warp.md`. Nguồn: `05_RETOUCH_ENGINE.md` §6 (tham số, "cap ±6 %", "UI mặc định ≤ 50 % range"), `09_BEAUTY_STANDARDS_CONTEXT.md` §3 ("Dáng thân ≤ 3 % / 3–6 % / > 6 %"), §5 (gắn nhãn ảnh chỉnh dáng Na Uy/Pháp), §8 (G-08, G-09); `context_profiles.json` (`liquify_max_pct.body`); `SPEC-R06/contracts/context-defaults.md`; IMP-RET-012.
>
> **Clean-room / license:** biến dạng MLS theo Schaefer, McPhail & Warren (SIGGRAPH 2006) — dùng chung hiện thực R05; đường biên thân từ mask `person` M05 (không model mới); pose model (MediaPipe Pose Landmarker, RTMPose…) **chưa có dòng trong ma trận license** `13-open-source/02_AI_MODEL_LICENSE_MATRIX.md` → spec **không giả định** license nào; R07 SHALL hoạt động đầy đủ không cần pose model (DEC-116 (đề xuất)). 瘦腰/长腿 của Meitu/美图秀秀 chỉ mô tả như hành vi quan sát; không đọc/chép mã, model, preset.

## 1. Bối cảnh & mục tiêu
Retoucher ảnh viện và photographer pre-wedding/thời trang cần chỉnh nhẹ dáng thân (US-070: thon eo, chân dài) mà **nền không cong** (FR-106: đường thẳng nền ≤ 2 px) và tỉ lệ có giới hạn (FR-107: ≤ 5 % mặc định). Đây là tính năng nhạy cảm về đạo đức (body image) và pháp lý (gắn nhãn ảnh quảng cáo bị chỉnh dáng — 09_BEAUTY §5), nên R07 được thiết kế **bảo thủ**: chỉ 3 slider (eo, hông, chân), mặc định 0, trần tuyệt đối thấp, không bao giờ tự áp, và hiển thị rõ mức đã chỉnh.

R07 dựng **trường dịch chuyển thân** từ một bộ **đường dẫn thân (body guides)** mà người dùng đặt/xác nhận trên viewer (trục thân, đường eo, đường hông, đường mắt cá), biên trái/phải tại mỗi đường lấy từ mask `person` (M05) hoặc kéo tay. Trường được giải bằng **MLS similarity ngược** (dùng lại lõi R05) trên lưới hệ thân, nhân falloff, kiểm Jacobian và gộp với trường mặt/liquify tay của R05 thành **một ánh xạ ngược duy nhất** → một lần resample (DEC-117 (đề xuất)). Không cần inpainting vì ánh xạ ngược luôn lấy mẫu trong ảnh (BLK-012; DEC-119 (đề xuất)).

Người hưởng lợi: retoucher ảnh viện, pre-wedding, thời trang (P1); Legal/PO (tính năng có kiểm soát, có số đo cho cảnh báo); QA (ngưỡng đo được).

## 2. Phạm vi
- **Trong phạm vi:**
  - Lớp `liquify_body` (sidecar `retouch.layers[]`, tối đa 8 lớp/ảnh, mỗi lớp một người): 3 slider số nguyên — `waist` ∈ [−100, 100] (âm = thon), `hips` ∈ [−100, 100], `legs_long` ∈ [0, 100] (FR-106, FR-107) + `protect_lines` (mặc định bật).
  - **Body guides** (`contracts/body-models.md` §1): trục thân (điểm vai-giữa → mắt-cá-giữa), đường eo, đường hông, đường mắt cá; 4 điểm biên eo/hông (tự lấy từ mask `person` M05 hoặc kéo tay); lưu toạ độ chuẩn hóa khung O (DEC-061) — đây là **tham số người dùng nhập**, không phải kết quả model.
  - **Gợi ý guide tự động (Optional):** khi một pose model đã qua `LicenseGate` (M02) có mặt, đề xuất vị trí guide; người dùng **phải xác nhận** (Constitution 7.4); không có model → đặt tay (mặc định v1.1).
  - Mô hình dịch chuyển theo slider, neo (đầu/mặt, bàn chân, trục, ngoài dải ảnh hưởng, khung ảnh), MLS similarity ngược trên lưới hệ thân 65×129, falloff, chống gập (Jacobian), giới hạn ngoài khung (`oob`).
  - Ghép trường: `b = b_faces ∘ b_body ∘ b_manual` (R05 faces → R07 → R05 tay), một pass resample (DEC-117 (đề xuất)).
  - Bảo toàn đường thẳng nền (dùng lại phát hiện + đo + `protect_lines` của R05, mở rộng vùng ảnh hưởng sang thân).
  - Số đo `BodyMetrics` cho R06 (% đổi eo/hông/chân, `disp_max_pct`, độ cong đường nền, `lambda_eff`, `limited`, `oob_px`); hàm `scale_to_caps` cho R06 `limit`.
  - CPU tham chiếu, GPU warp dùng chung kernel R05, tile export không đường nối, preview ≈ export.
- **Ngoài phạm vi (Out of scope):**
  - FR-108 tỉ lệ đầu–thân (W, v2) — không làm; FR-109 "reshape thủ công / lưới warp thân" (W, v2) — **đáp ứng bằng `liquify_manual` của R05** (toàn ảnh), không thêm công cụ mới (DEC-115 (đề xuất)).
  - Tay (`arm_slim`), vai (`shoulder`), đùi/bắp chân (`thigh/calf`) của 05_RETOUCH §6 — để sau (Q3).
  - Phát hiện người/mask `person` (SPEC-M05), mặt/landmark (SPEC-M03), cảnh báo + ngưỡng ngữ cảnh (SPEC-R06), Context Profile UI (SPEC-L04), áp hàng loạt (SPEC-U08 — R07 chỉ quy định bước xác nhận).
  - Inpainting/lấp nền (BLK-012, DEC-064) — R07 không bao giờ tạo vùng thiếu dữ liệu cần lấp.
  - Pose model trong bản phát hành khi chưa có dòng ma trận license + verdict GREEN hoặc YELLOW có `approval` Legal bằng văn bản; nhận dạng người; bảo toàn hoa văn quần áo (Q5); người nằm/ngồi/xoay ngang (trục lệch dọc > 35° → vô hiệu).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-R07-01 | Ubiquitous | Mỗi lớp `liquify_body` SHALL lưu `guides` (toạ độ chuẩn hóa khung O, DEC-061) và 3 tham số số nguyên `waist`, `hips` ∈ [−100, 100], `legs_long` ∈ [0, 100] + `protect_lines` theo `contracts/body.schema.json`; tối đa 8 lớp/ảnh; sidecar SHALL không chứa keypoint pose thô, mask hay trường dịch chuyển. | FR-106, FR-107, DEC-078, DEC-061 |
| REQ-R07-02 | Ubiquitous | Hệ thống SHALL dựng hệ toạ độ thân từ guides: trục `ŷ_b` từ `shoulder_mid` tới `ankle_mid`, `x̂_b` ⟂ `ŷ_b`, đơn vị chiều cao thân `B` = ‖ankle_mid − shoulder_mid‖; độ rộng eo `w_waist`, hông `w_hip` = khoảng cách hai điểm biên tại đường tương ứng; chiều dài chân `ℓ_leg` = toạ độ trục từ đường hông tới đường mắt cá (`body-models.md` §2). | 05_RETOUCH §6, FR-106 |
| REQ-R07-03 | Event | WHEN người dùng đặt hoặc di chuyển đường eo/hông và mask `person` (M05) có sẵn, hệ thống SHALL đề xuất điểm biên trái/phải = giao điểm gần trục nhất của đường vuông góc trục với biên α = 0,5 của mask (`body-models.md` §1.3); người dùng SHALL kéo chỉnh được từng điểm biên; khi mask vắng/hạ cấp, điểm biên SHALL được đặt tay. | REQ-M05-09, FR-106 |
| REQ-R07-04 | Optional | WHERE một pose model đã qua `LicenseGate` (M02) có mặt và người dùng bấm "Gợi ý dáng", hệ thống SHALL đề xuất guides từ keypoint pose (`body-models.md` §1.4) và chỉ ghi chúng vào lớp sau khi người dùng xác nhận; keypoint thô SHALL chỉ nằm trong `AiResultCache` (DEC-033), không ghi sidecar/log. | DEC-116 (đề xuất), Constitution 7.4, 8.3 |
| REQ-R07-05 | Unwanted | IF không có pose model qua gate THEN hệ thống SHALL ẩn "Gợi ý dáng" kèm lý do i18n và mọi chức năng khác của R07 SHALL vẫn hoạt động với guides đặt tay; hệ thống SHALL không tải hay chạy model không có trong `models/models.lock.json`. | DEC-116 (đề xuất), NFR-045 |
| REQ-R07-06 | Ubiquitous | Với t = giá trị/100, mỗi slider SHALL sinh dịch chuyển tuyến tính theo t cho các điểm điều khiển đúng `body-models.md` §3 (eo/hông: điểm mẫu trên biên trong dải Gauss quanh đường, dịch dọc `x̂_b` về/ra trục; chân: điểm giữa đường hông và mắt cá dịch dọc `ŷ_b` tỉ lệ với toạ độ trục, bàn chân tịnh tiến cứng); mọi điểm neo (`body-models.md` §2.3) SHALL có dịch 0. | FR-106, FR-107, 05_RETOUCH §6 |
| REQ-R07-07 | Ubiquitous | Ở t = ±1 (chỉ slider đó), thay đổi đo trên guides sau warp SHALL bằng **trần tuyệt đối** ± 5 % tương đối: eo 6 % `w_waist`, hông 6 % `w_hip`, chân 5 % `ℓ_leg`; không cấu hình, Context Profile hay chế độ nào SHALL vượt các trần này. | Constitution 7.1, DEC-118 (đề xuất), FR-107, 09_BEAUTY §3 |
| REQ-R07-08 | Ubiquitous | Hệ thống SHALL giải ánh xạ ngược bằng MLS similarity (lõi `SPEC-R05/contracts/warp-math.md` §2) trên lưới 65×129 phủ hộp ảnh hưởng của thân (hộp guides giãn 0,25·B ngang, 0,1·B dọc, cắt theo khung), nhân falloff `φ` theo khoảng cách tới biên hộp (`body-warp.md` §2) và = 0 ngoài hộp; trường SHALL tính trong toạ độ chuẩn hóa nên độc lập độ phân giải. | IMP-RET-012, REQ-R05-05 |
| REQ-R07-09 | Unwanted | IF định thức Jacobian của ánh xạ tổng tại nút lưới nào nằm ngoài [0,25; 4] THEN hệ thống SHALL thu nhỏ đồng đều dịch chuyển của lớp thân bằng λ_fold lớn nhất thỏa (tìm nhị phân 10 bước), ghi `limited ∋ fold`, giữ nguyên giá trị slider đã lưu và hiển thị giải thích. | FR-106, REQ-R05-07 |
| REQ-R07-10 | Unwanted | IF ánh xạ ngược `b(v)` của pixel nào trong khung ảnh rơi ra ngoài ảnh nguồn (> 0,5 px) THEN hệ thống SHALL thu nhỏ dịch chuyển lớp thân bằng λ_oob lớn nhất để `oob_px` = 0 và ghi `limited ∋ frame`; hệ thống SHALL không lấp vùng thiếu bằng inpainting hay kéo giãn biên. | DEC-119 (đề xuất), BLK-012, DEC-064 |
| REQ-R07-11 | Ubiquitous | Ánh xạ tổng N15 SHALL là `b = b_faces ∘ b_body ∘ b_manual` (thứ tự tác dụng: slider mặt R05 → thân R07 → liquify tay R05), resample đúng một lần bằng kernel warp R05; lớp R07 SHALL nằm giữa `liquify_face` và `liquify_manual` trong thứ tự cố định của N15. | DEC-117 (đề xuất), DEC-074, REQ-R05-18 |
| REQ-R07-12 | Ubiquitous | Mọi điểm điều khiển nằm trong elip ảnh hưởng của một mặt (R05) hoặc trong hộp đầu (từ guides) SHALL là neo cứng của trường thân (đầu chỉ được tịnh tiến theo `legs_long`, không co giãn), để R07 không làm đổi hình dạng mặt. | Constitution 7.4, REQ-R05-08 |
| REQ-R07-13 | Ubiquitous | Hệ thống SHALL phát hiện đoạn thẳng nền trong vùng ảnh hưởng của trường thân và đo độ cong sau warp theo đúng thuật toán REQ-R05-12/REQ-R05-13 (loại pixel mask `person`); `line_bend_max_px` và `line_bend_count` SHALL vào `BodyMetrics`. | FR-106, G-08, REQ-R05-12 |
| REQ-R07-14 | Optional | WHERE `protect_lines` bật (mặc định), hệ thống SHALL áp hệ số suy giảm `1 − ω` của REQ-R05-14 với bán kính 0,04·B trước kiểm Jacobian; với `waist` = −100, `hips` = −100 trên bộ SYN-BODY-LINES, độ cong mọi đoạn đã phát hiện SHALL ≤ 2 px (FR-106) và mục tiêu ≤ 1 px. | FR-106, US-070, REQ-R05-14 |
| REQ-R07-15 | Event | WHEN tham số thân đổi hoặc `ret_get_metrics` được gọi, hệ thống SHALL trả `BodyMetrics` mỗi lớp (`body-models.md` §4): `waist_pct`, `hips_pct`, `legs_pct`, `disp_max_pct` (max ‖d‖/B), `line_bend_max_px`, `line_bend_count`, `lambda_eff`, `limited`, `oob_px`; R07 SHALL không tự hiển thị cảnh báo (thuộc R06). | FR-107, BR-014 |
| REQ-R07-16 | Ubiquitous | Hệ thống SHALL cung cấp `scale_to_caps(layer, caps) → λ` dạng đóng (dịch chuyển tuyến tính theo λ) trả λ ∈ [0, 1] lớn nhất để mọi số đo ≤ trần cho trước (dùng bởi R06 `limit` với `liquify_max_pct.body` của ngữ cảnh); áp λ SHALL nhân tham số và làm tròn về 0. | BR-008, BR-014, REQ-R05-10 |
| REQ-R07-17 | Unwanted | IF `ret_apply_auto` được gọi THEN hệ thống SHALL không tạo/sửa lớp `liquify_body`; IF lớp thân đến từ preset (L01) hoặc đồng bộ sang ảnh khác (U08) THEN hệ thống SHALL không sao chép guides (guides gắn ảnh) và SHALL yêu cầu người dùng đặt/xác nhận guides trên từng ảnh đích trước khi áp tham số. | Constitution 7.4, BR-009 |
| REQ-R07-18 | Unwanted | IF trục thân lệch phương dọc ảnh > 35°, `B` < 0,25·cạnh ngắn ảnh, hoặc guides không hợp lệ (đường eo không nằm giữa vai và hông, hông không nằm giữa eo và mắt cá) THEN slider của lớp SHALL bị vô hiệu kèm lý do i18n; lớp SHALL giữ nguyên trong sidecar. | 05_RETOUCH §6, Constitution 12 |
| REQ-R07-19 | Ubiquitous | Hệ thống SHALL có hiện thực CPU tham chiếu (f64 MLS); trường GPU SHALL khớp CPU ≤ 0,02 px; tham số 0 SHALL cho đầu ra bit-identical với khi không có lớp R07; cùng guides + tham số SHALL cho bit-identical giữa hai lần chạy cùng thiết bị. | Constitution 4.2, NFR-034 |
| REQ-R07-20 | Ubiquitous | Export theo tile SHALL dùng halo ⌈max‖u‖⌉ + 3 px của trường tổng và cho ΔE00 max ≤ 0,1 tại biên tile so với full-frame; preview dừng vs export cùng kích thước SHALL ΔE00 p95 ≤ 1,0, SSIM ≥ 0,98. | NFR-039, DEC-045 |
| REQ-R07-21 | State | WHILE người dùng kéo slider thân, giải MLS lưới thân SHALL ≤ 4 ms CPU Tier B mỗi lớp và frame tổng p95 ≤ 16/33/60 ms (Tier A/B/C); R07 SHALL không thêm pass resample riêng. | NFR-004, DEC-023 |
| REQ-R07-22 | Ubiquitous | Hệ thống SHALL kiểm thử công bằng trên bộ eval đa dạng vóc dáng (BMI ước lượng 3 nhóm, giới, trang phục ôm/rộng) và tông da Monk (4 nhóm): ở cùng tham số, chênh % đổi eo/hông/chân đạt được và tỉ lệ `limited` giữa các nhóm SHALL ≤ 5 điểm % (gate, DEC-031) / ≤ 3 (mục tiêu). | DEC-031, Constitution 7.4, RISK-006 |
| REQ-R07-23 | Ubiquitous | Mọi control R07 SHALL có key i18n 4 trường (DEC-007) dưới `retouch.body.*`, tooltip ngắn ≤ 80 ký tự (DEC-010), điều khiển bàn phím (kể cả di chuyển guide), aria-label; văn bản SHALL trung tính, không mô tả vóc dáng nào là "chuẩn", "béo" hay "xấu"; trạng thái "đã giới hạn" hiển thị bằng chữ + biểu tượng. | Constitution 5–6, 11, NFR-051, NFR-054, NFR-056, NFR-057 |
| REQ-R07-24 | Ubiquitous | Guides SHALL chỉ là toạ độ hình học do người dùng xác nhận; keypoint pose, mask, trường dịch SHALL chỉ tồn tại trong bộ nhớ/cache AI cục bộ; log chỉ chứa số lượng/thời gian; không gửi mạng/telemetry/crash. | Constitution 1.3–1.4, NFR-046, RISK-013 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-R07-01** (REQ-R07-01, REQ-R07-24)
  - Given lớp `liquify_body` lưu và đọc lại, When validate schema + quét sidecar/log sau 100 lần kéo slider, Then chỉ có guides + 3 số nguyên + `protect_lines` (ngoài khoảng/lớp thứ 9 → `E_INVALID_ARG`, không ghi), không có keypoint/mask/trường; log không chứa toạ độ; 0 byte mạng.
  - Kiểm chứng: TC-UNIT-BODY-001, TC-INT-BODY-001
- **AC-R07-02** (REQ-R07-02, REQ-R07-03)
  - Given SYN-BODY (hình người tổng hợp có mask chuẩn, trục xoay 0°/15°/−30°), When đặt guides và để hệ thống lấy biên, Then điểm biên lệch ≤ 1 px analysis so với tham chiếu, `w_waist`/`w_hip`/`ℓ_leg` sai ≤ 0,5 %; Given mask hạ cấp, Then điểm biên ở chế độ đặt tay và vẫn chỉnh được bằng chuột/bàn phím.
  - Kiểm chứng: TC-UNIT-BODY-002, TC-E2E-BODY-001
- **AC-R07-03** (REQ-R07-04, REQ-R07-05)
  - Given không có pose model trong lock, When mở panel Dáng thân, Then nút "Gợi ý dáng" ẩn với lý do i18n, đặt guides tay + 3 slider hoạt động đủ; Given pose model mock đã qua gate, When bấm "Gợi ý dáng", Then guides đề xuất hiển thị ở trạng thái chờ, Hủy → sidecar không đổi, Xác nhận → chỉ guides (không keypoint thô) được ghi.
  - Kiểm chứng: TC-INT-BODY-002, TC-E2E-BODY-002
- **AC-R07-04** (REQ-R07-06, REQ-R07-07)
  - Given 40 hình SYN-BODY + G-BODY (ảnh có release), When từng slider ở biên riêng lẻ, Then % đổi đo trên guides sau warp = trần (eo 6 %, hông 6 %, chân 5 %) ± 5 % tương đối (median), không ảnh nào vượt trần + 10 % tương đối; dịch tuyến tính theo t (sai ≤ 1e-6·B); điểm neo dịch ≤ 1e-6·B.
  - Kiểm chứng: TC-UNIT-BODY-003, TC-GOLD-BODY-001
- **AC-R07-05** (REQ-R07-08, REQ-R07-09, REQ-R07-12)
  - Given mọi tham số 0, When tính trường, Then u ≡ 0; Given tổ hợp cực đoan (waist −100 + hips −100 + legs 100 + liquify tay Pucker mạnh cạnh eo), Then det J ∈ [0,25; 4] tại mọi nút, `limited ∋ fold` khi λ_fold < 1, slider lưu không đổi; ảnh lưới không gập; landmark mặt (M03) trong elip mặt sau warp chỉ khác bản gốc một phép tịnh tiến (sai ≤ 0,3 px sau trừ tịnh tiến); cùng cảnh 24MP và 61MP lệch % đổi ≤ 0,2 điểm %.
  - Kiểm chứng: TC-UNIT-BODY-004, TC-UNIT-BODY-005, TC-E2E-BODY-003
- **AC-R07-06** (REQ-R07-10)
  - Given người đứng sát mép trái (biên eo cách mép 0,01·cạnh ngắn) và waist −100, When tính trường, Then `oob_px` = 0 sau giới hạn, `limited ∋ frame` khi λ_oob < 1, không pixel đầu ra nào lấy mẫu ngoài ảnh nguồn > 0,5 px, không có bước lấp/inpainting nào được gọi.
  - Kiểm chứng: TC-UNIT-BODY-006
- **AC-R07-07** (REQ-R07-11, REQ-R07-19)
  - Given ảnh có 1 mặt (`liquify_face` eye 30), 1 lớp thân (waist −50) và `liquify_manual`, When render, Then chỉ có 1 pass resample (đếm dispatch), kết quả = ánh xạ ghép CPU tham chiếu (trường ≤ 0,02 px, ΔE00 mean ≤ 0,3, p95 ≤ 1,0, SSIM ≥ 0,99 so golden); tham số thân 0 ⇒ bit-identical với ảnh không có lớp thân; hai lần chạy bit-identical.
  - Kiểm chứng: TC-GOLD-BODY-002, TC-UNIT-BODY-007
- **AC-R07-08** (REQ-R07-13, REQ-R07-14)
  - Given SYN-BODY-LINES (khung cửa dọc cách biên eo 0,02·B, 0,1·B, 0,3·B; sàn gạch ngang sau chân) với waist −100, hips −100, legs 100, When `protect_lines` tắt, Then `line_bend_max_px` > 2 được đếm; When bật, Then mọi đoạn ≤ 2 px (gate FR-106), báo cáo so mục tiêu 1 px; % đổi eo giảm ≤ 25 % tương đối; G-BODY nhóm "kiến trúc nền" (≥ 10 ảnh): recall phát hiện đoạn dài ≥ 0,9.
  - Kiểm chứng: TC-UNIT-BODY-008, TC-GOLD-BODY-003
- **AC-R07-09** (REQ-R07-15, REQ-R07-16)
  - Given R06 mock và trần ngữ cảnh {body: 3 %}, When `scale_to_caps` với waist −100, legs 80, Then sau áp λ mọi số đo ≤ 3 % (sai ≤ 0,05 điểm %), λ + 0,01 vi phạm, tham số làm tròn về 0; `BodyMetrics` đủ trường §4.
  - Kiểm chứng: TC-UNIT-BODY-009, TC-INT-BODY-003
- **AC-R07-10** (REQ-R07-17)
  - Given ảnh có lớp thân, When `ret_apply_auto{level:3}`, Then không có lớp thân mới/đổi; When áp preset chứa nhóm Retouch có `liquify_body` hoặc sync sang 5 ảnh, Then không guide nào được chép, mỗi ảnh đích hiện yêu cầu đặt/xác nhận guides, Hủy → không ghi gì.
  - Kiểm chứng: TC-INT-BODY-004, TC-E2E-BODY-004
- **AC-R07-11** (REQ-R07-18)
  - Given người nằm ngang (trục 80°), người quá nhỏ (B = 0,2·cạnh ngắn) và guides sai thứ tự, When mở panel, Then slider vô hiệu với lý do i18n tương ứng; lớp còn nguyên sau lưu.
  - Kiểm chứng: TC-INT-BODY-005
- **AC-R07-12** (REQ-R07-20)
  - Given 61MP 1 người toàn thân và ảnh cưới 4 lớp thân, When export tile 1024² vs full-frame, Then ΔE00 max ≤ 0,1 tại biên tile; preview dừng vs export cùng kích thước ΔE00 p95 ≤ 1,0, SSIM ≥ 0,98.
  - Kiểm chứng: TC-INT-BODY-006, TC-GOLD-BODY-004
- **AC-R07-13** (REQ-R07-21)
  - Given 24MP 1 lớp và 61MP 4 lớp + 2 mặt R05, máy Tier A/B/C, When kéo `waist` 100 lần, Then giải MLS ≤ 4 ms/lớp CPU Tier B, frame p95 ≤ 16/33/60 ms, số pass resample N15 không đổi so với khi chỉ có R05.
  - Kiểm chứng: TC-PERF-BODY-001
- **AC-R07-14** (REQ-R07-22)
  - Given bộ eval phân nhóm (n ≥ 30 người/nhóm; thiếu → "không đủ dữ liệu", không tính đạt), When áp waist −50, hips −30, legs 50, Then chênh % đổi và tỉ lệ `limited` giữa nhóm vóc dáng/giới/trang phục/Monk ≤ 5 điểm % với CI95 bootstrap; BAP trục "tự nhiên" không nhóm nào thấp hơn trung bình > 0,5.
  - Kiểm chứng: TC-GOLD-BODY-005, TC-E2E-BODY-005
- **AC-R07-15** (REQ-R07-23)
  - Given locale vi/en, When CI i18n + tooltip lint + rà soát nội dung (Content + Trend Curator), Then mọi control R07 có 4 trường, tooltip ≤ 80 ký tự, không từ ngữ đánh giá vóc dáng (danh sách cấm trong guide nội dung); Tab/phím mũi tên di chuyển guide 1 px (Shift 10 px); NVDA đọc trạng thái "đã giới hạn".
  - Kiểm chứng: TC-E2E-BODY-006

## 5. Ngân sách phi chức năng
Đề xuất — chốt sau spike T-R07-02 (Q7). Ảnh 24MP, 1 người toàn thân `B` ≈ 3000 px gốc, p95.
| Chỉ số | Tier A | Tier B | Tier C | CPU (Tier B) | TC |
|---|---|---|---|---|---|
| Giải MLS lưới 65×129 (≈ 200 điểm điều khiển) mỗi lớp | — | — | — | ≤ 4 ms | TC-PERF-BODY-001 |
| Lấy biên từ mask `person` (2 đường) | — | — | — | ≤ 2 ms | TC-PERF-BODY-001 |
| Pass warp preview (chung R05, không pass thêm) | ≤ 2 ms | ≤ 4 ms | ≤ 10 ms | ≤ 40 ms | TC-PERF-BODY-001 |
| Export 24MP phần N15 warp (Lanczos2, tile) | ≤ 0,05 s | ≤ 0,12 s | ≤ 0,3 s | ≤ 0,8 s | TC-PERF-BODY-001 |
| Số đo + `scale_to_caps` mỗi lớp | — | — | — | ≤ 1 ms | TC-PERF-BODY-001 |
- **VRAM:** lưới 65×129×2 f32 mỗi lớp (≈ 67 KB); tổng R05+R07 ≤ 64 MB @61MP (NFR-018). **RAM CPU:** thêm ≤ 20 MB (NFR-016).
- **Chất lượng:** golden ΔE00 mean ≤ 0,3 · p95 ≤ 1,0 · SSIM ≥ 0,99; CPU vs GPU ≤ 0,02 px; tile vs full ≤ 0,1.
- **Thẩm mỹ/pháp lý:** trần tuyệt đối 6/6/5 %; đường nền ≤ 2 px (gate) / 1 px (mục tiêu); bias ≤ 5 điểm %.

## 6. UX, i18n, tooltip, hướng dẫn
### 6.1 Luồng
1. Panel **Dáng thân** (Chế độ Chuyên sâu; ẩn ở One-click/Cơ bản — Q4) → "Thêm người" → viewer vào chế độ đặt guide: kéo trục (vai-giữa → mắt-cá-giữa), rồi đường eo, đường hông (mặc định đặt ở 0,38·B và 0,52·B từ vai — chỉ là vị trí khởi đầu, người dùng chỉnh); biên tự bám mask nếu có.
2. Kéo slider `waist`/`hips`/`legs_long`; vạch trần ngữ cảnh trên thanh (mềm với kéo tay, cứng với nguồn tự động — giống R05 §6.1); trần tuyệt đối = đầu thanh.
3. Trạng thái "Đã giới hạn để tránh gập / giữ trong khung" + giá trị hiệu lực khi λ < 1.
- Mặc định mọi slider = 0; "Đặt lại" từng slider / cả lớp; xóa lớp. Không có nút "tự động thon".
### 6.2 i18n & tooltip (key mới, DEC-007)
`retouch.body.add_person`, `retouch.body.waist`, `retouch.body.hips`, `retouch.body.legs_long`, `retouch.body.protect_lines`, `retouch.body.guides_edit`, `retouch.body.guide_axis`, `retouch.body.guide_waist`, `retouch.body.guide_hip`, `retouch.body.guide_ankle`, `retouch.body.suggest_pose`, `retouch.body.reset_layer`, `retouch.body.limited_fold`, `retouch.body.limited_frame`, `retouch.body.confirm_guides`; thông báo `retouch.body.info_axis_tilted`, `retouch.body.info_too_small`, `retouch.body.info_guides_invalid`, `retouch.body.info_no_pose_model`. Sổ hướng dẫn: `07-tao-dang-khuon-mat-va-co-the#dang-than` (vì sao có trần, đường nền, ghi chú ảnh quảng cáo — 09_BEAUTY §5).
### 6.3 Rào chắn thẩm mỹ, đạo đức & A11y
- Không tự động; không preset/sync mang guides; xác nhận từng ảnh (Constitution 7.4). Văn bản trung tính, không gợi ý "thon = đẹp"; tooltip nêu trần và lời khuyên "chỉnh nhẹ".
- Ngữ cảnh có `liquify_max_pct.body` = 0 (corporate, newborn, elderly…): slider vẫn cho kéo tay nhưng R06 cảnh báo; ngữ cảnh quảng cáo/thời trang → G-09 nhắc gắn nhãn (R06; mở rộng điều kiện sang số đo thân — CHG R06 (đề xuất)).
- A11y: guide là phần tử focus được, di chuyển bằng phím; slider ←/→ 1, Shift 10; overlay guide có nhãn chữ, không chỉ màu.

## 7. Dữ liệu & hợp đồng
- `contracts/body-models.md` — guides, hệ thân, lấy biên từ mask, gợi ý từ pose (tùy chọn), mô hình dịch 3 slider, neo, số đo `BodyMetrics`, trần.
- `contracts/body-warp.md` — hộp ảnh hưởng, falloff, ghép với R05, Jacobian, λ_oob, đường thẳng nền, CPU/GPU.
- `contracts/body_types.rs` — `LiquifyBodyParams`, `BodyGuides`, `BodyMetrics`, `BodyLimited`, `body_caps`, `scale_to_caps`.
- `contracts/body.schema.json` — schema lớp `liquify_body`.
- IPC: `ret_layer_upsert` (type `liquify_body`), `ret_get_metrics.bodies[]`, `ret_body_suggest_guides` (đề xuất — chỉ khi có pose model), xác nhận preset/sync (U08). Sidecar: lớp mới cần mở rộng enum `type` của `retouch.layers` qua CHG P13 (đề xuất) cùng họ CHG-006.

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** R05 (lõi MLS, kernel warp, đường thẳng nền, `liquify_manual`, `scale_to_caps` mẫu), M05 (`person` mask, hạ cấp), M03 (elip mặt để neo), M02 (`LicenseGate` cho pose model tùy chọn), P10 (`GeomMap`), P11 (tile/halo), P13 (lớp mới), P02 (N15), R06 (trần ngữ cảnh `body`, G-08/G-09, rule thân mới (đề xuất)).
- **Rủi ro:**
  1. **License pose model (Constitution 8.3):** MediaPipe Pose Landmarker / RTMPose chưa có dòng trong ma trận license, verdict chưa xác định → R07 thiết kế không phụ thuộc model (DEC-116 (đề xuất)); thêm model chỉ qua M02 + Legal.
  2. **Không có inpainting sạch (BLK-012):** mọi trường phải giữ lấy mẫu trong ảnh (REQ-R07-10) → hiệu lực giảm khi người sát mép khung (chấp nhận, có hiển thị).
  3. **FTO (RISK-018):** MLS (Schaefer 2006) và warp thân dựa skeleton/pose có thể vướng bằng sáng chế của ứng dụng làm đẹp → bổ sung vào phạm vi rà soát FTO (Q6), giữ trait `WarpField` để thay TPS.
  4. **Đạo đức/pháp lý (RISK-006, RISK-007):** body image, gắn nhãn ảnh quảng cáo (Na Uy/Pháp; VN chưa rà soát) → trần thấp, không tự động, G-09; Legal rà soát VN (Q2).
  5. Hoa văn quần áo/sọc bị cong theo eo (05_RETOUCH §6 "anchor quanh quần áo họa tiết") — chưa có phát hiện, ghi nhận (Q5).
  6. Thiếu bộ ảnh toàn thân có release, đa vóc dáng (BLK-002) → golden/bias chặn tới khi có buổi chụp riêng.
  7. Đặt guides tay tốn thao tác → UX có thể thấp hơn kỳ vọng "một chạm"; bù bằng mặc định vị trí + bám mask.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q1 — **Release & ưu tiên:** spec map R07 = Could/v1.1, SRS FR-106/107 = C/v2, FR-108/109 = W/v2. Đề xuất DEC-115 (đề xuất): R07 nhắm v1.1, phủ FR-106/107; FR-108 giữ v2; FR-109 đáp ứng bằng `liquify_manual` R05. Cần PO chốt và sửa SRS (Q-16 (đề xuất)). — PO — trước Review
- [ ] Q2 — Legal rà soát quy định VN/KR/JP/CN về gắn nhãn ảnh chỉnh dáng (09_BEAUTY §5 mới có Na Uy/Pháp); có cần ghi XMP "retouched" mặc định khi `liquify_body` ≠ 0? — Legal + PO — trước Review
- [ ] Q3 — Thêm `arm_slim`, `shoulder`, `thigh/calf` (05_RETOUCH §6) vào v1.1 hay sau? Spec giữ 3 slider. — PO + Trend Curator — trước Review
- [ ] Q4 — Panel Dáng thân chỉ ở chế độ Chuyên sâu? Có tắt hẳn ở ngữ cảnh kỷ yếu (có thể có người chưa thành niên) thay vì chỉ cảnh báo? — PO + UX + Legal — trước Review
- [ ] Q5 — Bảo toàn hoa văn/sọc quần áo: cần phát hiện riêng hay chấp nhận ở v1.1? — Imaging Lead + Trend Curator — S-v1.1
- [ ] Q6 — Thêm "warp thân theo skeleton/pose" và MLS vào phạm vi FTO RISK-018 (như DEC-067). — Legal — trước Beta v1.1
- [ ] Q7 — Ngân sách §5, lưới 65×129, bề rộng dải Gauss eo/hông là đề xuất; chốt sau spike T-R07-02. — Tech Lead + Imaging — S-v1.1
- [ ] Q8 — Pose model ứng viên (MediaPipe Pose Landmarker, RTMPose…): AI Lead + Legal thêm dòng vào ma trận license (code/weights/dataset) trước khi bật REQ-R07-04; nếu không có GREEN, v1.1 chỉ có guides tay. — AI Lead + Legal — S-v1.1
- [ ] Q9 — Trần thân tuyệt đối: 05_RETOUCH "cap ±6 %", FR-107 "≤ 5 % mặc định", R06 `context-defaults.md` cho `body` tới 10. Đề xuất DEC-118 (đề xuất): eo/hông 6 %, chân 5 %, R06 giới hạn `body` ∈ 0..6 (CHG R06 (đề xuất)). — PO + Trend Curator — trước Review
- [ ] Q10 — Thứ tự trong N15: DEC-074 cố định R05 là lớp cuối; R07 cần chen giữa `liquify_face` và `liquify_manual` (DEC-117 (đề xuất)) — cần CHG cho R05/P02 khi các spec đó Approved. — Tech Lead — trước Review
