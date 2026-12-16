# Quy tắc che PII — SPEC-F06 (rules_version = 1)

## 1. Nguyên tắc
1. Che **khi ghi** (lớp 1: `PathField`/`Redacted` tại call site) và **khi ghi/đóng gói** (lớp 2: regex trên văn bản).
2. Hash ổn định trong một cài đặt (salt 16 byte cục bộ, không gửi) → cùng thư mục luôn ra cùng `<h:…>`, giúp đọc log mà không lộ tên.
3. Giữ phần mở rộng tệp (`.ARW`, `.RAF`) vì cần cho chẩn đoán định dạng; không giữ tên.
4. Không che: mã lỗi, tên module/crate, phiên bản, model GPU/driver, mã exception.

## 2. Bảng biến đổi
| Đầu vào | Đầu ra |
|---|---|
| `C:\Users\Hạnh\Pictures\Cưới 2026\Chị Lan.ARW` | `~\<h:3f1a9c02>\<h:77b0e1d4>\<h:a0c4e9f1>.ARW` |
| `D:\Khach\Studio Mai\IMG_0001.RAF.literaw.json` | `D:\<h:…>\<h:…>\<h:…>.literaw.json` |
| `\\nas01\khach\x.NEF` | `\\<h:…>\<h:…>\<h:…>.NEF` |
| `/home/minh/anh/a.CR3` (WSL dev) | `~/<h:…>/<h:…>.CR3` |
| `\\?\C:\…` (long path) | bỏ tiền tố `\\?\` rồi áp như trên |
| `lan.nguyen@example.com` | `<redacted:email>` |
| `192.168.1.5`, `fe80::1` | `<redacted:ip>` |
| Tên đăng nhập Windows xuất hiện tự do (`Hạnh`) | `<redacted:user>` |
| Mã nguồn `crates/literaw-raw/src/lib.rs:42` | giữ nguyên (đường dẫn tương đối của repo) |

## 3. Mẫu kiểm "PII scan" (dùng trong test & bước cuối gói chẩn đoán — phải 0 kết quả)
- `(?i)\b[a-z]:\\(?!<h:)` — ổ đĩa theo sau bởi thành phần chưa che
- `\\\\(?!<h:)[^\\\s]+` — UNC chưa che
- `/(home|Users|mnt/[a-z])/(?!<h:)` — POSIX chưa che
- `[\w.+-]+@[\w-]+\.[\w.]+` — email
- `\b(\d{1,3}\.){3}\d{1,3}\b` — IPv4 (trừ phiên bản dạng `1.2.3.4` trong trường `version`/`driver` — whitelist theo key)
- Danh sách tên người dùng hệ thống hiện tại + tên thư mục home

## 4. Kiểm thử
- TC-UNIT-LOG-001: bảng §2 (ví dụ cố định, gồm Unicode NFC/NFD tiếng Việt, khoảng trắng, > 260 ký tự).
- TC-UNIT-LOG-002: proptest — đường dẫn ngẫu nhiên (1–12 thành phần, Unicode, khoảng trắng) → sau che, không thành phần gốc nào dài ≥ 3 ký tự xuất hiện; phần mở rộng giữ nguyên; hàm tất định với cùng salt.
- TC-INT-LOG-004: chạy §3 trên toàn bộ zip → 0.
