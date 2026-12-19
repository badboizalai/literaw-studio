---
id: CONSTITUTION
version: 0.1
status: Draft
owner: Tech Lead + PM
---
# Hiến chương dự án LiteRAW Studio

Mọi spec, plan, task và PR PHẢI tuân thủ. Sửa hiến chương cần ADR + duyệt của PM và Tech Lead. Mâu thuẫn với PROJECT_BRIEF → báo, không tự quyết. Từ khóa SHALL/MUST = bắt buộc.

## Điều 1 — Offline-first & riêng tư
1.1 Mọi chức năng cốt lõi (mở, chỉnh, retouch, export) SHALL chạy không cần mạng, kể cả AI (model đóng gói hoặc tải một lần có chủ đích).
1.2 Chỉ các dịch vụ tùy chọn được phép dùng mạng: auto-update, kích hoạt license, crash report, telemetry, marketplace (v2). Telemetry/crash là **opt-in**, mặc định tắt, nội dung hiển thị minh bạch, không gửi ảnh/metadata ảnh/đường dẫn.
1.3 Ảnh của người dùng không rời máy. Không xử lý ảnh trên cloud.
1.4 Log không chứa đường dẫn đầy đủ hay dữ liệu cá nhân khi gửi đi.

## Điều 2 — Không phá hủy
2.1 File gốc SHALL không bao giờ bị sửa/ghi đè bởi thao tác chỉnh; mọi chỉnh sửa lưu ở sidecar `.literaw.json` (schema có version, có migration).
2.2 Xóa/di chuyển file đi qua thùng rác hệ thống/xác nhận; export không ghi đè mặc định.
2.3 Ghi sidecar nguyên tử (ghi tạm + rename); phục hồi được sau crash. Undo/snapshot không mất dữ liệu.

## Điều 3 — Ngân sách hiệu năng (NFR là ràng buộc cứng)
3.1 RAM idle < 400 MB; mở RAW hiển thị preview < 1.5 s; các ngân sách chi tiết trong 02_NFR.md SHALL được biến thành benchmark CI.
3.2 Thao tác kéo slider phản hồi tương tác (mục tiêu ≥ 30 fps preview) trên cấu hình tối thiểu đã chốt.
3.3 Hồi quy hiệu năng > 10% so với baseline chặn merge trừ khi có ngoại lệ được duyệt bằng ADR.
3.4 Giao diện không bao giờ bị treo bởi tác vụ nặng: xử lý ở worker, có hủy và tiến trình.

## Điều 4 — Chính xác màu
4.1 Pipeline xử lý bằng float tuyến tính, scene-referred; chuyển không gian màu tường minh (camera → working → output); soft-proof/ICC đúng.
4.2 Mọi thuật toán ảnh có golden image (ΔE2000, SSIM) và tham chiếu CPU để so sánh với GPU.
4.3 Không clip ngầm; gamut mapping có chủ đích và được ghi trong spec.
4.4 Cập nhật golden cần người duyệt (Imaging/Color Scientist).

## Điều 5 — i18n: không chuỗi hardcode
5.1 Mọi chuỗi hiển thị cho người dùng (UI, tooltip, lỗi, hướng dẫn, preset name) SHALL nằm trong `locales/*.json` qua key; tiếng Việt là ngôn ngữ chuẩn, tiếng Anh đủ key trong cùng PR.
5.2 Đổi ngôn ngữ tức thì, không restart. Định dạng số/ngày/ đơn vị theo locale. Layout chịu được chuỗi dài hơn ≥ 40%.
5.3 Thêm ngôn ngữ mới (中文) không đòi hỏi sửa code ngoài thêm file locale + font.

## Điều 6 — Tooltip & hướng dẫn
6.1 Mỗi tool/control SHALL có tooltip chi tiết (tác dụng, khoảng giá trị, mẹo, phím tắt) và mục tương ứng trong sổ hướng dẫn. Thiếu key → CI fail.

## Điều 7 — Rào chắn thẩm mỹ ("đẹp chuẩn Á", không lố)
7.1 Mặc định của retouch/preset SHALL giữ kết cấu da tự nhiên; có giới hạn trên cho làm mịn, liquify, whitening, đổi dáng; mức mạnh phải do người dùng chủ động tăng.
7.2 Preset/look phải gắn ngữ cảnh (chân dung, cưới, kỷ yếu, studio, du lịch…) và được Trend Curator + UX duyệt; mô tả trung thực, không hứa "chuẩn ai".
7.3 Mọi retouch có "so sánh trước/sau" và hoàn tác một chạm; hiển thị cường độ.
7.4 Không có tính năng thay đổi cơ thể/khuôn mặt tự động mà không có xác nhận của người dùng; tôn trọng đa dạng màu da (kiểm thử trên tập đa dạng).

## Điều 8 — License gate
8.1 Mọi dependency (crate, npm, model AI, font, LUT, ảnh mẫu) SHALL có license cho phép phân phối thương mại đóng gói; kiểm bằng cargo-deny + manifest model/font/asset.
8.2 Cấm GPL/AGPL liên kết vào binary; LGPL chỉ khi tuân thủ (liên kết động/ thông báo) và có ADR. LibRaw: dùng theo LGPL/CDDL lựa chọn đã duyệt trong ADR.
8.3 Model AI không có license thương mại rõ ràng → không được đưa vào bản phát hành.
8.4 Có file THIRD_PARTY_NOTICES sinh tự động và kèm installer.

## Điều 9 — Clean-room / REA
9.1 Không sao chép mã/thuật toán độc quyền hoặc mã có license không tương thích. Chỉ dùng công khai: bài báo, spec, mã license cho phép.
9.2 Nếu phải suy luận từ binary/tài liệu để tương thích (ví dụ định dạng, API) → theo chính sách clean-room: người/agent phân tích viết *đặc tả hành vi*, người/agent khác hiện thực chỉ từ đặc tả; ghi nhận trong ADR. Dùng công cụ REA (https://github.com/morluto/rea) chỉ cho mục đích tương thích hợp pháp và khi chỉ có tài liệu/tutorial công khai.
9.3 Tương thích định dạng preset (.xmp, .cube) dựa trên đặc tả công khai; không dùng tên/thương hiệu bên thứ ba gây nhầm lẫn.

## Điều 10 — Test-first cho toán lõi
10.1 Mã toán/màu/pixel/GPU SHALL có test (unit/property/golden) viết trước hoặc cùng PR; không merge nếu thiếu.
10.2 Mỗi AC có test tương ứng mang ID TC-*; RTM cập nhật trong cùng PR.
10.3 Bug → test tái hiện trước khi sửa.

## Điều 11 — Khả năng truy cập (A11y)
11.1 Điều khiển được bằng bàn phím; thứ tự focus hợp lý; có nhãn cho trình đọc màn hình; tương phản ≥ WCAG 2.2 AA; không chỉ dựa vào màu.
11.2 Hỗ trợ DPI scaling, chế độ giảm chuyển động, kích thước chữ điều chỉnh được.

## Điều 12 — Độ tin cậy & bảo mật
12.1 Không panic xuyên ranh giới FFI/IPC; lỗi trả về có mã và thông điệp i18n. File lỗi không làm crash ứng dụng.
12.2 Parser (RAW/EXIF/XMP) chạy với fuzz/giới hạn tài nguyên; unsafe phải có chú thích an toàn và review.
12.3 Cập nhật/ license: ký số; không thực thi mã tải từ mạng ngoài installer đã ký.

## Điều 13 — Quy trình
13.1 Không code khi chưa có spec Approved (trừ spike có nhãn, timebox, đặt trong `spikes/<name>/` trên main, không là dependency của app — CHG-014).
13.2 Agent AI tuân thủ docs/14-spec-driven/01_SDD_METHODOLOGY.md §7.3.
13.3 Quyết định lớn ghi ADR (MADR). Mọi thay đổi trái hiến chương cần ngoại lệ ghi nhận có hạn.
