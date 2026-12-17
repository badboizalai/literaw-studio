---
id: SPEC-R05
title: "Liquify theo khuôn mặt: mô hình dịch chuyển từ 478 landmark (mắt to, khoảng cách mắt, thon mặt, V-line, cằm, mũi, miệng, nâng khóe miệng) → MLS similarity ngược trên lưới thưa + falloff mượt, chống gập, bảo toàn đường thẳng nền, liquify tay; trần tuyệt đối + trần theo level/ngữ cảnh, giữ nét nhận diện, tham số theo face_ref, số đo cho R06"
status: Draft            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
owner: AI/Retouch Engineer (A/R) · Imaging Lead (C — warp, nội suy, resample) · Trend Curator + UX (C — trần, mặc định, BAP) · QA (C — displacement %, line-bend, bias Monk) · Legal (C — FTO MLS, dữ liệu sinh trắc)
refs:
  fr: [FR-102, FR-103, FR-104, FR-105, FR-128, FR-129]
  us: [US-067, US-068, US-069, US-066]
  nfr: [NFR-004, NFR-012, NFR-016, NFR-018, NFR-034, NFR-039, NFR-046, NFR-051, NFR-054, NFR-056, NFR-064]
  br: [BR-008, BR-009, BR-012, BR-014, BR-015, BR-017]
  imp: [IMP-RET-008, IMP-RET-009, IMP-RET-010, IMP-RET-013]
  adr: []
  dec: [DEC-007, DEC-010, DEC-011, DEC-031, DEC-033, DEC-034, DEC-040, DEC-045, DEC-061, DEC-062, DEC-072, DEC-074, DEC-078]
  risk: [RISK-006, RISK-007, RISK-013, RISK-018]
  blk: [BLK-002]
  depends: [SPEC-M03, SPEC-M04, SPEC-M05, SPEC-P02, SPEC-P10, SPEC-P11, SPEC-P13, SPEC-M01, SPEC-F05]
  consumers: [SPEC-R06, SPEC-L01, SPEC-L04, SPEC-U08]
---
# SPEC-R05 — Liquify theo khuôn mặt (landmark → MLS)

> Thuật ngữ: Concept Clarity §2 (**Retouch**, **Guardrail**, **Context Profile**, **Retouch level 0–3**), §4.1 trục B (*Liquify displacement %*, độ cong đường thẳng nền) và D (*tổng displacement landmark ≤ ngưỡng*, *face-embedding similarity (đề xuất)*), §4.2 cột "Liquify mặt tối đa" 0/2/4/5 %, §4.3 BAP. Hiến chương 4.2 (CPU tham chiếu), 7.1 (giới hạn trên cho liquify/đổi dáng), 7.3, **7.4 (không thay đổi khuôn mặt tự động khi chưa xác nhận)**, 9, 10, 12. Quyết định: **DEC-074** (R05 luôn là lớp cuối N15), **DEC-034** (CHG-002 `face_ref`), DEC-078 (tham số số nguyên), DEC-033 (kết quả AI — landmark — cache), DEC-062 (lưu nét brush — tham chiếu cho grid liquify tay), DEC-040/RISK-018 (FTO). Định nghĩa toán: `contracts/warp-math.md`; mô hình slider và số đo bộ phận: `contracts/liquify-models.md`. Nguồn: `05_RETOUCH_ENGINE.md` §5, §7, §8; `09_BEAUTY_STANDARDS_CONTEXT.md` §3 (tỉ lệ, giới hạn liquify xanh/vàng/đỏ), §5, §8 (G-03, G-04, G-08, G-09); `context_profiles.json` (`liquify_max_pct`, `eye_enlarge_thresholds_pct`); `08_TREND_CHINA.md` §3 (三庭五眼 chỉ tham chiếu; "liquify bẻ nền cong"); `SPEC-M03/contracts/landmark-regions.md`; `04_TOOLTIP_CONTENT_CATALOG.md` §12.
>
> **Clean-room:** biến dạng *Moving Least Squares* similarity/rigid theo bài báo công khai Schaefer, McPhail & Warren, SIGGRAPH 2006; Procrustes tổng quát (Gower 1975); Canny (1986) + Hough xác suất (Matas, Galambos & Kittler 2000) cho đoạn thẳng — **không** dùng mã tham chiếu LSD (AGPL); nội suy B-spline lập phương, Lanczos. Face-Aware Liquify (Adobe), 瘦脸/大眼 của Meitu/PixCake chỉ được mô tả như hành vi quan sát (biên độ nhỏ); không đọc/chép mã, model hay preset.

## 1. Bối cảnh & mục tiêu
Retoucher ảnh viện chỉnh nhẹ hình dạng bằng slider dựa landmark (US-067: thon mặt, mắt, cằm, mũi) và sửa chi tiết bằng liquify tay (US-068); photographer cưới cần **cảnh báo trước khi méo** (US-069, FR-105) vì khách phản ánh khi "không còn là mình" hoặc khung cửa nền bị cong. R05 dựng **trường dịch chuyển** mỗi mặt: mỗi slider sinh vector dịch cho một tập landmark có tên (đơn vị theo `face_w`/`face_h`/`IOD`), mọi landmark không được slider nào chọn làm **neo** (dịch 0), rồi giải **MLS similarity ngược** trên lưới thưa trong hệ toạ độ mặt, nhân falloff mượt và nội suy B-spline lên full-res. Kết quả độc lập độ phân giải, xác định, không gập, giữ đường thẳng nền. Ba lớp giới hạn: **trần tuyệt đối** (mức slider ±100, không mở khóa), **trần theo level/ngữ cảnh** (cứng với mọi nguồn tự động: preset, đồng bộ, "Về mức tự nhiên"; với kéo tay là điểm cảnh báo của R06) và **bộ giữ nhận diện** hình học (Procrustes landmark) giới hạn hiệu lực có giải thích. R05 không bao giờ tự tạo liquify (Constitution 7.4).

## 2. Phạm vi
- **Trong phạm vi:**
  - Lớp `liquify_face` (mỗi mặt, `face_ref`): 9 slider — `eye_size`, `eye_distance`, `face_width`, `jaw_vline`, `chin`, `nose_width`, `nose_length`, `mouth_size`, `smile` (FR-102, catalog §12).
  - Mô hình dịch chuyển theo landmark (`liquify-models.md`), MLS similarity ngược trên lưới 65×65 hệ mặt, falloff elip, neo tự động, chống gập (Jacobian), B-spline, resample Lanczos2/bilinear có chống ringing.
  - Phát hiện đoạn thẳng nền ngoài người + đo độ cong sau warp (G-08) + tùy chọn `protect_lines` (mặc định bật) giảm trường gần đường thẳng.
  - Liquify tay `liquify_manual` (ảnh, không theo mặt): Push / Pucker / Bloat / Reconstruct trên lưới 1/8 (FR-103, US-068).
  - Overlay landmark chỉ xem (FR-104).
  - Số đo `LiquifyMetrics` mỗi mặt (% đổi bộ phận, displacement %, độ trôi nhận diện, bất đối xứng, độ cong đường nền, hệ số hiệu lực) cho R06 (G-03, G-04, G-07, G-08, G-09, G-13 (đề xuất)).
  - Trần tuyệt đối; hàm giới hạn theo trần (λ đóng) dùng bởi R06 `limit` và "Về mức tự nhiên".
  - Đa mặt, tile export không đường nối, preview ≈ export, CPU tham chiếu.
- **Ngoài phạm vi (Out of scope):**
  - Phát hiện mặt/landmark (SPEC-M03), mask người (SPEC-M04/M05 — chỉ dùng để loại người khỏi phát hiện đường thẳng).
  - Hiển thị cảnh báo, ngưỡng theo ngữ cảnh, auto-limit (SPEC-R06); Context Profile UI (SPEC-L04); áp liquify khi sync/batch giữa các ảnh (SPEC-U08 — R05 chỉ quy định bước xác nhận).
  - Body reshape (SPEC-R07, FR-106–109); trán/đường chân tóc `forehead` (không có landmark chân tóc — Q3); kéo điểm landmark tự do (phần "điểm kéo chỉnh được" của FR-104 — Q4); đối xứng tự động; lưới 三庭五眼.
  - Re-sharpen sau warp (05_RETOUCH §5.3) — giao cho sharpen đầu ra N19 (SPEC-P12).
  - Nhận dạng danh tính; lưu embedding (BR-017, REQ-M03-11).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-R05-01 | Ubiquitous | Mỗi lớp `liquify_face` SHALL gắn đúng một mặt qua `face_ref` (CHG-002) và lưu 9 tham số số nguyên ∈ [−100, 100] (`smile` ∈ [0, 100]) theo `contracts/liquify.schema.json`; sidecar SHALL không chứa landmark, toạ độ mặt hay trường dịch chuyển của slider (chỉ tham số). | DEC-034, DEC-078, REQ-M03-11, FR-102 |
| REQ-R05-02 | Ubiquitous | Hệ thống SHALL dựng hệ toạ độ mặt: gốc `c` = trọng tâm `face_oval`, trục `x̂` từ tâm mống mắt phải sang trái của chủ thể, `ŷ` ⟂ `x̂` hướng về cằm, đơn vị `W` = `face_w`, `H` = `face_h`, `I` = `IOD` (SPEC-M03 REQ-M03-07), và chuyển landmark từ analysis space sang không gian pixel của N15 qua `GeomMap` nghịch của SPEC-P10. | REQ-M03-07, 05_RETOUCH §5.1 |
| REQ-R05-03 | Ubiquitous | Với tham số t = giá trị/100, mỗi slider SHALL sinh dịch chuyển `d_i(t)` tuyến tính theo t cho tập landmark có tên đúng như `liquify-models.md` §3; tổng dịch `d_i = Σ_k d_i^k`; mọi landmark điều khiển (`liquify-models.md` §2) không bị slider nào chọn SHALL là neo `d_i = 0`, cùng 24 điểm neo trên elip ảnh hưởng. | FR-102, 05_RETOUCH §5.1 |
| REQ-R05-04 | Ubiquitous | Ở t = ±1, thay đổi bộ phận (đo trên landmark sau warp, chỉ slider đó) SHALL bằng **trần tuyệt đối** ±5 % dung sai tương đối: mắt 15 %, khoảng cách mắt 6 % IOD, độ rộng mặt 10 %, hàm V-line 10 %, cằm 9 %, độ rộng mũi 12 %, độ dài mũi 6 %, miệng 10 %, nâng khóe 4 % độ rộng miệng; không cấu hình hay mở khóa nào SHALL vượt các trần này. | Constitution 7.1, 09_BEAUTY §3.2, 05_RETOUCH §7 |
| REQ-R05-05 | Ubiquitous | Hệ thống SHALL tính ánh xạ **ngược** `b(v)` (điểm đích → điểm nguồn) bằng MLS similarity với cặp điều khiển (q_i = p_i + d_i → p_i), trọng số `w_i = 1/(‖q_i − v‖² + ε)`, ε = (0,002·W)², theo `warp-math.md` §2, tại các nút lưới 65×65 phủ hộp elip ảnh hưởng của mặt (bán trục 1,1·W theo x̂, 0,9·H theo ŷ); trường `u = b(v) − v` SHALL được nhân falloff `φ(r) = 1 − smoothstep(0,75; 1,0; r)` (r = bán kính elip chuẩn hóa) và = 0 ngoài elip. | 05_RETOUCH §5.2, IMP-RET-008 |
| REQ-R05-06 | Ubiquitous | Trường trên lưới SHALL được nội suy lên mọi pixel bằng B-spline lập phương (C²); ảnh SHALL được lấy mẫu tại `b(v)` bằng Lanczos2 có kẹp chống ringing vào [min, max] 4 mẫu gần nhất (render dừng và export) hoặc song tuyến (trong lúc kéo); trường SHALL tính trong toạ độ chuẩn hóa theo mặt nên độc lập độ phân giải. | 05_RETOUCH §5.2–5.3, FR-102 |
| REQ-R05-07 | Unwanted | IF định thức Jacobian của `b` tại bất kỳ nút lưới nào nằm ngoài [0,25; 4] (gập hoặc giãn cực đoan) THEN hệ thống SHALL thu nhỏ đồng đều mọi dịch chuyển của mặt đó bằng hệ số λ_fold lớn nhất thỏa điều kiện (tìm nhị phân 10 bước), ghi `limited ∋ fold` vào số đo, giữ nguyên giá trị slider đã lưu và hiển thị giải thích. | FR-102 "không để lại đường gấp", US-067 |
| REQ-R05-08 | Ubiquitous | Hệ thống SHALL tính **độ trôi nhận diện** `id_drift` = RMS sai khác 478 landmark trước/sau warp sau căn chỉnh Procrustes similarity, chia IOD (`warp-math.md` §5); IF `id_drift` > 0,05 (trần tuyệt đối `[ƯỚC LƯỢNG]`) THEN hệ thống SHALL thu nhỏ đồng đều dịch chuyển của mặt bằng λ_id để `id_drift` = 0,05, ghi `limited ∋ identity` và hiển thị giải thích; giá trị slider đã lưu SHALL không đổi. | Concept §4.1 trục D, Constitution 7.1 |
| REQ-R05-09 | Event | WHEN tham số liquify đổi hoặc `ret_get_metrics` được gọi, hệ thống SHALL trả `LiquifyMetrics` mỗi mặt (`liquify-models.md` §4): % đổi từng bộ phận, `disp_max_pct` (max ‖q_i − p_i‖/W trên landmark hình dạng, không gồm mắt), `eye_pct`, `id_drift`, `asym_pct`, `line_bend_max_px`, `line_bend_count`, `lambda_eff`, `limited`; R05 SHALL không tự hiển thị cảnh báo. | FR-105, FR-129, IMP-RET-010, BR-012 |
| REQ-R05-10 | Ubiquitous | Hệ thống SHALL cung cấp `scale_to_caps(face, caps) → λ` trả λ ∈ [0, 1] lớn nhất để mọi số đo của mặt ≤ trần cho trước (`disp_max_pct`, `eye_pct`, từng bộ phận, `id_drift`) — dạng đóng vì dịch chuyển tuyến tính theo λ — dùng bởi R06 `limit` và "Về mức tự nhiên"; áp λ SHALL nhân mọi tham số slider của mặt và làm tròn về số nguyên gần nhất hướng về 0. | Concept §4.2, FR-129, BR-014 |
| REQ-R05-11 | Unwanted | IF `ret_apply_auto` được gọi THEN hệ thống SHALL không tạo hay sửa lớp `liquify_face`/`liquify_manual`; IF lớp liquify đến từ preset (SPEC-L01) hoặc đồng bộ sang ảnh/mặt khác (SPEC-U08) THEN hệ thống SHALL yêu cầu xác nhận rõ ràng của người dùng (liệt kê mặt và mức) trước khi ghi. | Constitution 7.4, BR-009 |
| REQ-R05-12 | Ubiquitous | Hệ thống SHALL phát hiện đoạn thẳng nền trong vùng ảnh hưởng của trường (`‖u‖` > 0,25 px full-res, giãn 0,1·W) trên ảnh analysis (A01) bằng Canny + Hough xác suất, loại pixel thuộc mask `person` (M04/M05), giữ đoạn dài ≥ max(0,15·W; 40 px analysis); kết quả SHALL được cache theo ảnh (không phụ thuộc tham số liquify). | 09_BEAUTY §3.2, G-08, Concept §4.1 |
| REQ-R05-13 | Ubiquitous | Với mỗi đoạn, hệ thống SHALL lấy 32 điểm mẫu, ánh xạ thuận qua warp, khớp đường thẳng bình phương tối thiểu toàn phần và báo **độ cong** = khoảng cách vuông góc lớn nhất (px ở độ phân giải export đầy đủ); `line_bend_max_px` và số đoạn có độ cong > max(2 px; 0,004·độ dài) SHALL được đưa vào `LiquifyMetrics`. | FR-106 (2 px), G-08 |
| REQ-R05-14 | Optional | WHERE `protect_lines` bật (mặc định bật), hệ thống SHALL nhân trường với `1 − ω(v)`, `ω = max_đoạn (1 − smoothstep(0,5; 1,0; dist(v, đoạn)/(0,04·W)))` chỉ ngoài mask `person`, trước kiểm tra Jacobian; độ cong mọi đoạn đã phát hiện SHALL ≤ 1 px khi bật. | 05_RETOUCH §5.2, 09_BEAUTY §3.2 |
| REQ-R05-15 | Unwanted | IF mặt có cờ `profile` (abs(yaw) > 45°), `too_small`, `cut_by_frame` hoặc thiếu landmark THEN slider `liquify_face` của mặt đó SHALL bị vô hiệu kèm lý do i18n; IF `face_ref` không ghép được (`unbound`, CHG-002) THEN lớp SHALL giữ nguyên trong sidecar, không áp, UI báo. | REQ-M03-07, REQ-M03-15 |
| REQ-R05-16 | Event | WHEN người dùng vẽ liquify tay (Push/Pucker/Bloat/Reconstruct, bán kính r_b, áp lực p ∈ [1, 100]), hệ thống SHALL cập nhật lưới dịch `U_m` (1/8 độ phân giải cạnh dài, toạ độ chuẩn hóa) theo `warp-math.md` §6, kẹp ‖U_m‖ ≤ 0,15·cạnh ngắn ảnh, kiểm Jacobian như REQ-R05-07 cho mỗi dab, mỗi nét là một bước lịch sử; preview SHALL ≥ 60 FPS ở fit-screen Tier B. | FR-103, US-068, DEC-062 |
| REQ-R05-17 | Ubiquitous | Lớp `liquify_manual` SHALL lưu lưới `U_m` dạng f16 lượng tử 1/64 px chuẩn hóa, nén zstd, base64url, ≤ 1 MiB; cảnh báo khi > 0,75 MiB; số đo mặt (REQ-R05-09) SHALL gồm cả đóng góp liquify tay trong elip của mặt. | DEC-062, IMP-RET-009 |
| REQ-R05-18 | Ubiquitous | Ánh xạ tổng SHALL là `b = b_faces ∘ b_manual` (liquify tay áp sau slider), với `b_faces` = tổng trường các mặt (mỗi trường có falloff riêng) rồi kiểm Jacobian trên trường tổng; lớp R05 SHALL luôn là lớp cuối của N15. | DEC-074, 05_RETOUCH §1 |
| REQ-R05-19 | Ubiquitous | Hệ thống SHALL có hiện thực CPU tham chiếu (f64 cho MLS, f32 cho resample); trường trên lưới GPU SHALL khớp CPU ≤ 0,02 px; tính khả nghịch: `‖f(b(v)) − v‖` ≤ 0,3 px tại mọi nút (f = MLS thuận); dịch chuyển 0 SHALL cho đầu ra bit-identical với đầu vào; cùng landmark cache + tham số SHALL cho bit-identical giữa hai lần chạy cùng thiết bị. | Constitution 4.2, NFR-034, DEC-033, 05_RETOUCH §8 |
| REQ-R05-20 | Ubiquitous | Export theo tile SHALL dùng halo ⌈max‖u‖⌉ + 3 px và cho ΔE00 max ≤ 0,1 so với full-frame tại biên tile; preview dừng vs export cùng kích thước SHALL ΔE00 p95 ≤ 1,0 và SSIM ≥ 0,98. | NFR-039, DEC-045 |
| REQ-R05-21 | State | WHILE người dùng kéo slider liquify, giải MLS trên lưới SHALL ≤ 3 ms CPU Tier B mỗi mặt, pass warp preview ≤ 4 ms Tier B, frame tổng p95 ≤ 16/33/60 ms (Tier A/B/C). | NFR-004, DEC-023, 05_RETOUCH §8 |
| REQ-R05-22 | Optional | WHERE người dùng bật overlay landmark (FR-104), viewer SHALL vẽ điểm/đường của các vùng điều khiển và elip ảnh hưởng của mặt đang chọn (sau warp), không đổi tham số; overlay SHALL không là tín hiệu duy nhất (có nhãn). | FR-104, US-067 |
| REQ-R05-23 | Optional | WHERE một model embedding khuôn mặt đã qua `LicenseGate` (M02) có mặt và người dùng bật "Kiểm tra nhận diện nâng cao", hệ thống SHALL tính độ tương đồng cosine giữa embedding crop mặt căn chỉnh trước/sau **trong bộ nhớ**, không lưu, không log, và đưa `embed_sim` vào `LiquifyMetrics`; khi không có, `embed_sim` = None và bộ giữ hình học REQ-R05-08 vẫn áp. | Concept §4.1 trục D, 05_RETOUCH §7, BR-017 |
| REQ-R05-24 | Ubiquitous | Hệ thống SHALL kiểm thử công bằng theo Monk (4 nhóm, `SPEC-R01/contracts/skin-common.md` §7): ở cùng tham số, chênh `eye_pct`, `disp_max_pct`, % đổi bộ phận đạt được giữa các nhóm SHALL ≤ 5 điểm % (gate) / ≤ 3 (mục tiêu); chênh tỉ lệ `limited` (fold/identity) ≤ 5 điểm %; BAP không nhóm nào thấp hơn trung bình > 0,5 điểm ở trục "tự nhiên"/"nhận ra người". | DEC-031, DEC-072, Constitution 7.4, REQ-M03-13 |
| REQ-R05-25 | Ubiquitous | Mọi control R05 SHALL có key i18n 4 trường (DEC-007) dưới `retouch.liquify.*`, tooltip ngắn ≤ 80 ký tự (DEC-010), bàn phím, aria-label; trạng thái "đã giới hạn" (fold/identity/trần) SHALL hiển thị bằng văn bản + biểu tượng, không chỉ màu; văn bản SHALL không mô tả đặc điểm khuôn mặt/dân tộc là "chuẩn" hay "xấu". | Constitution 5–6, 11, NFR-051, NFR-054, NFR-056, 08_TREND_CHINA §3 |
| REQ-R05-26 | Ubiquitous | Landmark, trường dịch, đoạn thẳng và embedding (nếu có) SHALL chỉ tồn tại trong bộ nhớ/cache AI cục bộ; log chỉ chứa số lượng/thời gian; không gửi mạng/telemetry/crash. | Constitution 1.3–1.4, NFR-046, REQ-M03-11, RISK-013 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-R05-01** (REQ-R05-01, REQ-R05-26)
  - Given lớp `liquify_face` lưu và đọc lại, When validate schema + kiểm nội dung sidecar, Then chỉ có `face_ref` + 9 số nguyên trong khoảng (ngoài khoảng → `E_INVALID_ARG`, không ghi); không có landmark/toạ độ/trường; log `trace` khi kéo slider 100 lần không chứa toạ độ, 0 byte mạng.
  - Kiểm chứng: TC-UNIT-LIQ-001, TC-INT-LIQ-001
- **AC-R05-02** (REQ-R05-02, REQ-R05-03)
  - Given mặt chuẩn `canonical_face_model` (M03) xoay roll 0°/25°/−40° và ảnh có méo ống kính, When dựng hệ mặt và mô hình slider, Then x̂ lệch đường nối mống mắt ≤ 0,5°, landmark sau `GeomMap` nghịch lệch ≤ 0,5 px so với tham chiếu; mỗi slider chỉ dịch đúng tập landmark của nó (các landmark điều khiển khác dịch ≤ 1e-6·W); dịch tuyến tính theo t (sai số ≤ 1e-6).
  - Kiểm chứng: TC-UNIT-LIQ-002
- **AC-R05-03** (REQ-R05-04)
  - Given 50 mặt eval, When từng slider ở ±100 riêng lẻ, Then % đổi bộ phận đo trên landmark sau warp = trần REQ-R05-04 ± 5 % tương đối (median) và không mặt nào vượt trần + 10 % tương đối; tổ hợp mọi slider ±100 không làm bộ phận nào vượt trần riêng của nó + 10 %.
  - Kiểm chứng: TC-UNIT-LIQ-003, TC-GOLD-LIQ-001
- **AC-R05-04** (REQ-R05-05, REQ-R05-06)
  - Given cặp điều khiển trùng nhau (mọi d = 0), When tính trường, Then u ≡ 0 và ảnh bit-identical; Given eye_size = 50, Then u liên tục C¹ trên biên elip (u, ∇u ≤ 1e-4 tại r = 1), u = 0 ngoài elip, gradient trường không có bước nhảy > 0,02 px/px giữa các ô lưới; cùng cảnh ở 24MP và 61MP cho % đổi bộ phận lệch ≤ 0,2 điểm %.
  - Kiểm chứng: TC-UNIT-LIQ-004, TC-UNIT-LIQ-005
- **AC-R05-05** (REQ-R05-07)
  - Given tổ hợp cực đoan (face_width −100 + jaw_vline 100 + chin −100 + liquify tay Pucker mạnh), When tính trường, Then det J ∈ [0,25; 4] ở mọi nút, `limited ∋ fold`, λ_fold ∈ (0, 1), slider lưu không đổi, UI hiện key `retouch.liquify.limited_fold`; ảnh không có đường gấp (không pixel nguồn nào được lấy mẫu bởi hai vùng đích tách rời — kiểm bằng ảnh lưới).
  - Kiểm chứng: TC-UNIT-LIQ-006, TC-E2E-LIQ-001
- **AC-R05-06** (REQ-R05-08)
  - Given mọi slider ±100 trên 50 mặt, When tính `id_drift`, Then `id_drift` ≤ 0,05 + 1e-3 sau giới hạn, `limited ∋ identity` khi λ_id < 1; Given chỉ dịch tịnh tiến/xoay/scale đều toàn mặt (giả lập), Then `id_drift` ≤ 1e-4 (Procrustes loại bỏ).
  - Kiểm chứng: TC-UNIT-LIQ-007
- **AC-R05-07** (REQ-R05-09, REQ-R05-10)
  - Given R06 mock và các tổ hợp slider, When đọc `LiquifyMetrics`, Then đủ trường `liquify-models.md` §4, `disp_max_pct` không gồm landmark mắt; Given trần {face: 4 %, eye: 5 %} và tham số vượt, When `scale_to_caps`, Then sau áp λ mọi số đo ≤ trần (sai số ≤ 0,05 điểm %) và λ là lớn nhất (λ + 0,01 vi phạm), tham số làm tròn về 0.
  - Kiểm chứng: TC-UNIT-LIQ-008, TC-INT-LIQ-002
- **AC-R05-08** (REQ-R05-11)
  - Given ảnh có 3 mặt, When `ret_apply_auto{level:3}`, Then không có lớp liquify mới/đổi; When áp preset có nhóm Retouch chứa liquify hoặc sync sang 5 ảnh, Then hộp thoại xác nhận liệt kê mặt và mức hiện ra, Hủy → không ghi gì.
  - Kiểm chứng: TC-INT-LIQ-003, TC-E2E-LIQ-002
- **AC-R05-09** (REQ-R05-12, REQ-R05-13, REQ-R05-14)
  - Given SYN-LINES (mặt tổng hợp trước nền có khung cửa dọc cách viền mặt 0,05·W, 0,2·W, 0,5·W, và đường chéo) và face_width −100, When `protect_lines` tắt, Then `line_bend_max_px` > 2 cho đoạn 0,05·W và được đếm; When bật, Then mọi đoạn đã phát hiện cong ≤ 1 px, % đổi độ rộng mặt giảm ≤ 20 % tương đối; đường trên người (mask person) không bị coi là đường nền; G3 nhóm "kiến trúc nền" (≥ 10 ảnh): recall phát hiện đoạn dài ≥ 0,9 trên nhãn tay.
  - Kiểm chứng: TC-UNIT-LIQ-009, TC-GOLD-LIQ-002
- **AC-R05-10** (REQ-R05-15)
  - Given mặt nghiêng yaw 60°, mặt `too_small`, mặt bị cắt khung và sidecar có `face_ref` không ghép được, When mở panel, Then slider mặt tương ứng vô hiệu với lý do i18n đúng; lớp `unbound` còn nguyên trong sidecar sau lưu, không áp.
  - Kiểm chứng: TC-INT-LIQ-004
- **AC-R05-11** (REQ-R05-16, REQ-R05-17)
  - Given ảnh 24MP, When vẽ 50 dab Push/Pucker/Bloat rồi Reconstruct áp lực 100 qua cùng vùng 5 lần, Then fit-screen ≥ 60 FPS Tier B (p95 dab→frame ≤ 16,7 ms), ‖U_m‖ ≤ 0,15·cạnh ngắn, det J trong [0,25; 4], Reconstruct đưa ‖U_m‖ về ≤ 5 % giá trị trước; mỗi nét một bước Ctrl+Z; sidecar ≤ 1 MiB, round-trip lưới sai ≤ 1/64 px chuẩn hóa.
  - Kiểm chứng: TC-E2E-LIQ-003, TC-UNIT-LIQ-010
- **AC-R05-12** (REQ-R05-18, REQ-R05-19)
  - Given G3 (30 chân dung) + SYN, When so CPU và GPU, Then trường lưới lệch ≤ 0,02 px; khả nghịch ≤ 0,3 px tại mọi nút; so golden ảnh warp ΔE00 mean ≤ 0,3, p95 ≤ 1,0, SSIM ≥ 0,99; hai lần chạy bit-identical; ảnh 2 mặt chồng elip: trường tổng không gập.
  - Kiểm chứng: TC-GOLD-LIQ-003, TC-UNIT-LIQ-011
- **AC-R05-13** (REQ-R05-20)
  - Given 61MP 1 mặt và ảnh cưới 6 mặt với tổ hợp slider level 3, When export tile 1024² vs full-frame, Then ΔE00 max ≤ 0,1 tại biên tile; preview dừng vs export thu nhỏ cùng kích thước ΔE00 p95 ≤ 1,0, SSIM ≥ 0,98.
  - Kiểm chứng: TC-INT-LIQ-005, TC-GOLD-LIQ-004
- **AC-R05-14** (REQ-R05-21)
  - Given 24MP 1 mặt và 61MP 6 mặt, máy Tier A/B/C, When kéo `face_width` 100 lần, Then giải MLS ≤ 3 ms/mặt CPU Tier B, warp preview ≤ 4 ms Tier B, frame p95 ≤ 16/33/60 ms; export 24MP phần R05 ≤ 0,12 s Tier B; phát hiện đường thẳng ≤ 40 ms/ảnh (một lần).
  - Kiểm chứng: TC-PERF-LIQ-001, TC-PERF-LIQ-002
- **AC-R05-15** (REQ-R05-22)
  - Given overlay bật, When chụp viewer, Then điểm vùng điều khiển và elip của mặt chọn hiển thị đúng vị trí sau warp (≤ 1 px fit-screen), có nhãn văn bản, `paramsVersion` không đổi; tắt bằng cùng phím.
  - Kiểm chứng: TC-E2E-LIQ-004
- **AC-R05-16** (REQ-R05-23)
  - Given không có model embedding, When kéo slider, Then `embed_sim` = None, bộ giữ hình học vẫn hoạt động; Given mock model qua gate và bật tùy chọn, Then `embed_sim` có giá trị, không file/cache/log nào chứa vector embedding (quét đĩa + log).
  - Kiểm chứng: TC-INT-LIQ-006
- **AC-R05-17** (REQ-R05-24)
  - Given bộ eval phân nhóm Monk (n ≥ 30 mặt/nhóm, thiếu → "không đủ dữ liệu", không tính đạt), When áp cùng tổ hợp tham số (eye 30, face_width −30, jaw 30, nose −30), Then chênh % đổi bộ phận và tỉ lệ `limited` giữa các nhóm ≤ 5 điểm % (báo cáo so mục tiêu 3), CI95 bootstrap; BAP trục "tự nhiên"/"nhận ra người" không nhóm nào thấp hơn trung bình > 0,5.
  - Kiểm chứng: TC-GOLD-LIQ-005, TC-E2E-LIQ-005
- **AC-R05-18** (REQ-R05-25)
  - Given locale vi/en, When CI i18n + tooltip lint, Then mọi control R05 có 4 trường, tooltip ngắn ≤ 80 ký tự; Tab/phím mũi tên điều khiển slider; aria-valuetext đọc được trạng thái "đã giới hạn" với NVDA.
  - Kiểm chứng: TC-E2E-LIQ-006

## 5. Ngân sách phi chức năng
Đề xuất — chốt sau đo (Q9). Ảnh 24MP, 1 mặt `face_w` ≈ 1500 px gốc, p95, landmark đã cache.
| Chỉ số | Tier A | Tier B | Tier C | CPU (Tier B) | TC |
|---|---|---|---|---|---|
| Giải MLS lưới 65² (≈ 160 điểm điều khiển) mỗi mặt | — | — | — | ≤ 3 ms | TC-PERF-LIQ-001 |
| Pass warp preview fit-screen | ≤ 2 ms | ≤ 4 ms | ≤ 10 ms | ≤ 40 ms | TC-PERF-LIQ-001 |
| Liquify tay dab → frame | ≤ 8 ms | ≤ 16,7 ms | ≤ 33 ms | — | TC-PERF-LIQ-002 |
| Export 24MP phần R05 (Lanczos2, tile) | ≤ 0,05 s | ≤ 0,12 s | ≤ 0,3 s | ≤ 0,8 s | TC-PERF-LIQ-002 |
| Phát hiện đoạn thẳng (một lần/ảnh, analysis 2048) | — | — | — | ≤ 40 ms | TC-PERF-LIQ-002 |
| Số đo (id_drift, bend, bộ phận) mỗi mặt | — | — | — | ≤ 1 ms | TC-PERF-LIQ-001 |
- **VRAM:** lưới trường 65²×2 f32 mỗi mặt (≈ 34 KB), lưới tay ≤ 1024×768×2 f16 (≈ 3 MB); đỉnh R05 ≤ 64 MB @61MP (NFR-018). **RAM CPU:** ≤ 80 MB (NFR-016).
- **Chất lượng:** golden ΔE00 mean ≤ 0,3 · p95 ≤ 1,0 · SSIM ≥ 0,99 (warp gồm resample); CPU vs GPU trường ≤ 0,02 px; tile vs full ≤ 0,1; khả nghịch ≤ 0,3 px.
- **Thẩm mỹ:** trần tuyệt đối 100 %; `id_drift` ≤ 0,05; độ cong đường nền ≤ 1 px khi `protect_lines`; bias Monk ≤ 5 điểm %.

## 6. UX, i18n, tooltip, hướng dẫn
### 6.1 Ba lớp giới hạn
| Lớp | Áp cho | Hành vi | Hiển thị |
|---|---|---|---|
| Trần tuyệt đối (REQ-R05-04) | mọi nguồn | là mức slider ±100; không mở khóa | đầu thanh trượt |
| Trần level/ngữ cảnh (Concept §4.2 + `liquify_max_pct`) | **cứng** với nguồn tự động (preset, sync, "Về mức tự nhiên") qua R06 `limit` + `scale_to_caps`; **mềm** với kéo tay | kéo tay qua trần: slider có vạch và "lực cản" (cần thả rồi kéo tiếp, 05_RETOUCH §7), R06 cảnh báo G-03/G-04 | vạch trên thanh, tooltip nêu trần ngữ cảnh |
| Bộ giữ hình học (fold REQ-R05-07, identity REQ-R05-08) | mọi nguồn | thu nhỏ hiệu lực λ, **không** đổi giá trị lưu | nhãn "Đã giới hạn để giữ nét nhận diện / tránh gập" + giá trị hiệu lực |
- Trần level đề xuất (Concept §4.2 + mở rộng `[ƯỚC LƯỢNG]`): `disp_max_pct` 0 / 2 / 4 / 5 %; `eye_pct` 0 / 3 / 5 / 6 %; `id_drift` 0 / 0,015 / 0,025 / 0,035. Context Profile thay bằng `liquify_max_pct.face`/`eye` (SPEC-R06 `context-defaults.md`).
- Mặc định mọi slider = 0; không tự động (REQ-R05-11). Nút "Đặt lại" từng slider và cả mặt (FR-102 "Reset từng cái"); chọn mặt bằng click trên viewer hoặc danh sách.
### 6.2 i18n & tooltip
- **Key có sẵn (catalog §12):** `retouch.liquify.face_width`, `jaw_vline`, `chin`, `nose_width`, `nose_length`, `eye_size`, `eye_distance`, `mouth_size`, `smile`, `push_brush` (`forehead` có key nhưng ngoài phạm vi — ẩn, Q3).
- **Key mới (DEC-007):** `retouch.liquify.pucker_brush`, `retouch.liquify.bloat_brush`, `retouch.liquify.reconstruct_brush`, `retouch.liquify.brush_size`, `retouch.liquify.brush_pressure`, `retouch.liquify.protect_lines`, `retouch.liquify.show_landmarks`, `retouch.liquify.reset_face`, `retouch.liquify.face_select`, `retouch.liquify.identity_check`, `retouch.liquify.limited_identity`, `retouch.liquify.limited_fold`, `retouch.liquify.confirm_apply`; thông báo `retouch.liquify.info_face_profile`, `retouch.liquify.info_face_too_small`, `retouch.liquify.info_unbound`.
- **Tooltip:** catalog `eye_size` "Trên 20 mắt bị búp bê" và "+5 đến +15" theo thang cũ — với thang mới (100 = 15 %), mức 20 ≈ 3 %; Content cần viết lại theo % thực (Q6).
- **Sổ hướng dẫn:** `07-tao-dang-khuon-mat-va-co-the#liquify-mat` (vì sao có giới hạn, "giữ nét nhận diện", đường nền cong, liquify tay).
### 6.3 Rào chắn thẩm mỹ & A11y
- Không tự động đổi khuôn mặt; xác nhận khi preset/sync (Constitution 7.4). Văn bản trung tính, không coi 三庭五眼/V-line là chuẩn (08_TREND_CHINA §3).
- A11y: slider bước bàn phím (←/→ 1, Shift 10), aria-valuetext gồm giá trị lưu + hiệu lực khi bị giới hạn; brush có phím tắt (L) và chỉnh kích thước bằng `[`/`]`.

## 7. Dữ liệu & hợp đồng
- `contracts/warp-math.md` — hệ mặt, MLS similarity/rigid ngược, lưới, falloff, B-spline, Jacobian, Procrustes, đường thẳng nền, liquify tay, resample.
- `contracts/liquify-models.md` — tập landmark điều khiển, mô hình dịch từng slider, định nghĩa số đo bộ phận, `LiquifyMetrics`, trần.
- `contracts/liquify_types.rs` — `LiquifyFaceParams`, `LiquifyManualParams`, `LiquifyMetrics`, `Limited`, trait `WarpField`, `scale_to_caps`, struct GPU `WarpUniforms`.
- `contracts/liquify.schema.json` — schema lớp `liquify_face`, `liquify_manual`.
- IPC: `ret_layer_upsert` (type mới), `ret_get_metrics.faces[].liquify`, `ret_liquify_brush` (đề xuất — dab realtime qua kênh nhị phân, gom thành nét khi thả chuột), `ret_set_overlay{overlay:'landmarks'}` (mở rộng của R01 (đề xuất)).

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** M03 (478 landmark, IOD, `face_w/h`, pose, cờ chất lượng, `face_id`, NME), M04/M05 (`person` mask cho đường nền), P10 (`GeomMap` analysis ↔ N15), P02 (N15 cuối, cache), P11 (tile/halo), P13 (CHG-002 `face_ref`, CHG-006 cho lớp mới), M01 (định dạng nét/brush cho liquify tay — tham khảo DEC-062), F05, R06 (`limit`, cảnh báo — tới khi có R06, số đo chỉ hiện ở panel).
- **Rủi ro:** (1) jitter landmark (NME) → trường khác nhau giữa máy (chấp nhận theo DEC-033 vì landmark cache); (2) MLS similarity với điểm neo dày có thể tạo "gợn" giữa neo — kiểm bằng gradient trường + spike so rigid (T-R05-02); (3) ngưỡng `id_drift`, trần level mắt là `[ƯỚC LƯỢNG]` → BAP + nghiên cứu offline với embedding (Q2); (4) `protect_lines` làm giảm hiệu lực gần khung cửa — chấp nhận, có hiển thị; (5) FTO: MLS (Schaefer 2006) cần thêm vào rà soát RISK-018 (Q8); (6) mặt rất nghiêng 30–45°: mô hình đối xứng kém → giảm trần tự động (Q7).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q1 — **Định nghĩa "liquify %" không thống nhất:** Concept §4.2 "Liquify mặt tối đa 2/4/5 %" (không nói đơn vị), BR-012 "tổng độ dịch landmark > 6 % chiều rộng mặt", 05_RETOUCH §7 `max ‖u‖/face_w` (mềm 3 %, cứng 6 %), 09_BEAUTY §3.2 "% thay đổi kích thước bộ phận". Spec chọn **hai đại lượng**: `disp_max_pct` = max ‖d‖/W trên landmark hình dạng (dùng cho trần level/ngữ cảnh `face` và BR-012), và % đổi bộ phận (dùng cho trần tuyệt đối, G-03/G-04). Đề xuất DEC (DEC đề xuất R5-1). — Imaging + QA + PO — trước Review
- [ ] Q2 — **Giữ nhận diện:** Concept §4.1 đề xuất face-embedding similarity; REQ-M03-11 cấm tính embedding; BR-017 cho phép embedding cục bộ (nhóm người U08). Spec: bộ giữ **hình học** (Procrustes landmark, không embedding) là bắt buộc; embedding là tùy chọn, chỉ khi có model qua gate, không lưu (REQ-R05-23). Cần DEC + sửa REQ-M03-11 qua CHG (DEC đề xuất R5-2). Ngưỡng 0,05/0,015/0,025/0,035 cần nghiên cứu offline tương quan với embedding + BAP "nhận ra người". — PO + Legal + AI Lead — S6
- [ ] Q3 — FR-102 có "Trán" nhưng 478 landmark không có chân tóc; catalog có `retouch.liquify.forehead`. Spec để ngoài phạm vi 1.0. — PO — S6
- [ ] Q4 — FR-104 "điểm kéo chỉnh được": kéo landmark tự do biến R05 thành liquify tay có neo; spec chỉ overlay xem. Để v1.1? — PO + UX — S6
- [ ] Q5 — Trần tuyệt đối: 05_RETOUCH §7 cho "mở khóa trong Chuyên gia" vượt ngưỡng cứng; Constitution 7.1 yêu cầu có giới hạn trên. Spec: không mở khóa ở 1.0. — PO + UX — S6
- [ ] Q6 — Tooltip catalog `eye_size`/`face_width` nêu giá trị theo thang khác (vd. "trên 20 búp bê"); cần viết lại theo ánh xạ 100 = trần (spec §6.2). — Content + UX — S6
- [ ] Q7 — Mặt nghiêng 30–45°: có nên giảm trần tự động (vd. ×0,7) và tắt `face_width`/`jaw_vline` bên xa? Spec hiện chỉ vô hiệu khi > 45° (cờ `profile`). — Imaging + UX — S6
- [ ] Q8 — Thêm MLS (Schaefer 2006) và Hough xác suất vào phạm vi FTO RISK-018 (như DEC-067). — Legal — trước Beta
- [ ] Q9 — Ngân sách §5 và lưới 65² là đề xuất; xác nhận sau spike T-R05-02 (similarity vs rigid, mật độ lưới, gợn giữa neo). — Tech Lead + Imaging — S6
- [ ] Q10 — Landmark phái sinh R05 cần (`nose_alar_l/r`, `nose_tip`, `subnasale`, `chin_tip`, `mouth_corner_l/r`, `jaw_contour`) chưa có trong `landmark-regions.md` của M03; spec định nghĩa quy tắc chọn phái sinh trong `liquify-models.md` §2, đề xuất M03 xuất bản chính thức. — AI Lead (M03 owner) — S5
- [ ] Q11 — Ngưỡng đỏ G-03 mắt: 09_BEAUTY §3.2 đề xuất 12 %, §8 và `context_profiles.json` ghi 15 %; trần tuyệt đối spec = 15 % nên đỏ 15 % không bao giờ đạt. Đề xuất đỏ = 12 % (xem SPEC-R06 Q). — PO + Trend Curator — S6
- [ ] Q12 — FR-103 (liquify tay, Should) chưa có spec sở hữu trong spec map; spec này nhận (giống DEC-077 cho FR-093). PO xác nhận. — PO + Tech Lead — S5
