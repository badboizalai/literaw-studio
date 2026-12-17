# Cổng chấp nhận trend preset: cổng máy + BAP rút gọn — SPEC-L04

Status: Draft · Concept §4.3 (BAP), §4.4 (3). Áp cho mọi ứng viên `trend-pack-manifest.md` và mọi preset hệ thống mới sau này.

## 1. Bộ ảnh TRD-SET
- ≥ 40 chân dung có đồng ý sử dụng (BLK-002), phân bố Monk 3–8, 4 nhóm (DEC-031: 3–4, 5, 6, 7–8) mỗi nhóm ≥ 8 ảnh; đủ ánh sáng: ngoài trời nắng, trong nhà vàng, studio, đêm; ngữ cảnh: cưới, kỷ yếu, áo dài, đường phố, nam, lớn tuổi, sơ sinh (≥ 2 mỗi loại).
- 10 ảnh không người (món ăn, sản phẩm, phong cảnh, đêm neon).
- Lưu ngoài repo công khai (kho QA), manifest hash trong `testdata/trend/trd_set.json`.

## 2. Cổng máy (tự động, CI) — REQ-L04-18
Với mỗi preset P, Amount a ∈ {amount_default, 150}, mỗi ảnh chân dung, mỗi mặt (M03 + vùng da M04):
| Chỉ số | Ngưỡng đạt |
|---|---|
| Δh_ab trung bình vùng da (sau − trước) | ≤ 8° (BR-013); `intentional_cast` miễn |
| Hue Lab da trong [42°, 55°] | ≥ 90 % mặt **hoặc** khoảng cách tới khoảng không tăng (Q10) |
| ΔL\* trung bình da | ≤ 8 (≤ 4 khi `context ∋ corporate`) |
| Pixel da clip mới (kênh ≥ 1 sau N18) | ≤ 0,5 % |
| NaN/Inf | 0 |
| Chênh lệch tỉ lệ mặt đạt giữa các nhóm Monk | ≤ 5 điểm % (DEC-031) |
Ảnh không người: không NaN, clip mới ≤ 1 %. Báo cáo JSON theo preset × nhóm Monk × Amount → `testdata/trend/gate_report.json`; golden ảnh 10 chuẩn ở `amount_default` (TC-GOLD-TRD-001).

## 3. BAP rút gọn (thủ công) — REQ-L04-19
- **Người đánh giá:** ≥ 10 (≥ 3 photographer chuyên nghiệp, ≥ 3 người dùng phổ thông, ≥ 2 người ≥ 40 tuổi; cân bằng giới; ≥ 2 người có da Monk ≥ 6 khuyến khích).
- **Ảnh:** ≥ 10 ảnh từ TRD-SET thuộc `context` của preset, Monk 3–8 đủ 4 nhóm.
- **Biến thể:** gốc, `amount_default`, 150 — trình bày mù, thứ tự ngẫu nhiên có seed, trên màn hình đã hiệu chuẩn sRGB.
- **Câu hỏi (Likert 1–5):** (Q1) Phù hợp ngữ cảnh [tên ngữ cảnh]; (Q2) Da trông tự nhiên; (Q3) Bạn có dùng ảnh này không. Cặp so sánh: default vs 150 "ảnh nào đẹp và tự nhiên hơn".
- **Đạt khi:** Q1(default) ≥ 3,5; Q2(default) ≥ Q2(gốc) − 0,3; default thắng 150 ≥ 60 % cặp; với mỗi nhóm Monk: Q2(default) không thấp hơn trung bình chung > 0,5.
- **Lưu:** bảng điểm ẩn danh (mã người đánh giá), không ảnh khuôn mặt trong repo; kết quả vào `gate_report.json` (`bap`).
- **Trượt:** ghi lý do (vd. "ám tím da sẫm"); Curator chỉnh tham số và chạy lại toàn bộ cổng (máy + BAP).

## 4. Các tiêu chí §4.4 khác (kiểm tự động, TC-UNIT-TRD-001)
(1) `provenance.refs` không rỗng hoặc `source = internal`; (2) `context`, `avoid_context` hợp lệ; (4) `amount_default` ≤ 100; (5) key vi/en 4 trường + quét từ cấm; (6) asset có `license` thuộc danh sách cho phép (CC0, nội bộ).
