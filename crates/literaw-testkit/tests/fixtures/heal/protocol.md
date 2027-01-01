# TC-E2E-HEAL-002 — Đánh giá mù của retoucher (AC-M06-16)

## Chuẩn bị (QA)
1. `cargo test --release -p literaw-testkit --test heal_golden -- --ignored write_the_blind_review_set --nocapture`
2. Kết quả ở `target/heal-eval/`: `images/case-NN.png` (60 ảnh 384×384, chỉ ảnh đã sửa, thứ tự trộn), `scores.csv` (phiếu trống) và `key.csv` (loại ca).
3. Chỉ gửi `images/` và `scores.csv` cho người chấm. `key.csv` do QA giữ đến khi nhận đủ phiếu.

## Chấm (3 retoucher, độc lập, không trao đổi)
- Xem ở zoom 100 %, màn hình đã hiệu chuẩn sRGB, không phóng to hơn.
- Câu hỏi: "Có thấy dấu vết đã sửa không?" 5 = không thấy · 4 = phải tìm kỹ mới thấy · 3 = thấy khi nhìn kỹ · 2 = thấy ngay · 1 = hỏng.
- Điền mỗi dòng `case,rater,score` với `rater` là R1, R2 hoặc R3 và `score` là số nguyên 1–5.

## Tính kết quả
```
HEAL_EVAL_DIR=target/heal-eval cargo test -p literaw-testkit --test heal_golden -- --ignored score_the_blind_review --nocapture
```
- Điểm một ca = trung vị của 3 người chấm.
- Heal/Clone (30 ca): trung vị các ca ≥ 4 và số ca có điểm ≤ 2 không quá 10 % (tối đa 3 ca).
- Remove cổ điển: trung vị các ca nền đơn giản (15 ca) ≥ 3,5. Ca nền phức tạp chỉ ghi nhận.
- Phiếu thiếu hoặc điểm ngoài 1–5 làm phép tính thất bại.

## Giới hạn
Ảnh là cảnh tổng hợp chạy qua `HealEngine` (cùng kết quả bit với đường IPC theo AC-M06-13), không phải ảnh chụp thật.

## Biên bản
| Đợt | Ngày | Commit | R1 | R2 | R3 | Heal/Clone trung vị · % ≤ 2 | Remove nền đơn giản | Kết luận |
|---|---|---|---|---|---|---|---|---|
| — | chưa chấm | | | | | | | |
