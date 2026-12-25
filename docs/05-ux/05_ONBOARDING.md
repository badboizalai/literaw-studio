# 05 — Onboarding & Empty states

- **Mục đích**: Đưa người mới đến "ảnh đầu tiên đẹp" trong < 3 phút, đồng thời cấu hình ngôn ngữ, ngữ cảnh và GPU.
- **Phạm vi**: Lần chạy đầu, hướng dẫn tương tác, trạng thái rỗng.
- **Chủ sở hữu**: UX Lead + Frontend.
- **Trạng thái**: Draft
- **Liên kết**: [01_UX_PRINCIPLES_IA](01_UX_PRINCIPLES_IA.md), [03_TOOLTIP_SYSTEM_SPEC](03_TOOLTIP_SYSTEM_SPEC.md), [06_USER_GUIDE_STRUCTURE](06_USER_GUIDE_STRUCTURE.md)

## 1. Luồng lần chạy đầu
```mermaid
flowchart TD
  A[Mở lần đầu] --> B[Bước 1 Ngôn ngữ: Tiếng Việt mặc định / English]
  B --> C[Bước 2 Bạn chụp gì? chọn 1-3 thể loại]
  C --> D[Bước 3 Kiểm tra GPU + hiệu năng]
  D --> E[Bước 4 Chế độ: Một chạm / Cơ bản / Chuyên sâu - gợi ý]
  E --> F[Bước 5 Tour với ảnh mẫu]
  F --> G[Thư viện]
```
| Bước | Nội dung | Chi tiết |
|---|---|---|
| 1 | Chọn ngôn ngữ | Hai thẻ lớn "Tiếng Việt" / "English"; đổi ngay, không restart. **Tiếng Việt chọn sẵn** bất kể ngôn ngữ hệ điều hành; nếu OS không phải tiếng Việt chỉ hiển thị nhãn gợi ý trên thẻ English (DEC-103, CHG-0067). |
| 2 | Chọn thể loại | Chân dung, Cưới, Kỷ yếu, Ảnh viện, Du lịch, Đường phố, Mạng xã hội, Sản phẩm/Ẩm thực (chọn 0–3). Kết quả: ánh xạ sang danh sách hồ sơ ngữ cảnh gợi ý qua `genre-mapping.json` (hợp nhất luân phiên, tối đa 6, lưu `settings.context.suggested_profiles`). **Không đặt mức retouch** ở bước này (mức retouch thuộc hồ sơ ngữ cảnh L04, vd. Kỷ yếu theo BR-009 — DEC-103, CHG-0067). Có thể đổi sau trong Cài đặt. |
| 3 | Kiểm tra GPU | Chạy nền `app_gpu_selftest` (≤ 2 s, timeout 5 s; bỏ qua ở safe mode) và `ai_get_runtime`; báo Sẵn sàng / Chậm / Chạy bằng CPU kèm hướng dẫn cập nhật driver. Không tải model AI trong luồng 60 s (chỉ hiện trạng thái khi core đã biết, tải sau trong Cài đặt — CHG-0067). |
| 4 | Chọn chế độ | Gợi ý theo thể loại (mặc định Cơ bản): "Mới bắt đầu → Một chạm", "Đã chụp ảnh → Cơ bản", "Chuyên nghiệp → Chuyên sâu". |
| 5 | Tour ảnh mẫu | Màn kết thúc sau 4 bước thiết lập mời chạy tour 6 bước trên ảnh RAW mẫu đi kèm (CC0, ≤ 40 MB tổng, có model release nếu có người) hoặc "Để sau". Nếu chưa có ảnh mẫu (`samples_list` rỗng) thì ẩn lối vào tour (CHG-0067). Xem mục 2. |

## 2. Tour ảnh mẫu (6 bước, bỏ qua được)
1. **Mở ảnh** — "Đây là ảnh RAW mẫu."
2. **Bấm Tự động** (Một chạm) — thấy ảnh đẹp hơn tức thì.
3. **Chọn preset "Tone kem"** và kéo **Mức độ** — thấy chữ "Kéo về 80% để da tự nhiên".
4. **Rê chuột lên "Vùng sáng"** — tooltip ngắn rồi dài; bấm "Xem hướng dẫn".
5. **Retouch nhanh** — bật Làm mịn Tự nhiên; giữ `\` để xem ảnh gốc.
6. **Xuất** — chọn preset "Web 2048px" → xuất.
Kết thúc: "Bạn đã hoàn thành! Mở Sổ hướng dẫn (F1) bất cứ lúc nào." Có thể xem lại từ Trợ giúp > Xem lại hướng dẫn nhanh.

## 3. Coach marks
| ID | Thời điểm | Nội dung (VI) | Điều kiện |
|---|---|---|---|
| CM-01 | Lần đầu vào Chỉnh sửa | "Đây là 3 chế độ. Bắt đầu với Một chạm." | Mỗi lần cài đặt |
| CM-02 | Lần đầu kéo slider | "Nhấp đúp vào thanh để đặt lại." | Hiện 1 lần |
| CM-03 | Lần đầu chỉnh > 3 thanh | "Giữ \ để so sánh với ảnh gốc." | |
| CM-04 | Lần đầu mở Retouch | "Chọn mức Tự nhiên để da vẫn có kết cấu." | |
| CM-05 | Lần đầu mở Mask | "Thử Chọn chủ thể (AI) — một chạm." | |
| CM-06 | Lần đầu vào Xuất | "Chọn preset Web hoặc In." | |
| CM-07 | Sau 5 phút dùng | "Mẹo: giữ Shift trên bất kỳ thanh nào để xem giải thích chi tiết." | |
Quy tắc: tối đa 1 coach mark / 2 phút; có "Đã hiểu", "Tắt gợi ý"; không hiện khi đang kéo.

## 4. Trạng thái rỗng (Empty states)
| Màn hình | Tiêu đề | Mô tả | Hành động chính |
|---|---|---|---|
| Thư viện trống | Chưa có ảnh nào | Kéo thả ảnh hoặc thư mục vào đây | Nhập ảnh / Mở ảnh mẫu |
| Kết quả lọc rỗng | Không có ảnh phù hợp | Thử bỏ bớt bộ lọc | Xóa bộ lọc |
| Preset rỗng | Chưa có preset | Chọn ngữ cảnh chụp hoặc nhập .xmp | Nhập preset |
| Mask rỗng | Chưa có mask | Chọn Chủ thể, Bầu trời hoặc Cọ | Thêm mask |
| Không thấy khuôn mặt | Không tìm thấy khuôn mặt | Công cụ da cần có mặt người; dùng Cọ mask da thủ công | Tô tay |
| Hàng đợi xuất rỗng | Chưa có gì để xuất | Chọn ảnh ở Thư viện | Quay lại Thư viện |
| Hướng dẫn tìm không có | Không tìm thấy nội dung | Thử từ khóa khác | Xem mục lục |
| Lịch sử rỗng | Chưa có thay đổi | Bắt đầu chỉnh để lịch sử ghi lại | — |

## 5. Chỉ số thành công
| KPI | Mục tiêu |
|---|---|
| Hoàn thành onboarding | ≥ 70% |
| Thời gian đến ảnh đầu tiên xuất | ≤ 3 phút (người mới) |
| Tỉ lệ mở tooltip dài / phiên | theo dõi (opt-in) |
| Tỉ lệ đổi ngôn ngữ VI ↔ EN thành công | 100%, không restart |

## 6. Lỗi & trường hợp biên
- Không có GPU: vẫn tiếp tục, ghi chú hiệu năng; AI tắt các tính năng nặng.
- Mất mạng khi tải model AI: cho dùng offline với tính năng cơ bản, thử lại sau.
- Màn hình nhỏ (1366×768): thu gọn panel, coach mark không che control.
