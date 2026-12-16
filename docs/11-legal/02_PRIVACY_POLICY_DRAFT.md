# 02 — Chính sách quyền riêng tư (BẢN NHÁP)

> ⚠️ **Cần cập nhật (BLK-011):** căn cứ pháp lý chính nay là Luật Bảo vệ dữ liệu cá nhân số 91/2025/QH15 (hiệu lực 01/01/2026) và Nghị định 356/2025; bản nháp dưới đây viết theo NĐ 13/2023 — luật sư phải rà soát trước khi dùng.

- **Mục đích**: Bản nháp tiếng Việt để luật sư hoàn thiện.
- **Chủ sở hữu**: PM + Legal. **Trạng thái**: Draft.
- **Liên kết**: `../09-devops/05_OBSERVABILITY.md`, `03_EULA_DRAFT.md`

> **CẢNH BÁO PHÁP LÝ — [CẦN LUẬT SƯ XÁC MINH]**: Đây chỉ là bản nháp kỹ thuật, không phải tư vấn pháp lý. Cần xác minh: (1) Nghị định 13/2023/NĐ-CP về bảo vệ dữ liệu cá nhân (hiệu lực 01/07/2023); (2) **Luật Bảo vệ dữ liệu cá nhân (Quốc hội thông qua 2025, dự kiến hiệu lực 01/01/2026 — cần kiểm tra nội dung, ngày hiệu lực và văn bản hướng dẫn hiện hành)** có thể thay thế/điều chỉnh Nghị định 13; (3) yêu cầu về đánh giá tác động xử lý dữ liệu cá nhân (DPIA) và chuyển dữ liệu ra nước ngoài; (4) dữ liệu sinh trắc học/hình ảnh khuôn mặt có thể thuộc nhóm nhạy cảm; (5) GDPR nếu có người dùng EU.

---

# CHÍNH SÁCH QUYỀN RIÊNG TƯ — LiteRAW Studio
Hiệu lực từ: [ngày] · Phiên bản: 0.1 (nháp)
Bên kiểm soát dữ liệu: [Tên pháp nhân, MST, địa chỉ, email liên hệ] — **TBD**

## 1. Tóm tắt dễ hiểu
- LiteRAW Studio là phần mềm chạy **trên máy của bạn**. Ảnh của bạn **không** được tải lên máy chủ của chúng tôi.
- Xử lý khuôn mặt (làm đẹp chân dung, nhận diện vùng da/mắt/môi…) diễn ra **hoàn toàn cục bộ**; chúng tôi không thu thập, không lưu, không gửi dữ liệu khuôn mặt, landmark hay mẫu sinh trắc.
- Báo lỗi và thống kê sử dụng **mặc định TẮT**; chỉ bật khi bạn đồng ý.

## 2. Dữ liệu chúng tôi xử lý
| Nhóm | Dữ liệu | Khi nào | Mục đích | Cơ sở pháp lý |
|---|---|---|---|---|
| Giấy phép | Email (khi mua), mã license, mã băm thiết bị (không đảo ngược được) | Mua/kích hoạt | Xác thực quyền sử dụng, hỗ trợ | Thực hiện hợp đồng |
| Thanh toán | Do đối tác thanh toán xử lý; chúng tôi nhận trạng thái giao dịch | Mua | Hoàn tất giao dịch, hoá đơn | Hợp đồng, nghĩa vụ pháp lý |
| Báo lỗi (tuỳ chọn) | Stack trace, phiên bản app, hệ điều hành, GPU, log đã lược đường dẫn | Khi bạn đồng ý | Sửa lỗi | **Sự đồng ý** |
| Thống kê (tuỳ chọn) | Sự kiện ẩn danh (xem mục 5) | Khi bạn đồng ý | Cải thiện sản phẩm | **Sự đồng ý** |
| Cập nhật | Địa chỉ IP khi tải bản cập nhật (nhật ký CDN), phiên bản hiện tại | Khi kiểm tra cập nhật | Cung cấp bản cập nhật | Lợi ích hợp pháp |
| Hỗ trợ | Nội dung bạn gửi, gói chẩn đoán bạn chọn gửi | Khi bạn liên hệ | Hỗ trợ | Đồng ý/hợp đồng |

## 3. Dữ liệu chúng tôi KHÔNG thu thập
Ảnh, thumbnail, tên file/đường dẫn đầy đủ, vị trí GPS/EXIF, dữ liệu khuôn mặt (ảnh, landmark, đặc trưng, mặt nạ), nội dung chỉnh sửa của bạn.

## 4. Xử lý khuôn mặt (cục bộ)
Các mô hình AI (landmark, face parsing, inpaint…) chạy bằng ONNX Runtime trên CPU/GPU của bạn. Kết quả trung gian (mặt nạ) nằm trong bộ nhớ hoặc bộ nhớ đệm cục bộ (`%LOCALAPPDATA%\LiteRAW\cache`) và có thể xoá bất kỳ lúc nào. Tải model AI về máy chỉ gửi yêu cầu tải file (không kèm dữ liệu ảnh). **[Luật sư xác minh: có cấu thành "xử lý dữ liệu cá nhân nhạy cảm" của chủ thể ảnh bởi người dùng — người dùng là bên kiểm soát đối với ảnh khách hàng của họ, cần nêu rõ trách nhiệm.]**

## 5. Thống kê ẩn danh (tuỳ chọn)
Danh sách sự kiện đầy đủ ở `05_OBSERVABILITY.md` (hiển thị trong app: "Xem dữ liệu sẽ gửi"). Định danh là mã ngẫu nhiên, xoay vòng 90 ngày, không liên kết với email/license.

## 6. Chia sẻ & chuyển dữ liệu
Nhà cung cấp: Cloudflare (CDN/lưu trữ), Sentry (báo lỗi), PostHog (nếu bật), đối tác thanh toán (VNPay/MoMo/Paddle/Lemon Squeezy). Có thể chuyển dữ liệu ra nước ngoài (máy chủ Sentry/PostHog/Cloudflare). **[Cần luật sư: hồ sơ đánh giá tác động chuyển dữ liệu ra nước ngoài theo Nghị định 13 và thông báo cho cơ quan có thẩm quyền.]** Không bán dữ liệu cá nhân.

## 7. Lưu giữ
Dữ liệu license: suốt thời gian hiệu lực + thời hạn luật định (thuế/kế toán). Báo lỗi: 90 ngày. Thống kê: 13 tháng. Nhật ký CDN: ≤ 30 ngày. **[Xác minh thời hạn]**

## 8. Quyền của bạn
Theo Nghị định 13/2023 (và luật mới nếu có): được biết, đồng ý/rút đồng ý, truy cập, chỉnh sửa, xoá, hạn chế xử lý, phản đối, yêu cầu cung cấp dữ liệu, khiếu nại. Gửi yêu cầu tới [email]; phản hồi trong [72 giờ/thời hạn luật định — **xác minh**]. Rút đồng ý ngay trong Cài đặt → Quyền riêng tư.

## 9. Bảo mật
Mã hoá TLS khi truyền; lược đường dẫn trước khi gửi; truy cập tối thiểu; ký số bản cập nhật. Thông báo vi phạm dữ liệu cho cơ quan chức năng trong thời hạn luật định (Nghị định 13 quy định 72 giờ — **xác minh**).

## 10. Trẻ em
Phần mềm không hướng tới người dưới 16 tuổi; không chủ ý thu thập dữ liệu của trẻ. **[Xác minh quy định về trẻ em]**

## 11. Thay đổi chính sách
Thông báo trong ứng dụng; ghi nhận phiên bản chính sách bạn đã đồng ý.

## 12. Liên hệ
[Tên/Chức danh phụ trách dữ liệu cá nhân, email, địa chỉ].

---
## Phụ lục nội bộ — Checklist tuân thủ (không đăng công khai)
- [ ] Hồ sơ đánh giá tác động xử lý dữ liệu cá nhân (DPIA) nộp A05 (Bộ Công an) nếu bắt buộc.
- [ ] Nhật ký đồng ý (consent log).
- [ ] Thoả thuận xử lý dữ liệu với Sentry/PostHog/Cloudflare (DPA).
- [ ] Bản tiếng Anh cho người dùng quốc tế (và GDPR nếu áp dụng).
- [ ] Xác định có phải đăng ký/chỉ định bộ phận bảo vệ dữ liệu cá nhân.
