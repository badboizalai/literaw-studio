# Ma trận kiểm thử installer (SPEC-D01 REQ-D01-22)

Môi trường: **CI** = `windows-latest` (Windows Server, có WebView2, tài khoản admin); **VM** = Hyper-V snapshot sạch ENV-VM-CLEAN: Win10 22H2, Win11 23H2, Win11 24H2 (DEC-134). Biến thể: **S** = setup chuẩn, **O** = offline-setup, **P** = portable. Ưu tiên P0 = chặn phát hành.

| TC | Kịch bản | Biến thể | OS / Môi trường | Tài khoản | Tự động? | Ưu tiên | Kỳ vọng |
|---|---|---|---|---|---|---|---|
| TC-E2E-PKG-001 | Cài mới per-user, mở app, đóng | S | VM ×3 + CI | Standard | VM: script; CI: có | P0 | Không UAC; app mở; ≤ 30 s |
| TC-E2E-PKG-001 | Cài per-machine `/ALLUSERS` | S | VM Win11 24H2 | Admin | script | P1 | Cài ở `%ProgramFiles%`; Standard User khác mở được |
| TC-E2E-PKG-002 | Ngôn ngữ installer vi/en | S | VM Win11 (vi-VN, en-US) | Standard | thủ công + ảnh chụp | P1 | Chọn sẵn vi; chuỗi tuỳ biến đúng ngôn ngữ |
| TC-E2E-PKG-003 | Thiếu WebView2 + có mạng | S | VM Win10 22H2 (gỡ WebView2) | Standard | script | P0 | Bootstrapper cài; app mở |
| TC-E2E-PKG-003 | Thiếu WebView2 + offline | S | VM Win10 22H2 offline | Standard | script | P0 | Mã 3, thông báo vi/en, `$INSTDIR` không tồn tại |
| TC-E2E-PKG-003 | Thiếu WebView2 + offline | O | VM Win10 22H2 offline | Standard | script | P0 | Cài + mở app |
| TC-E2E-PKG-003 | Portable khi thiếu WebView2 | P | VM Win10 22H2 | Standard | script | P1 | MessageBox, mã 3, `crash/` trống |
| TC-E2E-PKG-004 | Nâng cấp N-1 → N, N-2 → N | S | VM Win11 24H2 + CI | Standard | script | P0 | Giữ settings/preset/license/cache/FileAssoc (sha256) |
| TC-E2E-PKG-004 | Hạ cấp N → N-1 im lặng | S | CI | Admin | có | P1 | Mã 2, N giữ nguyên |
| TC-E2E-PKG-005 | "Open with" RAW, không chiếm mặc định, không `.xmp` | S | VM Win11 23H2 | Standard | script (chụp registry) | P0 | `UserChoice`/`(Default)` không đổi; LiteRAW trong Open with |
| TC-E2E-PKG-005 | `/NOASSOC` + nhớ lựa chọn khi nâng cấp | S | CI | Admin | có | P1 | Không khoá ProgID; nâng cấp không hỏi lại |
| TC-E2E-PKG-005 | Double-click khi app đang chạy | S | VM Win11 24H2 | Standard | thủ công | P1 | 1 cửa sổ; ảnh mở ≤ 2 s |
| TC-E2E-PKG-006 | Gỡ tương tác (Có/Không xoá dữ liệu) và gỡ `/S` | S | VM ×3 | Standard | script | P0 | Registry sạch; ảnh/sidecar/license/settings còn |
| TC-E2E-PKG-007 | App đang chạy khi cài/gỡ; `/S /D=` Unicode; bảng mã thoát | S | CI + VM Win11 | Admin/Standard | có | P1 | Không ghi đè tệp khoá; mã đúng `installer-cli.md` |
| TC-E2E-PKG-008 | Portable: dữ liệu trong `.\data\`, không registry/AppData; updater chỉ thông báo | P | VM Win11 24H2 + CI | Standard | script (diff registry + AppData) | P0 | Không có khoá/thư mục ngoài `.\data\` |
| TC-E2E-PKG-009 | Tên tài khoản có dấu, thư mục cài `D:\Phần mềm\…`, ảnh ở `D:\Ảnh cưới\…` | S, P | VM Win11 (ổ D:) + CI | Standard | script | P0 | Cài/chạy/mở/gỡ thành công |
| TC-E2E-PKG-010 | Tổng hợp RC: chạy toàn bộ bảng, xuất JSON, ký verification | S, O, P | tất cả | — | bán tự động | P0 | 0 hàng P0 fail |
| (thêm) | AV phổ biến VN (Defender, Kaspersky, BKAV, Avast) không chặn/cô lập | S, P | VM Win11 | Standard | thủ công | P1 | Ghi kết quả; phụ thuộc chữ ký D02 |
| (thêm) | SmartScreen | S | VM Win11 | Standard | thủ công | P1 | Ghi kết quả (SPEC-D02 sở hữu tiêu chí) |

Hàng cùng mã TC là các biến thể của một ca; kết quả ghi theo từng hàng trong `verification.md`.
