# Mock cập nhật SPEC-D03

Cài `minisign` vào PATH. Chạy mock trên loopback và đọc cổng thực tế từ dòng đầu stdout.

```sh
cargo run -p update-mock -- --port 0 --scenario valid --keys target/update-keys --log target/update-requests.jsonl
curl "http://127.0.0.1:$PORT/v1/stable/windows-x86_64/1.0.0"
curl -X POST "http://127.0.0.1:$PORT/__admin/scenario" -d '{"id":"cut-40"}'
node tools/update-mock/check-coverage.mjs
```

- `--list-scenarios` in danh sách ID. `--version` đổi bản cập nhật mặc định (`1.0.3`). Các kịch bản như `channel-split` dùng phiên bản cố định theo contract.
- Mock ghi từng request vào tệp JSONL mới với `ts` là Unix epoch theo mili giây. Tên header là chữ thường. Giá trị là mảng để giữ các header lặp.
- `cut-40` cắt lần tải hợp lệ đầu tiên sau mỗi lần chọn kịch bản. `cut-always` cắt mỗi lần tải. `--cut-percent` đổi tỷ lệ mặc định 40%. Range hỗ trợ một khoảng byte mỗi request. Khoảng sai hoặc ngoài tệp trả 416.
- `valid-slow` chờ 60 giây trước khi trả installer. `timeout-15s` chờ 15 giây trước khi trả HTTP 500 để test dùng timeout ngắn hơn. Với `dns-fail`, cấu hình client dùng hostname dành riêng `update-mock.invalid` trong `endpoint` của phản hồi admin (hoặc URL trên stderr khi chọn qua CLI). Giữ URL loopback sẽ nhận 503.
- `kill-switch` bắt đầu ở rollout 100%. Chọn lại cùng ID qua admin để đổi sang 0%. Khởi động với `rollback-offline` phục vụ bản cập nhật trước. Sau khi nâng cấp, POST ID đó để dừng server và kiểm rollback offline.
- Fixture mặc định là dữ liệu thử HTTP. Job Windows truyền `--fixtures <dir>` với `installer.exe` đã ký Authenticode bằng chứng chỉ test. Dùng `installer-unsigned.exe` cho bản PE chưa ký và `installer-fails.exe` cho kịch bản cài lỗi. Có thể biên dịch `installer-fails.c` thành exe rồi ký Authenticode trong job. Mock ký minisign trên byte sau khi job hoàn tất ký Authenticode.

Mock tự sinh khoá minisign thử nghiệm trong thư mục tạm và xuất `current.pub`, `next.pub` cùng bản base64 `*.pub.b64` cho Tauri. Job cần khoá trước khi build app có thể tạo `current.key` và `current.pub` (tương tự cho `next`) trong thư mục `--keys` bằng `minisign -G -W -s current.key -p current.pub`. Dùng thư mục riêng của job và chỉ nhúng public key current/next vào app. Mock tự sinh khoá lạ cho `unknown-key` mỗi lần chạy.
