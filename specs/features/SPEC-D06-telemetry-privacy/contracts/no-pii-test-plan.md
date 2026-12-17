# Đặc tả bộ test "không PII trong payload" — SPEC-D06

> Mục tiêu (spec map): **Unit: no PII payload**. Bộ này viết **trước** mã `track_*`/`CrashUploader` (T-D06-01) và chạy trong `pr.yml`. Không phụ thuộc mạng; integration dùng mock + proxy đếm.

## 1. Định nghĩa PII / dữ liệu cấm (REQ-D06-08)
| Nhóm | Ví dụ | Kiểm bằng |
|---|---|---|
| Dữ liệu ảnh | byte pixel, thumbnail, histogram, preview, mask, landmark, embedding | kiểu: không type nào trong `privacy::*` chứa `Vec<u8>`/`f32` ngoài bucket; review |
| Đường dẫn/tên tệp | `C:\Users\Hạnh\Pictures\Cưới\Chị Lan.ARW`, UNC, POSIX, `IMG_0001.RAF` | mẫu F06 `redaction-rules.md` §3 + Aho-Corasick tên tệp gần đây |
| Metadata ảnh | EXIF GPS, serial thân máy/ống kính, tên chủ sở hữu, model máy cụ thể | không thuộc tính tương ứng trong schema; corpus |
| Định danh người/máy | username, COMPUTERNAME, email, IP, MAC, `MachineGuid` | mẫu + giá trị runtime |
| Định danh mua hàng | `lid`, `machine_hash`, mã đơn hàng, chuỗi `LRL1.`/`LRT1.` | giá trị runtime + regex tiền tố |
| Nội dung người dùng | tên preset tự tạo, tên ngữ cảnh tự tạo, giá trị slider, chuỗi tìm kiếm | không thuộc tính; `PresetId::UserDefined` |
| Bí mật cục bộ | `install_id_salt`, khóa HMAC trial | giá trị runtime (hex) |

## 2. Ca kiểm (ánh xạ TC)
| TC | Loại | Nội dung | Kỳ vọng |
|---|---|---|---|
| TC-UNIT-TEL-001 | unit | `Settings::default().privacy` và mọi profile build (dev/beta/prod, mọi env var `LITERAW_*`) | `telemetry=false`, `crash_reports=false`; grep mã nguồn không có `telemetry: true`/`crash_reports: true` ngoài `tests/` |
| TC-UNIT-TEL-003 | property (10 000) | Gọi mọi `track_*` với đầu vào sinh từ corpus PII (§3) trộn ngẫu nhiên | JSON mỗi sự kiện hợp lệ schema; không chứa bất kỳ chuỗi con ≥ 3 ký tự nào của đầu vào PII |
| TC-UNIT-TEL-004 | tĩnh | Duyệt `telemetry-event.schema.json` | mọi node `type: string` có `enum`/`const`/`pattern` thuộc allowlist (uuid, semver, tool_id, preset_id, error_code, model); `tool_id` runtime ∈ `ToolId::ALL` |
| TC-UNIT-TEL-005 | unit | `PiiGuard::check(batch_bytes, &runtime)` với 30 lô chèn PII (mỗi nhóm §1) và 30 lô sạch | 30/30 bị chặn, 30/30 qua; log `warn` không chứa giá trị trùng |
| TC-UNIT-TEL-006 | unit | `TelemetryId` | UUIDv4; xoay 90 ngày; không phụ thuộc `lid`/`machine_hash` |
| TC-INT-TEL-001 | integration | Phiên 10 phút, consent tắt, proxy ghi | 0 kết nối tới host Sentry/`t.`; 0 tệp outbox |
| TC-INT-TEL-004 | integration | Crash envelope tới mock Sentry | không `user`, không `server_name`, không IP, không `.dmp` khi chưa tick; PII scan body = 0 |
| TC-INT-TEL-006 | integration | So hash nội dung trang minh bạch với body lô kế tiếp | bằng nhau |

## 3. Corpus PII (`tests/fixtures/pii_corpus.txt`, UTF-8 NFC + NFD)
- Đường dẫn: `C:\Users\Hạnh\Pictures\Cưới 2026\Chị Lan.ARW`, `D:\Khach\Studio Mai\IMG_0001.RAF`, `\\nas01\khach\x.NEF`, `/home/minh/anh/a.CR3`, `\\?\C:\…` > 260 ký tự.
- Người: `Nguyễn Thị Hạnh`, `lan.nguyen@example.com`, `+84 912 345 678`, `192.168.1.5`, `fe80::1`.
- Máy ảnh: `X-T5`, serial `1234567`, `Lens SN 98765`, GPS `10.7769,106.7009`.
- Mua hàng: license V1 và token V4 trong `SPEC-D04 contracts/test-vectors.md`, `machine_hash` `TS62DY2G5XLZKZB6W35ONI54UC`.
- Nội dung: tên preset `Da Lan cưới 12/2026`, giá trị `exposure=+0.73`.

## 4. Danh sách hiển thị cho người dùng (nguồn nội dung `common.privacy.send_list` / `never_send_list`)
- **Gửi (chỉ khi bạn bật):** báo lỗi — phiên bản app, Windows build, hãng GPU/driver, mã lỗi, dấu vết ngăn xếp đã che, 50 dòng nhật ký đã che; thống kê — tên tính năng đã dùng (danh mục cố định), thời gian xử lý theo khoảng, hãng máy ảnh/định dạng tệp, cấu hình máy theo khoảng, ngôn ngữ; một mã ngẫu nhiên đổi mỗi 90 ngày.
- **Không bao giờ gửi:** ảnh, thumbnail, dữ liệu khuôn mặt, tên tệp, đường dẫn, vị trí GPS/EXIF, số serial, tên/email, mã license, giá trị chỉnh sửa, tên preset của bạn.
