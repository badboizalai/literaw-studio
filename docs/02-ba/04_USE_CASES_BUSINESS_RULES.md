# 04 — Use Cases & Business Rules

| Mục | Nội dung |
|---|---|
| Mục đích | Đặc tả use case chính (luồng chính/luồng thay thế) và quy tắc nghiệp vụ BR-xxx áp dụng xuyên suốt sản phẩm |
| Phạm vi | Luồng cốt lõi MVP–v1; quy tắc dùng làm nguồn cho SRS, test và UI copy |
| Chủ sở hữu | BA/Product |
| Trạng thái | Draft v0.1 |
| Liên kết liên quan | 03_USER_STORIES.md, ../03-requirements/01_SRS_FUNCTIONAL.md, 05_GLOSSARY.md |

## 1. Actor
| Actor | Mô tả |
|---|---|
| User | Người dùng cuối (6 persona) |
| System | LiteRAW Studio (ứng dụng) |
| GPU/ONNX Runtime | Thực thi shader/model |
| License Service | Dịch vụ kích hoạt (tùy chọn) |
| Update Service | Dịch vụ cập nhật (tùy chọn) |
| Telemetry Service | Dịch vụ crash/usage (opt-in) |

## 2. Use cases
### UC-01 Mở thư mục & duyệt ảnh
- **Actor:** User. **Tiền điều kiện:** App đã khởi động.
- **Luồng chính:** 1) User chọn/kéo thư mục. 2) System liệt kê file hỗ trợ, hiển thị lưới (thumbnail từ cache hoặc embedded JPEG). 3) System đọc sidecar để hiện trạng thái. 4) User cuộn, chọn ảnh.
- **Luồng thay thế:** A1: Thư mục rỗng → hiển thị trạng thái rỗng + gợi ý. A2: File lỗi → đánh dấu biểu tượng cảnh báo, các file khác vẫn mở. A3: Cache hỏng → xây lại ngầm.
- **Hậu điều kiện:** Lưới sẵn sàng; không ghi file gốc. **FR:** imp.folder, lib.grid, lib.cache.

### UC-02 Cull ảnh (gắn sao/cờ)
- **Luồng chính:** User vào Loupe → nhấn phím 1–5/P/X → System lưu vào sidecar → chuyển ảnh kế.
- **Thay thế:** A1: Chạy "Gợi ý loại" (AI) → gắn cờ gợi ý, User duyệt. A2: Chế độ so sánh 2–4 ảnh.
- **Ngoại lệ:** Không ghi được sidecar (chỉ đọc) → cảnh báo, dùng lưu tạm trong cache. **FR:** lib.rate, lib.compare, lib.cull.

### UC-03 Develop RAW cơ bản
- **Luồng chính:** User mở ảnh → System hiện embedded JPEG rồi decode đầy đủ → User chỉnh WB/Exposure/Tone/HSL → System cập nhật preview ≤ 33 ms → autosave sidecar.
- **Thay thế:** A1: Nhấn Auto. A2: Chuyển tầng UI. A3: Reset slider (double-click).
- **Ngoại lệ:** GPU lost → khôi phục pipeline, không mất dữ liệu (NFR rel.gpulost). **FR:** dev.*, hist.autosave.

### UC-04 Áp preset với Amount
- **Luồng chính:** User rê chuột (hover preview) → click preset → kéo Amount 0–200 → System lưu giá trị.
- **Thay thế:** A1: Áp một phần (chọn nhóm). A2: Preset chứa LUT → nhúng/tham chiếu. A3: Context profile gợi ý preset.
- **Ngoại lệ:** Preset sai schema → báo lỗi, không áp. **FR:** pre.apply, pre.hover, pre.partial, ctx.suggest.

### UC-05 Import preset .xmp Lightroom/ACR
- **Luồng chính:** User kéo .xmp vào mục Preset → System parse tham số `crs:*` → map sang tham số nội bộ → hiển thị preset + báo cáo tham số không hỗ trợ.
- **Thay thế:** A1: Import thư mục nhiều .xmp. A2: Trùng tên → đổi tên hậu tố.
- **Ngoại lệ:** XML lỗi → bỏ qua file, báo lỗi. **FR:** pre.xmp, pre.format.

### UC-06 Tạo & dùng mask
- **Luồng chính:** User chọn công cụ Mask (brush/linear/radial/range/AI) → tạo mask → điều chỉnh slider cục bộ → kết hợp (Add/Subtract/Intersect).
- **Thay thế:** A1: AI Select Subject/Sky/Person parts (cần model; nếu chưa tải → gợi ý tải). A2: Invert, Feather.
- **Ngoại lệ:** Model AI lỗi → quay lại công cụ thủ công. **FR:** msk.*.

### UC-07 Mịn da & xử lý khuyết điểm
- **Luồng chính:** User bật Retouch → System tạo mask da (face parsing) → User chọn thuật toán (High-pass/Neutral gray/Frequency sep./AI) và mức Nhẹ/Vừa/Mạnh → System render preview → User chỉnh Texture retention → hệ thống kiểm tra guardrail.
- **Thay thế:** A1: Auto Blemish → System phát hiện điểm → User duyệt/bỏ chọn → System inpaint. A2: Không phát hiện mặt → mask thủ công. A3: Nhiều khuôn mặt → chọn từng khuôn mặt.
- **Ngoại lệ:** Vượt ngưỡng guardrail → cảnh báo + nút "Về mức tự nhiên"; User có thể tiếp tục. **FR:** skin.*, blm.*, ctx.guard.

### UC-08 Liquify mặt
- **Luồng chính:** User bật Liquify → System phát hiện landmark → User kéo slider (Mắt to, Thon gọn mặt, Cằm, Mũi...) → System warp mesh → hiển thị overlay.
- **Thay thế:** A1: Liquify thủ công (Push/Pucker/Bloat). A2: Reset từng slider.
- **Ngoại lệ:** Biến dạng quá ngưỡng → cảnh báo (BR-012). **FR:** liq.*.

### UC-09 Sync & Batch
- **Luồng chính:** User chọn ảnh nguồn → Copy settings (chọn nhóm) → chọn N ảnh → Paste/Sync → System ghi sidecar.
- **Thay thế:** A1: Auto Sync. A2: Match exposure. A3: Nhóm theo người → áp setting từng nhóm. A4: Batch retouch qua hàng đợi nền.
- **Ngoại lệ:** Một ảnh lỗi → bỏ qua, ghi log, tiếp tục các ảnh khác. **FR:** bat.*.

### UC-10 Export
- **Luồng chính:** User chọn ảnh → chọn preset export → xem trước tên file → Start → System đưa vào hàng đợi → tile export giới hạn RAM → ghi file + metadata.
- **Thay thế:** A1: Hủy giữa chừng. A2: Trùng tên → hậu tố hoặc hỏi. A3: Ổ đích đầy → dừng, báo.
- **Hậu điều kiện:** Ảnh gốc và sidecar không thay đổi. **FR:** exp.*.

### UC-11 Chuyển ngôn ngữ
- **Luồng chính:** User chọn Cài đặt → Ngôn ngữ → English → System tải locale (đã nhúng) và cập nhật toàn bộ UI không restart.
- **Ngoại lệ:** Thiếu key → fallback en rồi key (BR-031). **FR:** i18n.*.

### UC-12 Dùng tooltip & sổ hướng dẫn
- **Luồng chính:** User hover control → sau 0,4 s hiện tooltip ngắn; giữ 1,2 s/Shift hiện tooltip dài → bấm "Xem hướng dẫn" hoặc F1 → mở bài tương ứng trong Help.
- **Thay thế:** Ctrl+K tìm. **FR:** tip.*.

### UC-13 Kích hoạt license
- **Luồng chính:** User nhập key → System xác minh chữ ký → (online) gọi License Service → lưu license cục bộ.
- **Thay thế:** A1: Offline challenge/response. A2: Trial 14 ngày. A3: Chuyển máy (hủy kích hoạt).
- **Ngoại lệ:** Hết slot thiết bị → hướng dẫn hủy kích hoạt máy cũ. **FR:** lic.*.

### UC-14 Cập nhật & Rollback
- **Luồng chính:** System kiểm tra manifest ký số → User chọn "Cập nhật" → tải, xác minh → cài khi đóng app.
- **Ngoại lệ:** Chữ ký sai/hỏng → hủy, giữ bản cũ. A1: Rollback. **FR:** upd.*.

### UC-15 Crash report opt-in
- **Luồng chính:** App crash → lần mở tiếp theo hiển thị hộp "Gửi báo cáo?" (mặc định không) → xem payload → gửi hoặc bỏ.
- **Ngoại lệ:** Không có mạng → lưu cục bộ. **FR:** tel.*.

## 3. Business Rules (BR)
| ID | Quy tắc | Lý do / Nguồn | Áp dụng | FR liên quan |
|---|---|---|---|---|
| BR-001 | **Chỉnh sửa không phá hủy:** ảnh gốc không bao giờ bị sửa/ghi đè; mọi chỉnh sửa lưu trong sidecar `.literaw.json` cạnh ảnh | Nguyên tắc cốt lõi | Toàn app | hist.autosave, imp.* |
| BR-002 | Sidecar ghi nguyên tử (ghi tạm + đổi tên) và có số phiên bản schema | Độ tin cậy | Lưu | hist.autosave |
| BR-003 | Preset `Amount` nằm trong khoảng 0–200; 100 = đầy đủ; > 100 ngoại suy tuyến tính có clamp; 0 = không đổi | Giống Lightroom, được ưa chuộng | Preset | pre.apply |
| BR-004 | Áp preset là một bước History duy nhất; Amount chỉnh sau đó gộp vào bước đó trong 3 s | UX | Preset | pre.apply, hist.panel |
| BR-005 | Preset import từ .xmp: tham số không hỗ trợ bị bỏ qua và liệt kê trong báo cáo; không tự ý đổi sang giá trị khác | Minh bạch | Import | pre.xmp |
| BR-006 | Áp một phần preset: nhóm không chọn giữ nguyên giá trị hiện có | Bảo vệ công sức | Preset | pre.partial |
| BR-007 | Pipeline xử lý trong float linear scene-referred; chuyển display-referred ở cuối | Chất lượng màu | Pipeline | dev.*, prf.* |
| BR-008 | **Context profile** đặt mặc định/ngưỡng guardrail theo ngữ cảnh: Cưới, Kỷ yếu, Cổ phục, Studio/Ảnh viện, Chân dung ngoài trời, Du lịch, Street, Sản phẩm | Thẩm mỹ theo ngữ cảnh | Retouch | ctx.profile |
| BR-009 | Profile **Kỷ yếu/Cổ phục**: mịn da mặc định mức Nhẹ; không dùng liquify mặc định; ưu tiên tone tự nhiên/kem | Học sinh, tự nhiên | Retouch | ctx.profile |
| BR-010 | Profile **Studio/Ảnh viện**: mức mịn Vừa, D&B và đều màu bật gợi ý; có preset tông da 冷白皮/暖白皮 | Thói quen ảnh viện | Retouch | ctx.profile, skin.tone |
| BR-011 | **Guardrail làm đẹp:** khi mịn da > ngưỡng (mặc định Amount > 70 hoặc texture retention < 40%), hiển thị cảnh báo "Da có thể trông kém tự nhiên" kèm nút "Về mức tự nhiên"; không chặn | Tránh da nhựa | Skin | ctx.guard |
| BR-012 | Guardrail liquify: tổng độ dịch landmark > 6% chiều rộng mặt (mặc định) → cảnh báo | Tránh biến dạng | Liquify | liq.guard |
| BR-013 | Guardrail làm trắng da/răng: độ sáng L* răng ≤ 92; hue da không lệch quá ΔE 8 so với gốc (ngưỡng mặc định) | Tự nhiên | Skin/teeth | skin.tone, teeth.white |
| BR-014 | Guardrail chỉ **cảnh báo**, người dùng luôn có quyền bỏ qua; ngưỡng cấu hình theo profile | Tôn trọng chuyên môn | Guardrail | ctx.guard, ctx.custom |
| BR-015 | Mọi bước retouch AI phải có Amount và có thể tắt (toggle) từng bước | Kiểm soát | Retouch | skin.*, blm.* |
| BR-016 | Auto Blemish không xóa nốt ruồi đã đánh dấu "giữ"; mọi điểm phải duyệt được trước khi áp | Tôn trọng đặc điểm | Blemish | blm.* |
| BR-017 | Khuôn mặt/nhận diện người chỉ xử lý cục bộ; embedding không rời máy, xóa được | Riêng tư | Batch | bat.group |
| BR-018 | **Đặt tên file xuất:** mẫu hỗ trợ token {original}, {date:yyyyMMdd}, {seq:000}, {camera}, {preset}, {rating}; ký tự cấm Windows (\\ / : * ? " < > \|) được thay bằng `_`; độ dài đầy đủ ≤ 240 ký tự | Tương thích Windows | Export | exp.naming |
| BR-019 | Không bao giờ ghi đè file đích mà không xác nhận; mặc định thêm hậu tố `-1`, `-2`... | An toàn | Export | exp.naming |
| BR-020 | Xuất không thay đổi ảnh gốc/sidecar; xuất lưu "export history" tùy chọn | Non-destructive | Export | exp.* |
| BR-021 | Metadata xuất: mặc định giữ EXIF, xóa GPS (tùy chọn riêng tư), có tùy chọn xóa tất cả | Riêng tư | Export | exp.meta |
| BR-022 | Resize không phóng to ảnh (trừ khi chọn rõ "Cho phép phóng to") | Chất lượng | Export | exp.size |
| BR-023 | Tooltip: mọi control Tier 1–2 phải có `.tooltip.short` (≤ 90 ký tự) và `.tooltip.long` (≤ 600 ký tự, gồm: là gì, khi nào dùng, giá trị gợi ý, lỗi thường gặp) | Dễ dùng | UI | tip.* |
| BR-024 | Không hardcode chuỗi UI; mọi chuỗi qua i18n; thiếu key bị CI chặn | i18n | Toàn app | i18n.lint |
| BR-025 | Ngôn ngữ mặc định tiếng Việt lần đầu; lựa chọn người dùng ghi nhớ; chuyển ngôn ngữ không cần restart | Yêu cầu sản phẩm | i18n | i18n.* |
| BR-026 | Thuật ngữ UI theo 05_GLOSSARY.md; thay đổi thuật ngữ cần review của BA + Trend Curator | Nhất quán | UI | i18n.glossary |
| BR-027 | Telemetry và crash report **opt-in**, mặc định tắt; không thu đường dẫn/tên file/ảnh | Riêng tư | Telemetry | tel.* |
| BR-028 | License mua đứt: 1 key tối đa 2 thiết bị; hủy kích hoạt giải phóng slot ngay; hoạt động offline sau kích hoạt | Mô hình giá | License | lic.* |
| BR-029 | Trial 14 ngày đủ tính năng; sau đó export bị giới hạn (watermark nhỏ) nhưng không xóa/khóa dữ liệu | Công bằng | License | lic.trial |
| BR-030 | Cập nhật không bao giờ tự cài mà không báo; luôn cho phép tắt kiểm tra | Tự chủ | Update | upd.* |
| BR-031 | Thiếu key i18n: fallback en → hiển thị key (dev) / chuỗi en (prod) | Ổn định | i18n | i18n.fallback |
| BR-032 | Model AI phải có license thương mại; hash kiểm tra khi tải; có thể gỡ | Pháp lý | AI | det.ai, msk.*, skin.* |
| BR-033 | Phím tắt mặc định giống Lightroom khi trùng nghĩa; người dùng gán lại được | Chuyển đổi dễ | UI | set.shortcuts |
| BR-034 | Preview ≠ Export: hai đường phải cho kết quả khớp (SSIM ≥ 0,98) | Độ tin cậy | Pipeline | exp.*, dev.* |
| BR-035 | Mọi tác vụ chạy lâu (> 2 s) phải chạy nền, có tiến độ và hủy được | Trải nghiệm | Batch | bat.queue |
| BR-036 | Preset trend phải kèm ngữ cảnh "Hợp/Không hợp" và nguồn tham khảo (nếu có); preset chưa kiểm chứng gắn nhãn "Thử nghiệm" | Minh bạch | Preset pack | pre.pack |

## 4. Bảng quyết định: ngưỡng guardrail theo profile (mặc định)
| Profile | Mịn da tối đa (Amount) | Texture retention tối thiểu | Liquify tối đa (% chiều rộng mặt) | Làm trắng răng L* tối đa |
|---|---|---|---|---|
| Kỷ yếu / Cổ phục | 50 | 60% | 3% | 88 |
| Cưới | 60 | 50% | 4% | 90 |
| Studio / Ảnh viện | 80 | 40% | 6% | 92 |
| Chân dung ngoài trời | 60 | 50% | 4% | 90 |
| Du lịch / Street | 40 | 70% | 2% | 88 |
| Sản phẩm | n/a | n/a | n/a | n/a |
> Số liệu là giá trị khởi điểm cần hiệu chỉnh bằng RG-02 (thử nghiệm mù) và phản hồi beta.
