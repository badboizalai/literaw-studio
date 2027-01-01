# 06 — Cấu trúc Sổ hướng dẫn trong ứng dụng

- **Mục đích**: Đặc tả sổ hướng dẫn tích hợp (tìm kiếm, liên kết sâu từ tooltip, đa ngôn ngữ) và mục lục đầy đủ.
- **Phạm vi**: Nội dung Markdown đóng gói, trình xem trong app, quy trình biên tập/dịch.
- **Chủ sở hữu**: UX Lead (technical writer) + Frontend.
- **Trạng thái**: Draft
- **Liên kết**: [03_TOOLTIP_SYSTEM_SPEC](03_TOOLTIP_SYSTEM_SPEC.md), [04_TOOLTIP_CONTENT_CATALOG](04_TOOLTIP_CONTENT_CATALOG.md), [user-guide/vi](user-guide/vi/00-gioi-thieu.md)

## 1. Kiến trúc
- Nội dung là các tệp **Markdown** đóng gói theo ngôn ngữ: nguồn ở `docs/05-ux/user-guide/{vi,en}/*.md`, bước build (`pnpm guide:build`) biên dịch sang `ui/public/guide/<locale>/{toc.json, pages/<file>.html, search-index.json}` + `ui/public/guide/{media/*.webp, recipes/*.json}` (CHG-0066).
- Mỗi tệp: đánh số `NN-ten.md` (bản `en/` dùng **cùng tên tệp và cùng anchor** với bản `vi/` — DEC-102, CHG-0066); heading có **anchor tường minh** `## Tiêu đề {#anchor}`.
- Front-matter mỗi tệp (`locale_status` tùy chọn, mặc định `done`):
```yaml
---
title: Chỉnh sửa cơ bản
order: 3
keywords: [phơi sáng, cân bằng trắng, tương phản]
locale_status: done # done | draft
---
```
- Build: biên dịch lúc build bằng **markdown-it** (`html:false` + allowlist, không parse Markdown và không chạy DOMPurify lúc chạy — DEC-102, CHG-0066) → `toc.json`, `pages/<file>.html`, `search-index.json`.
- Tìm kiếm: **MiniSearch** tuần tự hóa lúc build, chạy offline; bỏ dấu tiếng Việt qua `fold()` (`đ→d`, không phân biệt "mau sac"/"màu sắc"), hỗ trợ tiền tố và cụm từ; kết quả hiển thị đoạn trích và tô sáng; thời gian ≤ 100 ms p95 (DEC-102).
- **Liên kết sâu**: `guide://03-chinh-sua-co-ban#can-bang-trang` từ `guide_anchor` trong tooltip; điều hướng trong guide bằng link tương đối; nút Quay lại.
- **Dùng thử ngay**: cú pháp `[[try:edit.basic.temperature]]` trong Markdown tạo nút nhảy sang tool tương ứng và làm nổi bật.
- **Đa ngôn ngữ**: theo ngôn ngữ UI, đổi ngay; nếu thiếu bản dịch cho một tệp → hiển thị bản VI kèm nhãn "Chưa dịch".
- **Công thức (recipe)**: khối `> **Công thức:** ... {recipe=<id>}` tham chiếu `docs/05-ux/user-guide/recipes/<id>.json` (tên ở key `common.guide.recipe.<id>`, cũng là nhãn History) hiển thị dạng thẻ có nút **Áp dụng** (áp thông số vào ảnh hiện tại — CHG-0066).
- **Phiên bản**: hướng dẫn gắn với phiên bản app; cập nhật cùng bản cập nhật.
- **Truy cập**: F1, menu Trợ giúp > Sổ hướng dẫn, icon "?" trên panel, link từ tooltip dài.

## 2. Quy ước nội dung
- Tối đa 1500 từ/tệp; mỗi mục: Mục tiêu → Các bước → Mẹo → Lỗi thường gặp.
- Công thức ghi rõ "điểm xuất phát"; thông số có thể đổi theo ảnh.
- Ảnh minh họa đặt ở `docs/05-ux/user-guide/media/<tên>.webp` (build sao chép sang `ui/public/guide/media/`); mọi ảnh có alt text.
- Từ vựng thống nhất với tooltip catalog.

## 3. Mục lục đầy đủ
| File | Tiêu đề | Anchor chính |
|---|---|---|
| 00-gioi-thieu | Giới thiệu | `#ve-app`, `#ba-che-do`, `#nguyen-tac` |
| 01-bat-dau-nhanh | Bắt đầu nhanh (5 phút) | `#cai-dat`, `#anh-dau-tien`, `#doi-ngon-ngu` |
| 02-thu-vien-va-chon-anh | Thư viện & chọn ảnh | `#nhap-anh`, `#thu-vien`, `#chon-anh-nhanh` |
| 03-chinh-sua-co-ban | Chỉnh sửa cơ bản | `#che-do-su-dung`, `#profile-va-lut`, `#can-bang-trang`, `#tong`, `#chi-tiet-quang-hoc`, `#crop` |
| 04-mau-sac-hsl-color-grading | Màu sắc: Đường cong, HSL, Color grading | `#duong-cong`, `#hsl`, `#color-grading` |
| 05-mask-chinh-cuc-bo | Mask & chỉnh cục bộ | `#cac-loai-mask`, `#mask-ai`, `#cong-thuc-mask` |
| 06-retouch-da | Retouch da | `#xoa-vat-the`, `#lam-min-da`, `#da-nang-cao` |
| 07-tao-dang-khuon-mat-va-co-the | Tạo dáng mặt & cơ thể | `#mat-rang-moi`, `#liquify-mat`, `#dang-nguoi` |
| 08-hieu-ung-anh-sang-film | Hiệu ứng ánh sáng & film | `#hieu-ung`, `#look-phim` |
| 09-preset-va-ngu-canh | Preset & ngữ cảnh | `#preset`, `#ngu-canh`, `#canh-bao-lam-dep`, `#nhap-xmp-lut` |
| 10-xu-ly-hang-loat-va-xuat-anh | Hàng loạt & xuất ảnh | `#hang-loat`, `#xuat-anh` |
| 11-phim-tat | Phím tắt | `#bang-phim-tat` |
| 12-cau-hoi-thuong-gap | Câu hỏi thường gặp | `#faq-chung`, `#faq-loi` |
| 13-ai-va-quyen-rieng-tu | AI và quyền riêng tư | `#mo-hinh-ai`, `#tai-mo-hinh`, `#che-do-ngoai-tuyen`, `#chon-gpu-cho-ai`, `#giay-phep-mo-hinh` |

Bản `en/` dùng **cùng tên tệp và cùng anchor** với bảng `vi/` ở trên (không dùng tên cũ `en/01-quick-start`, `en/13-ai-and-privacy` — DEC-102, CHG-0066). Các `guide_anchor` trong `locales/*.json` phải khớp bảng trên (CI kiểm tra).

## 4. Quy trình biên tập & dịch
1. Viết bản VI (nguồn), review bởi Trend Curator + 2 beta tester.
2. Dịch EN sau khi VI ổn định; mỗi tệp có `locale_status: done|draft` (mặc định `done` — CHG-0066).
3. Cập nhật theo từng phiên bản; changelog hướng dẫn.
4. Thu thập phản hồi ngay trong guide ("Trang này có hữu ích không?") — opt-in *(hoãn sau v1 — CHG-0066)*.
5. Kiểm tra link chết, anchor tồn tại, ảnh có alt text (CI).

## 5. Tiêu chí nghiệm thu
| ID | Tiêu chí |
|---|---|
| AC-GD-01 | Tìm "mau da" ra được mục màu da (bỏ dấu) |
| AC-GD-02 | Mọi `guide_anchor` mở đúng heading |
| AC-GD-03 | Đổi ngôn ngữ giữ vị trí đọc |
| AC-GD-04 | Hoạt động offline hoàn toàn |
| AC-GD-05 | Nút "Áp dụng" công thức áp được và hoàn tác được |
