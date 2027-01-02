# Đặc tả bộ test "không PII trong payload" — SPEC-D06

> Mục tiêu (spec map): **Unit: no PII payload**. Bộ này viết **trước** mã gửi (T-D06-01) và chạy trong `pr.yml`. Không phụ thuộc mạng; integration dùng mock loopback + proxy đếm. v1 chỉ có payload báo lỗi và tín hiệu phiên (CHG-0110).

## 1. Định nghĩa PII / dữ liệu cấm (REQ-D06-08)
| Nhóm | Ví dụ | Kiểm bằng |
|---|---|---|
| Dữ liệu ảnh | byte pixel, thumbnail, histogram, preview, mask, landmark, embedding | envelope chỉ nhận trường của `crash-report.schema.json` (F06); review |
| Đường dẫn/tên tệp | `C:\Users\Hạnh\Pictures\Cưới\Chị Lan.ARW`, UNC, POSIX, `IMG_0001.RAF` | mẫu F06 `redaction-rules.md` §3 + tên 200 tệp mới nhất trong thư viện |
| Mã băm đường dẫn | `<h:3f1a9c02>` | thay bằng `<h:0>` trước khi gửi |
| Metadata ảnh | EXIF GPS, serial thân máy/ống kính, tên chủ sở hữu | không có trường; corpus |
| Định danh người/máy | username, COMPUTERNAME, email, IP, MAC, `MachineGuid` | mẫu + giá trị runtime |
| Định danh mua hàng | `lid`, `machine_hash`, mã đơn hàng, chuỗi `LRL1.`/`LRT1.` | giá trị runtime (khi D04 có) + regex tiền tố |
| Nội dung người dùng | tên preset tự tạo, tên ngữ cảnh tự tạo, giá trị slider, chuỗi tìm kiếm | không có trường; corpus qua bộ che F06 |

Giới hạn đã biết: tên riêng lạ nằm trong thông điệp panic hoặc dòng log không khớp mẫu nào thì không bắt được. Bù lại, người dùng xem toàn văn trước khi bấm gửi (REQ-D06-13, -17).

## 2. Ca kiểm (ánh xạ TC)
| TC | Loại | Nội dung | Kỳ vọng |
|---|---|---|---|
| TC-UNIT-TEL-001 | unit | `Settings::default().privacy`, mọi profile build, mọi env var `LITERAW_*`, `settings.json` sửa tay | `telemetry=false`, `crash_reports=false`; không có hiệu lực khi thiếu `consent_version`; grep mã nguồn không có `telemetry: true`/`crash_reports: true` ngoài test |
| TC-UNIT-TEL-005 | unit + property (10 000) | `PiiGuard::check` với 30 báo cáo chèn PII (mỗi nhóm §1) và 30 báo cáo sạch (có version/driver dạng IPv4); báo cáo sinh từ corpus §3 đi qua bộ che F06; minidump giả có giá trị UTF-8 và UTF-16LE | 30/30 bị chặn, 30/30 qua; log `warn` không chứa giá trị trùng; không còn chuỗi đầu vào ≥ 3 ký tự; minidump giữ nguyên độ dài |
| TC-INT-TEL-001 | integration | Luồng log/crash, đồng ý tắt, proxy đếm (mở rộng `no_network.rs`) | 0 kết nối; 0 tệp outbox; client chưa khởi tạo |
| TC-INT-TEL-004 | integration | Crash envelope tới mock Sentry | không `user`, không `server_name`, không IP, không attachment khi chưa tick; PII scan phần JSON = 0 |
| TC-INT-TEL-005 | integration | Tín hiệu phiên | không `did`, không `sid`; `started` tròn giờ |
| TC-INT-TEL-006 | integration | So hash nội dung xem trước với phần JSON mock nhận | bằng nhau |

**Hoãn sau v1** (cùng danh mục sự kiện):

| TC | Loại | Nội dung | Kỳ vọng |
|---|---|---|---|
| TC-UNIT-TEL-003 | property (10 000) | Gọi mọi `track_*` với đầu vào sinh từ corpus PII | JSON mỗi sự kiện hợp lệ schema; không chứa chuỗi con ≥ 3 ký tự nào của đầu vào |
| TC-UNIT-TEL-004 | tĩnh | Duyệt `telemetry-event.schema.json` | mọi node `type: string` có `enum`/`const`/`pattern` thuộc allowlist |
| TC-UNIT-TEL-006 | unit | `TelemetryId` | UUIDv4; xoay 90 ngày; không phụ thuộc `lid`/`machine_hash` |
| TC-INT-TEL-008 | integration | Gom lô ≤ 1/giờ | ≤ 200 sự kiện/lô, gzip |

## 3. Corpus PII (`tests/fixtures/pii_corpus.txt`, UTF-8 NFC + NFD, dữ liệu bịa)
- Đường dẫn: `C:\Users\Hạnh\Pictures\Cưới 2026\Chị Lan.ARW`, `D:\Khach\Studio Mai\IMG_0001.RAF`, `\\nas01\khach\x.NEF`, `/home/minh/anh/a.CR3`, `\\?\C:\…` > 260 ký tự.
- Người: `Nguyễn Thị Hạnh`, `lan.nguyen@example.com`, `192.168.1.5`, `fe80::1`.
- Máy ảnh: serial `1234567`, `Lens SN 98765`, GPS `10.7769,106.7009`.
- Mua hàng: license V1 và token V4 trong `SPEC-D04 contracts/test-vectors.md`, `machine_hash` `TS62DY2G5XLZKZB6W35ONI54UC`.
- Nội dung: tên preset `Da Lan cưới 12/2026`, giá trị `exposure=+0.73`.

Proptest chỉ khẳng định với nhóm mà bộ che F06 và `PiiGuard` có mẫu hoặc giá trị runtime (đường dẫn, email, IP, username, tên tệp trong thư viện, `lid`, `machine_hash`); các nhóm còn lại kiểm bằng "không có trường tương ứng".

## 4. Danh sách hiển thị cho người dùng (nguồn nội dung `common.privacy.send_list` / `never_send_list`)
- **Gửi (chỉ khi bạn bật và bấm Gửi):** báo lỗi — phiên bản app, hệ điều hành, CPU, mức RAM, tên GPU và phiên bản driver, ngôn ngữ, mã lỗi, dấu vết ngăn xếp đã che, 50 dòng nhật ký đã che; tệp minidump nếu bạn tick riêng. **Tự gửi khi bạn bật:** phiên trước đóng bình thường hay bị lỗi, kèm phiên bản app, không có mã định danh.
- **Không bao giờ gửi:** ảnh, thumbnail, dữ liệu khuôn mặt, tên tệp, đường dẫn, vị trí GPS/EXIF, số serial, tên/email, mã license, giá trị chỉnh sửa, tên preset của bạn.
- Câu cảnh báo minidump phải nói rõ: tệp chứa một phần bộ nhớ của app; LiteRAW đã xóa tên và đường dẫn đã biết nhưng không bảo đảm xóa hết.
