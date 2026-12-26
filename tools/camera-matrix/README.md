# Sinh bảng máy ảnh

Khởi tạo submodule `third_party/libraw`. Cần Node.js 22 và bộ tiền xử lý C `cpp`.

- Sinh lại bảng bằng `node tools/camera-matrix/generate.mjs`.
- Kiểm tra bảng bằng `node tools/camera-matrix/generate.mjs --check`.
- Chạy kiểm thử bằng `node --test tools/camera-matrix/generate.test.mjs`.

Khi có kết quả P01-core, dùng `--write passed-cameras.json` hoặc
`--check passed-cameras.json`. Tệp JSON là mảng tên máy ảnh đúng theo
danh sách LibRaw, bỏ ghi chú cuối trong ngoặc. Chỉ ghi tên máy có ít nhất
một mẫu RAW đã qua kiểm thử snapshot. Mỗi kết quả áp dụng cho mẫu và chế độ
RAW đã thử.
