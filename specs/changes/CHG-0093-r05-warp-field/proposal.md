---
id: CHG-0093
title: Đổi trường warp và hệ số slider của SPEC-R05 sau spike T-R05-02
spec: SPEC-R05-face-liquify
status: Draft
owner: Imaging Lead
---
# CHG-0093 — Trường warp, kiểm gập và ánh xạ thuận của liquify

Chờ Imaging Lead duyệt. Chưa sửa spec, plan hay contract nào. T-R05-03 và T-R05-04 cần quyết định này trước khi viết mã.

## Vấn đề

Spike T-R05-02 (`spikes/r05-mls`, 30 mặt tổng hợp × 20 trường hợp, px ở `face_w` = 1500) cho thấy cấu hình khóa ở Q9 (MLS similarity, 65², ε = (0,002·W)²) không đạt bốn yêu cầu của [SPEC-R05](../../features/SPEC-R05-face-liquify/spec.md):

1. **Không đạt trần slider (REQ-R05-04, dung sai ±5 % tương đối).** Đo trên trường thật áp lên ảnh, `eye_size` ±100 cho +12,5 % / −11,8 % thay vì 15 %, `nose_length` 4,8 % thay vì 6 %, `smile` 3,3 % thay vì 4 %. Trọng số 1/r² làm trường nhọn quanh từng điểm điều khiển nên lưới 65² bỏ sót đỉnh; dọc hàm hiện khía rõ trên ảnh bàn cờ.
2. **Kiểm det J tại nút bỏ sót gập (REQ-R05-07).** Với slider đơn ở yaw 15–30°, không trường hợp nào vi phạm tại nút nhưng 14/204 vi phạm giữa các nút, det thấp nhất −0,20.
3. **MLS thuận không phải nghịch đảo của MLS ngược (REQ-R05-19, ≤ 0,3 px).** Sai số `f(b(v)) − v` ở slider đơn, yaw ≤ 15°: p95 15,7 px, lớn nhất 23,8 px. TPS cũng vậy (15,9 / 26,7 px). Hai phép nội suy độc lập không nghịch đảo nhau, và `f` không có falloff. Vì `LiquifyMetrics` đo qua `f`, số báo ra lệch với ảnh: `eye_size` +100 báo 14,8 % trong khi ảnh đổi 12,5 %.
4. **Ba hệ số trong `liquify-models.md` §3 không khớp trần.** Tính thẳng từ `d_i(t)`, chưa qua warp: `jaw_vline` 15,0 % (tới 18,3 %) so với trần 10 %; `chin` 7,3 % so với 9 %; `face_width` 10,5 % (tới 11,8 %) so với 10 %. Hệ số nhân với W và H, còn số đo chia cho độ rộng tại τ và khoảng `subnasale`→`chin_tip`.

## So sánh sau khi sửa hệ số (mục 4)

| Lưới 65² | Năng lượng uốn p50, slider đơn yaw ≤ 15° / tổ hợp | Gợn giữa neo p95, đơn yaw ≤ 15° | Slider đạt trần ±5 % (trung vị) | Vi phạm giữa nút: đơn / tổ hợp | Giải lưới p95 |
|---|---:|---:|---|---:|---:|
| Similarity (khóa) | 2,8 / 43,9 | 5,4 px | không | 5/510 / 13/90 | 1,65 ms |
| Similarity, trọng số `w²` | 3,4 / 33,4 | 1,9 px | có | 6/510 / 9/90 | 1,70 ms |
| TPS, làm trơn 1e-4·W² | 1,1 / 8,2 | 1,8 px | có | 1/510 / 3/90 | 3,98 ms |

Rigid kém Similarity ở hầu hết số đo. Đổi ε (√ε từ 0,001 đến 0,008) không giảm gợn giữa neo. Lưới 33² tăng sai lưới, lưới 129² tăng vi phạm và mất khoảng 5 ms trở lên.

Thời gian đo trên WSL khi máy đang tải khoảng 14–17, không phải Tier B chuẩn. TPS ở lần đo trước là p95 2,76 ms, nên ngân sách 3 ms chưa kết luận được.

## Đề xuất

1. **Trường warp:** dùng TPS trên lưới 65², cộng `1e-4` (đơn vị W²) vào đường chéo của hệ. Sửa REQ-R05-05, `warp-math.md` §2 và `MlsMode`. TPS cũng là phương án dự phòng FTO đã nêu ở Q8. **Phương án thay thế:** MLS similarity với trọng số `w²` nếu T-R05-07 cho thấy TPS vượt 3 ms; nó nhanh hơn nhưng năng lượng uốn cao hơn và gập nhiều hơn.
2. **Kiểm gập:** tính det J từ đạo hàm B-spline trên lưới mịn gấp 4 (257²), không chỉ tại nút. Áp cho cả λ_fold.
3. **Ánh xạ thuận:** định nghĩa `f` là nghịch đảo số của chính trường `v + u(v)` (Newton trên B-spline). Sai số làm tròn về 0,0000 px trên mọi trường hợp không vi phạm det J; 478 landmark mất 0,12 ms.
4. **Hệ số slider:** `face_width` dùng `0,05·t·W_{0,5}`, `jaw_vline` dùng `0,05·t·W_{0,8}` cho phần ngang, `chin` dùng `0,09·t·L_c`. `W_τ` là độ rộng viền mặt tại τ, `L_c` là khoảng `subnasale`→`chin_tip`. Phần dọc của `jaw_vline` giữ nguyên. Với TPS làm trơn, trung vị ba slider này là 9,8 %, 10,0 % và 9,0 %.

Giữ nguyên lưới 65², falloff, 24 neo elip, trần tuyệt đối và ngưỡng 0,3 px.

## Rủi ro còn lại

- `eye_size` với TPS làm trơn đạt 14,3–14,4 %, sát mép dưới 14,25 %. TPS không làm trơn cho 14,4–14,5 % nhưng gập nhiều hơn ở mặt nghiêng (4/510 so với 1/510).
- Ở yaw 15–30°, điểm viền phía khuất nằm sát nhau và bị dịch ngược chiều. Mọi phương pháp vẫn cần λ_fold ở một số trường hợp, và khi đó slider không đạt trần.
- Tìm λ_fold bằng nhị phân 10 bước phải giải lưới 10 lần, ước khoảng 14 ms (MLS) đến 27 ms (TPS). Ngân sách 3 ms chưa tính khoản này; T-R05-04 cần đo.
- Chưa đo trên ảnh chân dung có model release (BLK-002).
