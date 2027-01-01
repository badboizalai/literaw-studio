---
id: CHG-0099
title: "Duyệt SPEC-L04-context-profiles-trend-pack (đóng câu hỏi mở, Draft→Approved)"
spec: SPEC-L04-context-profiles-trend-pack
status: Approved
owner: Tech Lead
---
# CHG-0099 — Duyệt SPEC-L04 (Gate S1/S2)

Chủ dự án ủy quyền duyệt theo tiền lệ `8dd2b61` (CHG-0001). Phạm vi do chủ dự án chốt là hoàn thành v1 và hoãn phần mở rộng. Spec và plan phiên bản 0.2 ở trạng thái Approved. Danh sách task dùng Active, trạng thái đầu việc Todo theo schema speclint. Verification chờ bằng chứng triển khai.

## 1. Quyết định đóng câu hỏi

| Câu hỏi | Quyết định và căn cứ |
|---|---|
| Q1 — Danh mục | Giữ đúng 15 id research/Concept §2 và alias DEC-097. Studio → `prewedding`, Cổ phục → `aodai`. Hoãn chân dung ngoài trời/phong cảnh/kiến trúc riêng. `travel` giữ phạm vi du lịch. |
| Q2 — Kỷ yếu, áo dài | Mức 1 cho `graduation`, `aodai` theo BR-009, DEC-087/089, JSON hiện hành và snapshot R06. |
| Q3 — Ảnh viện | `prewedding` mức 2 theo BR-010/DEC-089, JSON và R06. Smoothing nguồn 45, R06 kẹp mức 2 còn 35 khi áp. |
| Q4 — Warmth | Giữ −6 mired/đơn vị trong [−2, 2] như đề xuất cho profile, dùng as-shot P05 (D65 khi thiếu), kẹp/round theo P02, warmth 0 giữ WB. Với chuyển đổi WB research của preset, giữ −3 và tint theo L01. Kiểm golden trước triển khai thành công. |
| Q5 — Lưu lựa chọn | Dùng `meta.context_id` của P13 v3 (CHG-006, DEC-095). Ảnh mở cập nhật metadata của session qua writer, ảnh đóng dùng helper P13 với ảnh hợp lệ; không thay đổi params/History. Id đã gỡ giữ nguyên trong tệp và phân giải `none`. |
| Q6 — Alias | Ghi `mens`, đọc `male` và chuẩn hóa trước khi gọi R0x. R02 đã đọc cả hai dạng; không cần đổi hợp đồng của R02/R03. |
| Q7 — Thiếu BAP | Hoãn phát hành pack cho tới khi gỡ BLK-002, có ≥ 30 preset qua cả hai cổng và app xác minh được chữ ký nhà phát hành. Không phát hành nhóm thử nghiệm của trend theo CHG này. Chuẩn bắt buộc là Concept §4.4. |
| Q8 — Ứng viên nhạy cảm | Loại 纯欲风 theo DEC-096. Giữ 多巴胺 với nhãn trung tính, Amount 70, skin_protect ≥ 70 và hai cổng. Bão hòa cao cần đo trên bộ ảnh thật. |
| Q9 — Áo dài | `vn_tet_aodai_01` là ứng viên nội bộ; Curator tạo tham số, ghi cảm hứng và field chưa có nguồn. Research thiếu tham số nên phải chờ cả hai cổng. |
| Q10 — Hue và Monk | Đo Lab D50 trên cùng mask; khoảng cách hue tới 42–55° không tăng với từng mặt, thay quota 90 %. Giữ Δh ≤ 8°, ΔL*, clip và chênh Monk ≤ 5 điểm % (DEC-031/037/073). Cho phép tag `intentional_cast` miễn riêng hai tiêu chí hue ở cổng máy. |

## 2. Đồng bộ với hợp đồng đã duyệt và mã đã merge

- **R06 và P02:** giữ shape retouch đã duyệt, trần thân 6 chỉ là dữ liệu v1, bỏ `auto_skin_tone` ngoài hợp đồng, giữ tone corporate và điều kiện G-06 của R06. Profile mặc định giữ tông; preset tông chỉ đi qua recipe R03 opt-in. Áp theo thứ tự tone → preset với nhóm mặc định L01 → retouch opt-in, ghi một patch tuyệt đối và bỏ no-op. Đường apply thất bại trước commit nếu phần đã được yêu cầu chưa dựng được.
- **IPC/History:** dùng String id ảnh/phiên hiện có, IPC camelCase, u32 theo `HistoryEntrySummary.i`, `common.history.context_apply`, mã lỗi F04 và `dev://history-changed`. Dùng coalesce key riêng từng lần áp và refresh ngữ cảnh từ command. Chọn dùng chung đồng bộ ghi của P13; phiên mở và ảnh đóng có hướng kiểm riêng.
- **L01:** manifest gồm `pack_schema_version`, `id`, `version`, `name`, `files[]`, `min_app_version?`; chữ ký tách `pack.sig`. Preset pack dùng `PresetName::Text` vi/en và các trường `Provenance` đã merge. Báo cáo cổng là bằng chứng build ngoài pack, gắn với bản ứng viên đã kiểm. LUT chỉ `.cube` có license. Tăng skin_protect của `vn_kem_01` lên 70 để đạt ngưỡng `newborn` và gắn `mens` cho `cn_film_01` theo danh mục khuyến nghị. Giữ 40 ứng viên, ngưỡng phát hành ≥ 30 theo spec map; con số 50 trong SRS là mục còn chờ đồng bộ tài liệu.
- **Thư viện và locale:** dùng danh mục ứng viên có điều kiện, xếp ổn định trên bộ lọc L01. Khuyến nghị theo đường tệp trong pack chính thức vì import có thể đổi id cục bộ; kiểm 3–5 khuyến nghị mỗi hồ sơ khi phát hành. Runtime chấp nhận danh sách rỗng khi thiếu pack đủ điều kiện. Tool-leaf theo F05, chuỗi đơn trong `common.*`; đổi hai id ứng viên chứa tên thương hiệu/nền tảng vì id có thể hiện ở History.
- **U07 và phần hoãn:** tái sử dụng `settings.context.suggested_profiles` cho ảnh chưa có sidecar. Hoãn profile tùy chỉnh (FR-131), xếp gợi ý theo nội dung ảnh và tự nhận ngữ cảnh (FR-132), bộ chọn riêng trong hộp xuất lô, cài đặt mặc định riêng và thi hành trần thân. Xếp theo hồ sơ đã chọn và áp có xác nhận thuộc v1.
- **Tasks và QA:** giữ 12 id, đánh dấu riêng hai task sau v1, liên kết các task đã tồn tại, golden ở `literaw-testkit` và bằng chứng chưa chạy trong verification.

## 3. Điều kiện còn mở cho triển khai và phát hành

- BLK-002, panel BAP và khóa nhà phát hành cần được cung cấp trước khi phát hành pack. Nhánh main hiện có `PACK_PUBKEYS` rỗng. Thiếu bằng chứng hoặc < 30 preset đạt sẽ giữ pack chờ.
- Cần hoàn thiện đường apply/render cho preset có recipe hoặc node chưa được nối, đo các ngưỡng hue theo Monk và xác nhận hệ số warmth bằng golden.
- Đợt đồng bộ sau cập nhật chỉ mục spec, log quyết định và độ phủ FR-126/131/132 trong tài liệu cấp cao.
