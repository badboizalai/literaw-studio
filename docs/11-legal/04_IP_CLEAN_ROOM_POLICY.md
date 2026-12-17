# 04 — Chính sách sở hữu trí tuệ & Clean-room
- **Mục đích**: Bảo đảm LiteRAW Studio không xâm phạm IP và có thể thương mại hoá an toàn.
- **Phạm vi**: Mọi thành viên, cộng tác viên, nhà thầu, Trend Curator.
- **Chủ sở hữu**: Tech Lead + Legal. **Trạng thái**: Draft — **[luật sư IP xác minh, đặc biệt phần reverse-engineering theo Luật SHTT VN]**.
- **Liên kết**: `01_THIRD_PARTY_LICENSES.md`, `../10-release-ops/03_LICENSING_DISTRIBUTION.md`

## 1. Quy tắc tuyệt đối (Không thương lượng)
1. **Không** dùng, cài, hay phân phối phần mềm/plugin crack, keygen, bản "repack" — kể cả để thử nghiệm so sánh. Chỉ dùng bản có giấy phép hợp lệ (công ty mua).
2. **Không** sao chép mã, shader, thuật toán chi tiết, preset, LUT, profile, icon, văn bản UI, hay tài nguyên từ phần mềm thương mại (Lightroom/Camera Raw, Capture One, DxO, Luminar, Fujifilm X RAW Studio, Photoshop…).
3. **Không** sao chép mã/tài nguyên từ phần mềm copyleft (**RapidRAW AGPL-3.0, darktable GPL-3.0, RawTherapee GPL-3.0**…), kể cả "chỉ vài dòng" hay "viết lại gần giống". Tham khảo tài liệu công khai ở mức khái niệm.
4. **Không** trích xuất/giải mã model, trọng số, dữ liệu từ ứng dụng khác.
5. **Không** dùng model/dataset phi thương mại hoặc chưa rõ license (xem danh sách cấm ở `01`).
6. **Không** dùng ảnh mẫu có người thật nếu thiếu quyền (model release) trong test/marketing/preset thumbnail.
7. Mọi PR thêm phụ thuộc/model/preset phải điền mục "IP & License" trong mẫu PR.

## 2. Clean-room khi tái hiện tính năng theo hành vi
Áp dụng khi muốn đạt kết quả tương đương một tính năng thương mại (ví dụ "Tone Curve Parametric", "Smart Portrait", "Color Grading 3 vùng").
**Hai đội, hai vai trò tách biệt:**
| Vai trò | Được làm | Không được |
|---|---|---|
| **Quan sát viên (Spec Writer)** | Dùng sản phẩm hợp pháp; mô tả **hành vi ngoài** (đầu vào/đầu ra, UX, thông số công khai, tài liệu chính thức); đo đạc đầu ra bằng ảnh thử; viết đặc tả chức năng không chứa mã | Giải biên dịch, đọc mã máy, bẻ file, trích xuất shader/model/preset; ghi lại cấu trúc nội bộ |
| **Nhà triển khai (Implementer)** | Viết mã dựa **chỉ** vào đặc tả + bài báo/khoa học/tiêu chuẩn công khai (ICC, DNG spec, papers) | Xem sản phẩm gốc/mã gốc; hỏi Spec Writer về chi tiết nội bộ ngoài đặc tả |
- Người đã từng đọc mã copyleft/thương mại của chức năng đó **bị loại** khỏi vai trò Implementer cho chức năng ấy.
- Hồ sơ: mỗi tính năng có `docs/…/cleanroom/<feature>.md` ghi: nguồn tài liệu công khai, người viết spec, người triển khai, ngày, tuyên bố không tiếp xúc mã gốc; commit liên kết.
- Phát hiện giống bất thường (ví dụ so sánh đầu ra bit-exact với sản phẩm khác ngoài chuẩn công khai) → dừng, báo Legal.
- **Reverse-engineering định dạng để tương thích** (ví dụ đọc `.xmp` Lightroom): chỉ dựa trên tài liệu công khai (Adobe XMP spec) và tệp do người dùng tự tạo; không dựa trên giải mã nhị phân. **[Luật sư xác minh phạm vi hợp pháp của tương thích/interoperability theo luật VN.]**

## 3. Nguồn preset, LUT và Trend pack
| Nguồn | Điều kiện |
|---|---|
| **Tự tạo** (Trend Curator, Imaging) từ ảnh mình chụp/ảnh có giấy phép | Ưu tiên số 1; lưu file nguồn + người tạo |
| **Cộng tác viên/nhiếp ảnh gia** | Hợp đồng/giấy cấp phép bằng văn bản (phạm vi, độc quyền?, thời hạn, ghi công, chia doanh thu) |
| **Cộng đồng open-license** (CC0, CC-BY) | Kiểm tra license từng file; ghi công trong `CREDITS`; tránh CC-BY-SA/NC, GPL |
| **"Mô phỏng phong cách/film look"** | Được phép tạo look của riêng mình *lấy cảm hứng* từ phong cách chung (tông ấm Hàn, film Nhật…); **không đặt tên/gắn nhãn thương hiệu** (ví dụ "Kodak Portra", "VSCO", "Fuji Velvia") nếu không có phép — dùng tên mô tả riêng; **[luật sư xem xét vấn đề nhãn hiệu]** |
| Preset lấy từ nơi chia sẻ miễn phí/chợ preset/Telegram/Zalo | **Cấm** |
Mỗi preset trong gói chính thức có metadata: `author`, `source`, `license`, `created`, `reviewed_by`; CI kiểm sự hiện diện.
Preset của người dùng nhập vào ứng dụng thuộc người dùng; ứng dụng không tải chúng lên.

## 4. Dữ liệu huấn luyện & model riêng
Nếu tự huấn luyện (ví dụ face parsing): dataset phải có license thương mại hoặc dữ liệu tự thu thập với **đồng ý bằng văn bản** (phù hợp Luật 91/2025/QH15 + NĐ 356/2025 — dữ liệu khuôn mặt, DEC-026); lưu hồ sơ dataset (nguồn, license, đồng ý). **[Luật sư xác minh.]**

## 5. Nhân sự & bảo mật
- Hợp đồng lao động/cộng tác có điều khoản IP assignment & cam kết không mang tài sản của chủ cũ vào dự án.
- Đào tạo chính sách này khi onboarding (checklist ký xác nhận).
- Kênh báo cáo vi phạm ẩn danh nội bộ; vi phạm nghiêm trọng → loại mã khỏi repo, viết lại bằng clean-room, xem xét lịch sử git.

## 6. Quy trình xử lý khiếu nại
Nhận yêu cầu từ bên thứ ba → Legal đánh giá trong 48 giờ → tạm gỡ nội dung bị nghi ngờ khỏi bản kế tiếp (hoặc chặn qua `blocked_versions` nếu nghiêm trọng) → điều tra → phản hồi. Lưu hồ sơ.

## 7. Checklist PR (mẫu)
- [ ] Không chứa mã sao chép từ nguồn không tương thích.
- [ ] Phụ thuộc mới đã chạy `cargo deny`/license-checker.
- [ ] Model mới đã qua checklist 6 mục (`01`).
- [ ] Preset mới có metadata nguồn/giấy phép.
- [ ] Nếu mô phỏng tính năng thương mại: đã có hồ sơ clean-room.

## Phụ lục — Dùng công cụ REA (Reverse Engineer Anything)
Mọi việc dùng REA (https://github.com/morluto/rea) phải theo `06-research/10_REA_REVERSE_ENGINEERING_PLAYBOOK.md`: chỉ khi tính năng **chỉ có docs/tutorial**, ưu tiên black-box đo hành vi; phân tích binary/code chỉ trên target được phép (phần mềm của ta, open-source, định dạng file phục vụ tương thích); quy trình clean-room 2 nhóm; Legal duyệt SPEC. Cấm dùng REA trên bản crack, cơ chế license/DRM, hay để sao chép code/asset độc quyền (khớp với DISCLAIMER của REA).
