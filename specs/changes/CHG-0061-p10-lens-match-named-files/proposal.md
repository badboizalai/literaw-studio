---
id: CHG-0061
title: Tỉ lệ khớp lens — báo cáo riêng tệp có tên lens và tệp chỉ có mã số (REQ-P10-02, AC-P10-02)
spec: SPEC-P10
status: Approved
owner: Imaging Lead
---
# CHG-0061 — AC-P10-02 không đạt được 80 % khi 21/105 tệp chỉ ghi mã số lens

> **Duyệt 2026-12-25:** phiên chính duyệt theo ủy quyền của chủ dự án theo đúng đề xuất (giữ nguyên ngưỡng 80 % và 2 %; luôn báo cáo kèm con số toàn bộ 82/105).

## Vì sao
AC-P10-02 đòi khớp đúng ≥ 80 % trên các cặp có trong DB của LENS-SET (105 cặp). Sau khi sửa cách so tên trong `matcher.rs`:

| Nhóm | Trước | Sau | Tệp chỉ có mã số | Đúng / tệp có tên |
|---|---|---|---|---|
| canon | 16/17 | 16/17 | 1 | 16/16 |
| dng | 2/7 | 3/7 | 4 | 3/3 |
| fuji | 14/14 | 14/14 | 0 | 14/14 |
| nikon | 4/18 | 5/18 | 13 | 5/5 |
| olympus | 1/20 | 17/20 | 2 | 17/18 |
| panasonic | 8/15 | 15/15 | 0 | 15/15 |
| sony | 10/14 | 12/14 | 1 | 12/13 |
| **Tổng** | **55/105 = 52,4 %** | **82/105 = 78,1 %** | **21** | **82/84 = 97,6 %** |

Khớp sai: 0/139 trước và sau.

## Trần chính xác
- 21 cặp không có tên lens mà `literaw-raw` đọc được, chỉ có mã số: Nikon F 13, Pentax 4, Olympus E-3 và E-410, Sony A700, Canon 30D. Phiên chính đã quyết định **không** thêm bảng mã → tên từ exiftool, exiv2 hay nguồn tương tự (giấy phép, clean-room), và **không** suy bảng đó từ LENS-SET vì đây là bộ test. Các tệp này nhận "không có profile".
- Còn 84 tệp có tên: 84/105 = 80,0 %, tức phải đúng cả 84 thì mới chạm ngưỡng.
- Tên của E-450 là "OLYMPUS 14-42mm Lens", không ghi khẩu độ. Quy tắc "tiêu cự và khẩu độ phải khớp" loại tệp này. **Trần là 83/105 = 79,0 % < 80 %.**
- Tệp còn lại là NEX-6: EXIF ghi "E 60mm F2.8", lens thật là Sigma 60mm f/2.8 DN. Tên không nhắc tới Sigma, và "E …" là cách Sony đặt tên lens của chính mình. Nhận nó là đoán, nên để "không có profile".

## Đề xuất
### MODIFIED (áp sau khi duyệt)
- **REQ-P10-02**, câu cuối: "Trên bộ test (DEC-022, cặp có trong DB **và tệp có ghi tên lens**) tỉ lệ khớp đúng SHALL ≥ 80 % và khớp sai ≤ 2 % **trên cả bộ**. **Tệp chỉ có mã số lens SHALL cho 'không có profile'.**"
- **AC-P10-02**: "… Then khớp đúng ≥ 80 % trên cặp có trong DB **mà tệp có ghi tên lens**, khớp sai ≤ 2 % **trên cả bộ**; **tệp chỉ có mã số và** cặp không có trong DB ⇒ 'không có profile' (không đoán). **Báo cáo SHALL ghi riêng số tệp chỉ có mã số và tỉ lệ trên toàn bộ cặp có trong DB.**"
- Ngưỡng 80 % và 2 % giữ nguyên.

### Giữ cho chỉ số trung thực
- Thêm cột `has_name` vào `testdata/optics/lens_set.csv`, chốt tay 21 tệp `no`. Test **không** suy cột này từ kết quả của `literaw-raw`: nếu sau này parser đọc hỏng tên lens thì tệp đó vẫn nằm trong mẫu số và tính là trượt.
- Job nightly in ba số: có tên 82/84, chỉ có mã số 21, toàn bộ 82/105. Tài liệu cho người dùng nêu con số toàn bộ, không chỉ 97,6 %.

## Phương án đã loại
| Phương án | Lý do |
|---|---|
| Hạ ngưỡng xuống 78 % | Che mất nguyên nhân; ngưỡng chạy theo kết quả đo |
| Bỏ 21 tệp khỏi LENS-SET | Mất bằng chứng về nhóm máy không được hỗ trợ |
| Bảng mã → tên | Đã quyết định không làm (xem trên) |
| Bỏ kiểm khẩu độ cho E-450, coi "E …" là Sigma | Đạt đúng 84/105 = 80,0 % nhưng là sửa riêng cho bộ test, tăng nguy cơ khớp sai |

## Tác động
- Người dùng: ảnh từ Nikon DSLR cũ, Pentax và vài máy đời đầu không tự có profile, phải chọn lens bằng tay. Trong LENS-SET, Nikon chỉ tự khớp 5/18.
- Mã sau khi duyệt: `lens_set.csv`, `tests/lens_set.rs`, `spec.md`; không đổi `matcher.rs`.

## Phần chưa chắc
- Danh sách từ hãng hay bỏ được viết sau khi xem các cặp trượt của LENS-SET, nên 97,6 % đo trên chính bộ dùng để chỉnh. Chưa có bộ RAW độc lập.
- Mẫu theo hãng nhỏ: Nikon có tên 5 tệp, DNG 3 tệp.
- Ý chưa đo: maker note của một số máy ghi dải tiêu cự và khẩu độ tối đa dạng số. Nếu trên mount chỉ một lens có đúng dải đó thì có thể khớp mà không cần bảng mã. Cần sửa SPEC-P01 và CHG riêng.

## Câu hỏi mở
- [x] Duyệt tách mẫu số theo `has_name` và giữ ngưỡng 80 % cho tệp có tên? → Đã duyệt 2026-12-25 (phiên chính theo ủy quyền của chủ dự án; giữ ngưỡng 80 % và 2 %, luôn báo cáo kèm con số toàn bộ).
