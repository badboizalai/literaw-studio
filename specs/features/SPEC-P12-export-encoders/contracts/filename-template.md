# Mẫu tên tệp xuất (SPEC-P12)

| Mục | Nội dung |
|---|---|
| Liên quan | BR-018, BR-019, FR-143, US-083, REQ-P12-15, REQ-P12-16, `export_types.rs` (`NameGenerator`) |
| Trạng thái | Approved (CHG-0021) |

## 1. Ngữ pháp
```
template := (literal | token)+
token    := "{" name (":" arg)? "}"
literal  := mọi ký tự trừ "{" "}"; "{{" và "}}" là dấu ngoặc thật
```
| Token | Đối số | Giá trị | Ví dụ |
|---|---|---|---|
| `{original}` | — | tên tệp gốc không phần mở rộng | `DSC01234` |
| `{date:<fmt>}` | `yyyy`, `yy`, `MM`, `dd`, `HH`, `mm`, `ss` và ký tự khác giữ nguyên; mặc định `yyyyMMdd` | ngày chụp (giờ địa phương máy), không có → mtime | `{date:yyyy-MM-dd}` → `2026-12-16` |
| `{seq:<0…>}` | chuỗi số 0, độ dài = độ rộng tối thiểu; mặc định `000` | thứ tự trong job, bắt đầu 1, tràn thì không cắt | `{seq:0000}` → `0007`; ảnh 12.000 → `12000` |
| `{camera}` | — | `Model` (bỏ `Make` nếu Model đã chứa Make) | `ILCE-7M4` |
| `{preset}` | — | tên preset xuất (dựng sẵn: chuỗi theo locale hiện tại) | `Web` |
| `{rating}` | — | 0–5 | `4` |
Bí danh (DEC-048, Q-P12-05 đã chốt): `{name}` ≡ `{original}`, `{seq:N}` (N là số) ≡ `{seq:` + N chữ số 0 + `}` (vd. `{name}_{seq:3}` ≡ `{original}_{seq:000}`, khớp tooltip `export.file.naming`). Token tự do (`{lớp}`, `{text:…}`) không hỗ trợ ở 1.0 (v1.x) → `unknown_token`.
Token lạ hoặc thiếu `}` → `Violation{path:"/filenameTemplate", reason:"unknown_token"|"unbalanced"}`.

## 2. Làm sạch (theo thứ tự)
1. Thay `\ / : * ? " < > |` và ký tự U+0000–U+001F bằng `_` (trong giá trị token **và** literal).
2. Chuẩn hóa Unicode NFC.
3. Bỏ khoảng trắng và dấu `.` ở cuối tên (Windows).
4. Tên trống → `_`.
5. Tên (không phần mở rộng, không phân biệt hoa thường) thuộc `CON, PRN, AUX, NUL, COM1–COM9, LPT1–LPT9` → thêm `_` ở cuối.
6. Độ dài: `len(thư mục đích) + 1 + len(tên) + len(hậu tố xung đột tối đa "-9999") + len(".ext")` ≤ 240 ký tự UTF-16; nếu vượt, cắt phần sinh từ `{original}` từ cuối (không cắt giữa cặp surrogate); nếu vẫn vượt (thư mục quá dài) → lỗi `E_INVALID_ARG{reason:"path_too_long"}` trước khi bắt đầu.
7. Phần mở rộng theo định dạng, chữ thường: `.jpg`, `.tif`, `.png`, `.avif`.

## 3. Xung đột (REQ-P12-16)
- Tập "đã dùng" = tệp tồn tại trong thư mục đích (so sánh không phân biệt hoa thường, sau NFC) ∪ tên đã cấp cho ảnh khác trong cùng job.
- `rename`: thử `name-1.ext`, `name-2.ext`, … tới `-9999` (sau đó lỗi `E_INVALID_ARG{reason:"name_exhausted"}`).
- `skip`: ảnh vào `summary.skipped`.
- `ask`: tạm dừng job (`job://paused{jobId, reason:'conflict'}`), UI lấy `{imageId, candidateName}` (tên tệp — không đường dẫn) qua `exp_pending_prompt` (không qua event — DEC-049, REQ-P12-28); lựa chọn `overwrite` chỉ áp dụng cho tệp đã tồn tại trên đĩa, không cho 2 ảnh cùng job (luôn rename).
- Kiểm tồn tại lặp lại ngay trước `commit` (tránh race với ứng dụng khác); ghi đè dùng rename thay thế nguyên tử.

## 4. Ví dụ kiểm thử (trích, đầy đủ ở TC-UNIT-EXP-004)
| Mẫu | Ngữ cảnh | Kết quả |
|---|---|---|
| `{original}` | `DSC0001.ARW` | `DSC0001.jpg` |
| `Cuoi_{date}_{seq:000}` | 2026-12-16, seq 7 | `Cuoi_20261216_007.jpg` |
| `{camera}/{original}` | Model `X-T5` | `X-T5_DSC0001.jpg` (`/` → `_`) |
| `CON` | — | `CON_.jpg` |
| `Lớp 12A1 {seq:00}` (NFD) | seq 3 | `Lớp 12A1 03.jpg` (NFC) |
