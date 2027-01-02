# 03 — Giấy phép phần mềm & phân phối
- **Mục đích**: Cơ chế license offline, kích hoạt, trial, thanh toán, chống crack.
- **Chủ sở hữu**: Tech Lead + PM. **Trạng thái**: Draft
- **Liên kết**: `../09-devops/04_INFRA_TERRAFORM.md`, `../11-legal/03_EULA_DRAFT.md`

## 1. Mô hình kinh doanh
Mua đứt (perpetual) theo major version; cập nhật nhỏ trong cùng major miễn phí; nâng major giảm giá. Offline-first: app chạy đầy đủ không cần Internet sau khi có license. Gói đề xuất (TBD giá): Cá nhân (2 máy), Studio (5 máy), Tặng beta tester.

## 2. License key ed25519 (ký offline)
Khóa là **payload ký số**, không phải chuỗi ngẫu nhiên kiểm tra tại server.
```
payload = { "v":1, "lid":"<ulid>", "kid":"k1", "edition":"personal",
            "features":["core"], "max_major":1, "seats":2, "issued":"2026-03-01" }
license.lic = "LRL1." + b64url( JCS(payload) ) + "." + b64url( ed25519_sign(priv, JCS(payload)) )
```
Payload không chứa name/email (liên kết email↔`lid` chỉ nằm trong sổ cấp phát offline) (DEC-135, DEC-136).
- KeyRing (≥ 2 khóa, chọn theo `kid`) nhúng trong app, xác minh `verify_strict` (DEC-135); private key giữ offline/HSM (xem `06_ENVIRONMENTS_SECRETS.md`).
- Xác minh cục bộ theo DEC-135: giải mã base64url không padding, kiểm schema và byte canonical RFC 8785, chọn public key theo `kid`, gọi `verify_strict` trên byte payload, kiểm `max_major`. Schema chỉ có tám trường trong ví dụ trên (DEC-136).
- Lưu license ở `license.lic` (không mã hoá, chỉ chữ ký; đường dẫn qua `AppPaths`, giữ khi gỡ cài) (DEC-135, DEC-132).

## 3. Kích hoạt & giới hạn máy
- **Chế độ A (offline hoàn toàn)**: chỉ chữ ký; giới hạn máy dựa trên tin cậy (không ép buộc).
- **Chế độ B (khuyến nghị, tuỳ chọn)**: kích hoạt online một lần qua `api.<domain>` (domain cấu hình lúc build): gửi `license`, `app_version` và `machine_hash` (`base32(HMAC-SHA256("literaw-act-v1"‖lid, MachineGuid))[..26]`; không dùng CPU id/MAC) (DEC-138) → server kiểm `seats` → trả **activation token** ký bằng khóa kích hoạt riêng `akid` (secret của Worker; khóa cấp phát chỉ offline/HSM) (DEC-139). Sau đó chạy offline vĩnh viễn; không bắt buộc kiểm tra lại, không grace (DEC-140).
- Đổi máy: "Hủy kích hoạt" trong app (cần mạng) hoặc hỗ trợ reset (đề xuất giới hạn 3 lần/năm chờ cổng Q-D04-08).
- Studio không có Internet: kích hoạt offline bằng "mã yêu cầu" → người dùng gửi qua Zalo/email → trả "mã kích hoạt" (ký thủ công/tool nội bộ).
- Thu hồi (hoàn tiền/chargeback): CRL ký tùy chọn, ≤ 1 lần/30 ngày theo lịch kiểm tra cập nhật; bị thu hồi = `trial_expired` (DEC-140), không khoá ép buộc ngoại tuyến. **[Cần luật sư xem xét quyền thu hồi trong EULA]**

## 4. Trial
- 14 ngày đầy đủ tính năng (DEC-137); sau hết hạn chỉ thêm watermark nhẹ qua `ExportPolicy`, không giới hạn độ phân giải (Q-20); `revoked` áp cùng policy.
- Bắt đầu tính ở lần chạy đầu; lưu ngày bắt đầu trong tệp + HKCU có HMAC (khóa DPAPI); tua đồng hồ > 48 h bị bỏ qua (DEC-137). Không cố chống tuyệt đối (chi phí/UX không đáng).
- Hết trial: không bao giờ khóa mở/sửa/sidecar, chỉ `ExportPolicy` (DEC-137); **vẫn đọc được mọi edit và xuất sidecar** (không "giam" dữ liệu người dùng).

## 5. Thanh toán
| Phương thức | Đối tượng | Ghi chú |
|---|---|---|
| Chuyển khoản ngân hàng (VietQR) | Người dùng VN | Rẻ nhất, xác nhận thủ công trong 1.0 |
| MoMo / ZaloPay | VN | Phổ biến ở creator; phí ~1,5–3% (**kiểm tra**) |
| VNPay (QR/thẻ nội địa) | VN | Cần hợp đồng merchant, pháp nhân |
| Thẻ quốc tế | Quốc tế | Qua MoR |
| Paddle / Lemon Squeezy (Merchant of Record) | Quốc tế | Xử lý thuế VAT/GST toàn cầu, hoá đơn; phí ~5% + phí cố định (**kiểm tra giá**). Cần xác minh hỗ trợ người bán tại Việt Nam và chi trả |
Trong 1.0, nhân viên cấp key thủ công bằng `license-issuer` cho Beta và GA. Webhook thanh toán hoãn sau 1.0. Khóa cấp phát ở offline/HSM; Worker chỉ giữ khóa kích hoạt riêng (DEC-139). **Hóa đơn điện tử (Nghị định 123/2020 & TT 78/2021)** và nghĩa vụ thuế cho bán phần mềm: **[cần kế toán/luật sư xác minh]**; kinh doanh qua MoR nước ngoài có thể có nghĩa vụ thuế nhà thầu.

## 6. Chống sao chép/crack — cân nhắc
- Thực tế: mọi bảo vệ client đều bị bypass; mục tiêu là **tăng ma sát vừa đủ**, không trừng phạt người mua thật.
- Biện pháp hợp lý: chữ ký ed25519; kiểm tra tính toàn vẹn exe (chữ ký Authenticode); obfuscation nhẹ vùng kiểm tra license; nhiều điểm kiểm tra phân tán; không "phone home" bắt buộc.
- Không làm: rootkit/driver, thu thập dữ liệu thừa, khoá tính năng khi mất mạng, DRM cản trở người dùng thật.
- Giá phù hợp thị trường VN + bản trial tốt + khuyến mãi sinh viên/kỷ yếu giảm động cơ crack hơn kỹ thuật.
- Phản ứng vi phạm: theo dõi key bị lộ (số máy kích hoạt bất thường, nếu có Chế độ B) → thu hồi key (qua CRL ký tùy chọn ≤ 1 lần/30 ngày theo lịch kiểm tra cập nhật; bị thu hồi = `trial_expired`) (DEC-140); gửi yêu cầu gỡ nội dung vi phạm. **[Pháp lý: thủ tục bảo vệ bản quyền tại VN cần xác minh]**
- Bản quyền riêng: không bao giờ dùng/gợi ý sử dụng crack của phần mềm khác (xem `../11-legal/04_IP_CLEAN_ROOM_POLICY.md`).

## 7. Phân phối
Trang tải `dl.<domain>` (`var.domain`; R2/CDN) (DEC-141) + GitHub Releases dự phòng; cung cấp SHA256 + chữ ký (thứ tự ký theo DEC-131; mục tiêu installer ≤ 70 MB, CI fail > 80 MB, DEC-125); không phân phối qua kho warez/bên thứ ba không chính thức; cân nhắc Microsoft Store sau 1.0 (MSIX, tách backlog).
