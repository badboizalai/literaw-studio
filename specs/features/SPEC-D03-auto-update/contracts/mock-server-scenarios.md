# Kịch bản mock update server `tools/update-mock` (SPEC-D03 REQ-D03-24)

Chạy: `cargo run -p update-mock -- --port 0 --scenario <id> --keys <dir> --log requests.jsonl` (in cổng thực tế ra stdout). Đổi kịch bản lúc chạy: `POST /__admin/scenario {id}`. Khoá minisign test và chứng chỉ Authenticode test **sinh trong job**, không commit. Mỗi request được ghi JSONL `{ts, method, path, headers}` để test kiểm định danh.

| ID kịch bản | Hành vi mock | Kỳ vọng client | TC |
|---|---|---|---|
| `valid` | 200 manifest bản mới, chữ ký đúng (khoá current), installer đã ký Authenticode test | `available` → tải → xác minh → `ready` | TC-INT-UPD-001, TC-E2E-UPD-001 |
| `none` | 204 | `up_to_date`, không UI | TC-INT-UPD-001 |
| `bad-signature` | chữ ký minisign của tệp khác | `E_UPDATE_SIGNATURE{minisign}`, tệp xoá | TC-INT-UPD-002 |
| `tampered-body` | đúng chữ ký nhưng đổi 1 byte installer | như trên | TC-INT-UPD-002 |
| `unknown-key` | ký bằng khoá không nhúng | `E_UPDATE_SIGNATURE{unknown_key}`, không tải | TC-INT-UPD-002 |
| `next-key` | ký bằng khoá `next` (xoay khoá) | hợp lệ | TC-INT-UPD-002 |
| `no-authenticode` | minisign đúng, installer không ký Authenticode | `E_UPDATE_SIGNATURE{authenticode}` | TC-INT-UPD-002 |
| `foreign-url` | `url` trỏ host khác `dl.` | `E_UPDATE_MANIFEST`, không tải | TC-INT-UPD-002 |
| `bad-schema` | thiếu `signature` / `version` sai định dạng | `E_UPDATE_MANIFEST` | TC-INT-UPD-002 |
| `oversize` | `size` > 2 × installer hiện hành | `E_UPDATE_MANIFEST{size}` | TC-INT-UPD-002 |
| `cut-40` | cắt kết nối ở 40 % lần đầu, hỗ trợ Range | tiếp tục bằng Range, thành công | TC-INT-UPD-003 |
| `cut-always` | luôn cắt | 3 lần thử rồi lỗi thử lại được; không thực thi `.part` | TC-INT-UPD-003 |
| `http-500`, `timeout-15s`, `dns-fail` | lỗi server/mạng | tự động: im lặng + log `info`; thủ công: lỗi thân thiện | TC-INT-UPD-004 |
| `downgrade` | manifest phiên bản thấp hơn hiện tại | `up_to_date` | TC-INT-UPD-005 |
| `major-2` | manifest 2.0.0 với license `max_major=1` | `needs_license_upgrade`, không tải | TC-INT-UPD-005 |
| `channel-split` | stable 1.0.3, beta 1.1.0-beta.2 theo đường dẫn | đúng bản theo kênh; không hạ cấp khi đổi kênh | TC-INT-UPD-006 |
| `rollout-10` | mô phỏng Worker: 200 nếu bucket < 10 | bucket ghi trong log đúng công thức | TC-INT-UPD-006 |
| `record-only` | ghi request, trả 204 | 0 request khi `auto_check=false`/Air-gapped; đúng 1 khi thủ công | TC-INT-UPD-007 |
| `valid-slow` | như `valid`, tải chậm 60 s | khi đang export: `Deferred`, không cài | TC-INT-UPD-011 |
| `portable` | như `valid` | portable: chỉ thông báo, 0 request tải | TC-INT-UPD-012 |
| `kill-switch` | chuyển `rollout_percent` 100 → 0 giữa chừng | sau TTL giả ≤ 5 phút: 204 | TC-INT-UPD-013 |
| `installer-fails` | installer test thoát mã 1 | bản cũ vẫn chạy, lỗi hiển thị | TC-E2E-UPD-002 |
| `rollback-offline` | mock tắt sau khi cập nhật | rollback từ kho `previous/` không cần mạng | TC-E2E-UPD-003 |

`TC-INT-UPD-015`: script `tools/update-mock/check-coverage.mjs` đối chiếu cột ID kịch bản ở bảng này với chuỗi `scenario("…")` trong test; thiếu → fail.
