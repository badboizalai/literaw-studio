# Khoá công khai minisign của updater (SPEC-D03, REQ-D03-23)

Chỉ chứa **khoá công khai**. Khoá riêng chỉ nằm trong secret của environment `production` và 2 bản
sao offline mã hoá; không bao giờ commit.

- `current.pub`: khoá đang ký bản phát hành. `next.pub`: khoá kế tiếp (chỉ cần khi xoay khoá).
- Định dạng: đúng tệp `.pub` do `tauri signer generate` tạo ra (một dòng base64).
- Khi thêm tệp (T-D03-14), thêm dòng `include_str!` tương ứng vào `EMBEDDED` trong
  `crates/literaw-app/src/update/keys.rs`. Hiện chưa có khoá, nên app từ chối mọi chữ ký.
- App chọn khoá theo key id của chữ ký và chỉ tin tối đa 2 khoá.

## Xoay khoá (06_ENVIRONMENTS_SECRETS §4)

1. Phát hành bản cầu nối (ký bằng khoá hiện tại) nhúng cả `next.pub`.
2. Khi ≥ 80 % người dùng đã lên bản cầu nối, CI ký bằng khoá mới.
3. Bản sau đó đổi `next.pub` thành `current.pub`.
