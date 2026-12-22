# 01 — Software Requirements Specification: Functional (SRS-FR)

| Mục | Nội dung |
|---|---|
| Mục đích | Đặc tả yêu cầu chức năng FR-xxx theo module, có ưu tiên, release, US liên kết và tiêu chí chấp nhận. |
| Phạm vi | Toàn bộ chức năng LiteRAW Studio (Windows desktop); yêu cầu phi chức năng ở 02_NFR.md |
| Chủ sở hữu | BA/Product + Tech Lead |
| Trạng thái | Draft v0.1 |
| Liên kết liên quan | ../02-ba/03_USER_STORIES.md, 02_NFR.md, 03_I18N_L10N_REQUIREMENTS.md, 04_RTM.md, ../06-research/ |

## Quy ước
- Ưu tiên (MoSCoW): M/S/C/W. Release: MVP / v1 / v2 (theo ../06-research/06_FEATURE_MATRIX.md).
- Mỗi FR có định danh duy nhất `FR-xxx`; tham chiếu US ở cột "US". Ngưỡng hiệu năng tham chiếu NFR (02_NFR.md).
- Mọi chuỗi UI tuân thủ 03_I18N_L10N_REQUIREMENTS.md; tooltip/hướng dẫn cho mọi control là một phần Definition of Done.
- Kiến trúc xử lý ảnh: float linear scene-referred, non-destructive, sidecar `.literaw.json` (BR-001).

## Tổng quan
Tổng **196 FR** trong 31 module. Theo release: MVP 116, v1 72, v2 8. Theo ưu tiên: M 80, S 78, C 33, W 5.

| Module | Số FR | Khoảng ID |
|---|---|---|
| Import (Nhập ảnh) | 10 | FR-001–FR-010 |
| Library (Thư viện & duyệt ảnh) | 10 | FR-011–FR-020 |
| Develop – Basic | 13 | FR-021–FR-033 |
| Tone Curve | 4 | FR-034–FR-037 |
| HSL / Color Mixer | 4 | FR-038–FR-041 |
| Color Grading | 3 | FR-042–FR-044 |
| Profile & LUT | 5 | FR-045–FR-049 |
| Detail | 4 | FR-050–FR-053 |
| Optics | 3 | FR-054–FR-056 |
| Geometry | 4 | FR-057–FR-060 |
| Masking | 12 | FR-061–FR-072 |
| Heal / Clone / Remove | 5 | FR-073–FR-077 |
| Skin Retouch (Làm mịn da) | 11 | FR-078–FR-088 |
| Blemish (Mụn & khuyết điểm) | 4 | FR-089–FR-092 |
| Dodge & Burn | 4 | FR-093–FR-096 |
| Eyes / Teeth / Lips | 5 | FR-097–FR-101 |
| Liquify mặt (Face-aware) | 4 | FR-102–FR-105 |
| Body reshape | 4 | FR-106–FR-109 |
| Effects | 8 | FR-110–FR-117 |
| Presets | 10 | FR-118–FR-127 |
| Context Profiles & Guardrails | 5 | FR-128–FR-132 |
| Batch / Sync / Group | 7 | FR-133–FR-139 |
| Export | 10 | FR-140–FR-149 |
| History / Undo / Snapshot | 6 | FR-150–FR-155 |
| Internationalization | 8 | FR-156–FR-163 |
| Tooltip & User Guide | 8 | FR-164–FR-171 |
| Onboarding | 4 | FR-172–FR-175 |
| Settings & Performance | 7 | FR-176–FR-182 |
| License & Activation | 5 | FR-183–FR-187 |
| Auto-update | 5 | FR-188–FR-192 |
| Crash report & Telemetry | 4 | FR-193–FR-196 |

## Import (Nhập ảnh)

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-001 | Mở RAW đa hãng | Giải mã RAF (Bayer+X-Trans), ARW, CR2/CR3, NEF/NRW, RW2, ORF, DNG qua LibRaw (không ship rawler; DEC-022, Q-P01-04). | M | MVP | US-001 | Mở được ≥ 95% file trong bộ test 200 RAW phủ 7 định dạng/hãng gồm DNG (DEC-022); file lỗi không làm crash app (decoder chạy tiến trình con, DEC-018). |
| FR-002 | Mở ảnh chuẩn | Mở JPEG, TIFF 8/16-bit, PNG; HEIF/HEIC, WebP ở v1. | M | MVP | US-005 | JPEG/TIFF/PNG mở đúng màu (ICC sRGB/AdobeRGB/ProPhoto); HEIC/WebP mở được ở v1. |
| FR-003 | Duyệt theo thư mục (không catalog) | Mở thư mục bất kỳ, hiển thị ảnh ngay, không cần import vào catalog. | M | MVP | US-002 | Thư mục 1.000 ảnh hiển thị thumbnail đầu tiên < 1 giây sau khi chọn. |
| FR-004 | Kéo-thả & liên kết file | Kéo file/thư mục vào cửa sổ; đăng ký "Open with" cho đuôi RAW (tùy chọn khi cài). | S | MVP | US-003 | Kéo 1 file RAW vào cửa sổ mở Develop trong < 2 s; double-click file từ Explorer mở đúng ảnh. |
| FR-005 | Nhập từ thẻ nhớ | Sao chép từ thẻ sang thư mục đích, đổi tên theo mẫu, kiểm tra checksum, tùy chọn sao lưu thứ hai. | S | v1 | US-004 | Sao chép 500 ảnh có checksum khớp 100%; không ghi đè file trùng tên (thêm hậu tố). |
| FR-006 | Hiển thị JPEG nhúng trước | Đọc preview JPEG nhúng làm ảnh tạm trong khi decode RAW đầy đủ chạy nền. | M | MVP | US-001 | Ảnh tạm xuất hiện < 300 ms; chuyển sang bản decode không nháy/giật màu quá ΔE 3. |
| FR-007 | Đọc metadata | Đọc EXIF/IPTC/XMP (ống kính, ISO, tốc độ, ngày, GPS) và hiển thị trong panel Info. | M | MVP | US-011 | Hiển thị đúng ≥ 20 trường chuẩn; ngày giờ theo múi giờ máy. |
| FR-008 | Demosaic X-Trans chất lượng cao | Thuật toán demosaic riêng cho Fujifilm X-Trans (Markesteijn 3-pass; thử X-Veon ONNX ở v1). | M | MVP | US-001 | Không có giun/maze artifact trên ảnh test; thời gian 26MP < 1.2 s trên GPU tầm trung. |
| FR-009 | Xử lý file lỗi/không hỗ trợ | Báo lỗi dễ hiểu, gợi ý hướng xử lý, không dừng cả batch. | S | MVP | US-001 | File hỏng hiện thông báo tiếng Việt có mã lỗi; các file khác vẫn mở bình thường. |
| FR-010 | Theo dõi thư mục | Tự cập nhật lưới ảnh khi file mới/xóa/đổi tên trong thư mục đang mở. | C | v1 | US-012 | File mới xuất hiện trong lưới < 3 s, không cần làm mới thủ công. |

## Library (Thư viện & duyệt ảnh)

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-011 | Lưới thumbnail ảo hóa | Lưới thumbnail dùng virtualization, kích thước điều chỉnh, hiển thị badge (sao/cờ/đã chỉnh). | M | MVP | US-002 | Cuộn 5.000 ảnh ≥ 55 FPS; RAM tăng < 150 MB. |
| FR-012 | Cache thumbnail SQLite | Lưu thumbnail/preview vào SQLite, tự vô hiệu khi file đổi (mtime+size). | M | MVP | US-002 | Mở lại thư mục đã duyệt: lưới đầy đủ < 500 ms; xóa cache không mất dữ liệu chỉnh sửa. |
| FR-013 | Sao, cờ, nhãn màu | Gắn 1–5 sao, cờ chọn/loại, 5 nhãn màu bằng phím tắt; lưu vào sidecar. | M | MVP | US-006 | Phím 1–5, P, X, 6–9 hoạt động; dữ liệu còn sau khi đóng/mở lại; đọc được rating từ XMP. |
| FR-014 | Lọc & sắp xếp | Lọc theo sao/cờ/nhãn/đã chỉnh/loại file/ISO; sắp xếp theo tên/ngày chụp/ngày sửa. | M | MVP | US-007 | Kết hợp ≥ 3 bộ lọc cho kết quả đúng; áp dụng < 200 ms với 5.000 ảnh. |
| FR-015 | Xem loupe & filmstrip | Xem 1 ảnh lớn, zoom 1:1, filmstrip bên dưới, phím mũi tên chuyển ảnh. | M | MVP | US-006 | Chuyển ảnh kế tiếp hiển thị preview < 150 ms (đã prefetch). |
| FR-016 | So sánh 2–4 ảnh | Chế độ so sánh song song với zoom/pan đồng bộ. | S | v1 | US-008 | Zoom đồng bộ giữa 2–4 ô; chọn ảnh thắng bằng 1 phím. |
| FR-017 | Lọc ảnh nhắm mắt/mờ (AI) | Phát hiện nhắm mắt, mất nét, rung bằng model nhẹ; gắn cờ gợi ý. | S | v1 | US-009 | Recall ≥ 90% nhắm mắt trên bộ test 500 ảnh; người dùng luôn xem/đảo được kết quả. |
| FR-018 | Thao tác file an toàn | Di chuyển, đổi tên, xóa (đưa vào Recycle Bin), đồng bộ sidecar theo file. | S | MVP | US-010 | Xóa ảnh đưa vào Thùng rác kèm sidecar; hoàn tác được trong phiên. |
| FR-019 | Tìm kiếm trong thư mục | Tìm theo tên file, từ khóa, sao, metadata. | C | v1 | US-013 | Tìm 5.000 ảnh < 300 ms. |
| FR-020 | Từ khóa & ghi chú | Gắn từ khóa/ghi chú vào sidecar. | C | v1 | US-013 | Từ khóa lưu và lọc được; xuất vào IPTC khi export (tùy chọn). |

## Develop – Basic

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-021 | Cân bằng trắng | Temp/Tint, công cụ chấm trắng (eyedropper), các preset WB (Daylight, Shade, Tungsten...). | M | MVP | US-014 | Slider cập nhật preview ≤ 33 ms; eyedropper trên vùng xám cho ΔE xám < 2. |
| FR-022 | Phơi sáng & tương phản | Exposure (±5 EV), Contrast trong pipeline linear scene-referred. | M | MVP | US-015 | Exposure +1 EV nhân đôi giá trị linear (sai số < 0,5%). |
| FR-023 | Highlights/Shadows/Whites/Blacks | 4 slider tone vùng; không gây halo rõ rệt. | M | MVP | US-016 | Kéo Shadows +100 trên ảnh test không sinh halo > ΔL 3 ở biên. |
| FR-024 | Texture/Clarity/Dehaze | Texture (tần số cao-trung), Clarity (local contrast), Dehaze. | M | MVP | US-017 | Clarity dùng guided/bilateral pyramid; 24MP cập nhật preview ≤ 50 ms. |
| FR-025 | Vibrance & Saturation | Vibrance bảo vệ tông da; Saturation toàn cục. | M | MVP | US-017 | Vibrance +50 không làm bão hòa da quá 8% so với Saturation +50 cùng mức. |
| FR-026 | Auto tone / One-click | Nút Auto đặt exposure/contrast/WB hợp lý; v1 dùng model AI. | S | MVP | US-018 | Auto cải thiện histogram trên ≥ 80% ảnh test theo đánh giá nội bộ; hoàn tác 1 bước. |
| FR-027 | Histogram & cảnh báo clipping | Histogram RGB/Luma, cảnh báo cháy sáng/mất đen (J). | M | MVP | US-021 | Cảnh báo clipping đúng với ngưỡng ≥ 99%/≤ 1%; cập nhật ≤ 50 ms. |
| FR-028 | So sánh Trước/Sau | Phím \ bật tắt, chia đôi màn hình, kéo thanh trượt. | M | MVP | US-020 | Chuyển trạng thái < 100 ms; chế độ chia đôi hiển thị đúng pixel. |
| FR-029 | Zoom & pan | Fit/Fill/100%/200%, pan mượt, preview pyramid cho zoom 1:1. | M | MVP | US-022, US-031 | Zoom 1:1 hiển thị trong ≤ 200 ms; pan ≥ 55 FPS. |
| FR-030 | UI 3 tầng | Chuyển One-click / Cơ bản / Chuyên sâu; mỗi tầng ẩn/hiện tool phù hợp. | M | MVP | US-019 | Tầng One-click ≤ 8 control; lựa chọn tầng được nhớ giữa phiên. |
| FR-031 | Reset & giá trị mặc định | Double-click slider = reset; nút Reset cho từng panel/toàn bộ. | M | MVP | US-023 | Reset đưa về giá trị mặc định; đưa vào History. |
| FR-032 | Nhập số & phím tắt slider | Gõ giá trị, mũi tên ±, Shift ×10, cuộn chuột. | S | MVP | US-023 | Giá trị nhập ngoài khoảng bị kẹp và báo nhẹ. |
| FR-033 | Xoay/lật ảnh | Xoay 90°, lật ngang/dọc theo EXIF orientation và thủ công. | M | MVP | US-027 | Orientation EXIF đúng cho 100% ảnh test. |

## Tone Curve

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-034 | Point curve | Đường cong điểm, tối đa 16 điểm, nội suy monotone cubic. | M | MVP | US-036 | Kéo điểm cập nhật ≤ 33 ms; không đảo ngược tone (monotone). |
| FR-035 | Parametric curve | 4 vùng Highlights/Lights/Darks/Shadows với 3 điểm chia. | S | MVP | US-036 | Hành vi khớp mô tả; Reset về đường chéo. |
| FR-036 | Curve từng kênh RGB | Chỉnh riêng R/G/B/Luma. | M | MVP | US-036 | Nâng điểm đen kênh Blue tạo fade xanh đúng như mô phỏng tham chiếu. |
| FR-037 | Fade/nâng điểm đen nhanh | Nút/slider "Fade phim" nâng điểm đen không phải vẽ curve. | S | MVP | US-036 | Slider Fade 0–100 ánh xạ đúng sang curve; hiển thị trên đồ thị. |

## HSL / Color Mixer

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-038 | HSL 8 dải màu | Hue/Sat/Lum cho Red, Orange, Yellow, Green, Aqua, Blue, Purple, Magenta. | M | MVP | US-034 | Kéo slider Orange chỉ ảnh hưởng vùng cam (mask theo hue), cập nhật ≤ 33 ms. |
| FR-039 | Công cụ chọn màu trực tiếp (TAT) | Kéo trên ảnh để chỉnh dải màu tương ứng. | S | MVP | US-034 | Kéo lên/xuống trên vùng da điều chỉnh Orange Sat/Lum tương ứng. |
| FR-040 | Point Color | Chọn điểm màu, điều chỉnh Hue/Sat/Lum với Range/Variance. | S | v1 | US-035 | Chỉnh 1 màu mà không ảnh hưởng màu lân cận ngoài Range. |
| FR-041 | Hỗ trợ tông da | Bảng "Tông da" gom slider Orange/Red thành Hồng hào – Trắng sáng – Ấm vàng – Đồng; có cảnh báo lệch. | S | v1 | US-035 | Mỗi nút áp giá trị định nghĩa trong profile; Amount điều chỉnh được. |

## Color Grading

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-042 | Color grading 3 vùng | Wheel Shadows/Midtones/Highlights (Hue/Sat/Lum). | M | MVP | US-037 | Mỗi wheel tác động đúng vùng sáng; cập nhật ≤ 33 ms. |
| FR-043 | Blending & Balance | Slider Blending và Balance giữa vùng. | S | MVP | US-037 | Blending 0→100 làm chuyển tiếp mượt, không bậc thang. |
| FR-044 | Wheel Global | Tint toàn ảnh thêm vào 3 vùng. | C | v1 | US-037 | Global thêm tint đồng đều; xuất preset giữ nguyên. |

## Profile & LUT

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-045 | Profile camera | Profile cơ bản (Standard/Neutral/Vivid/Portrait) cho mỗi hãng; áp dụng khi mở RAW. | M | MVP | US-029 | Đổi profile cập nhật preview ≤ 100 ms; ColorChecker (MT-0): vn_neutral ΔE2000 mean ≤ 3.0 / max ≤ 6.0, camera_matrix báo cáo mục tiêu ≤ 4.0 / ≤ 9.0. |
| FR-046 | Mô phỏng film Fuji | Profile mô phỏng Provia/Velvia/Astia/Classic Chrome/Classic Neg/Eterna/Acros bằng profile+LUT. | S | v1 | US-030 | Mỗi film sim có ảnh so sánh ΔE trung bình ≤ 6 so với JPEG máy (cùng scene). |
| FR-047 | Nhập LUT .cube 3D | Đọc .cube 3D (17–65 điểm) và 1D, nội suy tetrahedral trên GPU. | M | MVP | US-044 | LUT 33³ áp dụng ≤ 10 ms/24MP; sai số khớp với tham chiếu ΔE < 0,5. |
| FR-048 | Amount cho LUT | Slider 0–100 cho LUT độc lập với preset. | S | MVP | US-044 | Amount 0 = ảnh gốc; 100 = LUT đầy đủ. |
| FR-049 | Quản lý màu & ICC | Working space Rec.2020 linear (DEC-019, Q-P04-01), màn hình ICC, soft-proof sRGB/AdobeRGB/Display P3. | S | v1 | US-045 | Ảnh hiển thị đúng trên màn hình wide-gamut; soft-proof cảnh báo ngoài gam. |

## Detail

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-050 | Sharpening | Amount/Radius/Detail/Masking; capture sharpening. | M | MVP | US-025 | Masking ẩn vùng phẳng; không halo tại Amount 60/Radius 1.0. |
| FR-051 | Giảm nhiễu cổ điển | Luminance/Color NR, wavelet hoặc non-local means GPU. | M | MVP | US-025 | ISO 6400 mất nhiễu màu hoàn toàn; PSNR cải thiện ≥ 3 dB. |
| FR-052 | AI denoise | Denoise bằng ONNX (DirectML), CPU fallback. | S | v1 | US-026 | ISO 12800 24MP xử lý < 8 s trên GPU tầm trung; không bệt chi tiết (SSIM ≥ 0,92 vs. tham chiếu). |
| FR-053 | Super resolution | Nâng độ phân giải 2× bằng AI. | W | v2 | US-032 | Ngoài phạm vi MVP/v1 (ghi nhận). |

## Optics

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-054 | Hiệu chỉnh ống kính | Distortion/vignette/CA tự động qua lensfun theo EXIF; chọn tay. | M | MVP | US-024 | Tự khớp ≥ 80% cặp body+lens trong bộ test; có thể tắt. |
| FR-055 | Khử quang sai màu | Remove CA/Defringe tự động và thủ công. | S | MVP | US-024 | Viền tím/xanh giảm ≥ 70% trên ảnh test. |
| FR-056 | Vignette ống kính | Loại bỏ/thêm vignette ống kính (theo profile). | S | MVP | US-024 | Profile vignette khớp lensfun. |

## Geometry

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-057 | Crop & tỉ lệ | Crop tự do, tỉ lệ 1:1, 4:5, 3:2, 16:9, 9:16; overlay quy tắc 1/3, vàng. | M | MVP | US-027 | Crop không phá hủy; lưu trong sidecar; tỉ lệ khóa chính xác. |
| FR-058 | Straighten | Xoay chỉnh ngang bằng kéo đường hoặc slider ±45°. | M | MVP | US-027 | Đường kẻ kéo chỉnh ngang chính xác ±0,1°. |
| FR-059 | Biến đổi phối cảnh | Vertical/Horizontal/Rotate/Aspect/Scale slider. | S | v1 | US-028 | Kéo Vertical làm thẳng đường dọc trong ảnh kiến trúc test. |
| FR-060 | Upright tự động | Tự phát hiện đường thẳng và nắn phối cảnh. | W | v2 | US-033 | Ghi nhận cho v2. |

## Masking

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-061 | Brush mask | Brush Size/Feather/Flow/Density, tablet pressure, Auto Mask theo biên. | M | MVP | US-048 | Brush mượt 60 FPS; Auto Mask không tràn qua biên rõ. |
| FR-062 | Linear gradient | Gradient tuyến tính có thể xoay, feather. | M | MVP | US-049 | Điều chỉnh handle theo thời gian thực; mask có độ chính xác 8-bit trở lên. |
| FR-063 | Radial gradient | Elip/vòng tròn, feather, invert. | M | MVP | US-049 | Kéo xoay/kích thước ≤ 33 ms. |
| FR-064 | Range mask (Luminance/Color) | Chọn theo độ sáng hoặc màu, kèm Range/Smoothness; có thể chồng lên mask khác. | M | MVP | US-050 | Luminance range 4 vùng sáng/tối; Color range chỉ thay đổi màu không đổi độ sáng. |
| FR-065 | AI chọn chủ thể | Select Subject bằng model segmentation ONNX. | S | v1 | US-051 | IoU ≥ 0,90 trên bộ 200 ảnh chân dung; < 2 s/ảnh. |
| FR-066 | AI chọn trời | Select Sky. | S | v1 | US-052 | IoU ≥ 0,92 trên bộ ảnh phong cảnh; không nuốt cây/mây mỏng. |
| FR-067 | AI chọn phần người | Face skin, Body skin, Eyes, Eyebrows, Lips, Teeth, Hair, Clothes qua face parsing. | S | v1 | US-053 | Mỗi phần có IoU ≥ 0,85; mắt/môi không dính vào Skin mask. |
| FR-068 | Kết hợp mask | Add/Subtract/Intersect, nhiều mask mỗi ảnh, đổi tên. | M | MVP | US-050 | Intersect(Radial, Luminance) cho kết quả khớp tính toán tham chiếu. |
| FR-069 | Invert/Feather/Refine | Invert, Feather toàn cục, Refine Edge (Smooth/Contrast). | S | MVP | US-049 | Feather 0–100 thay đổi mềm biên; invert tức thì. |
| FR-070 | Hiển thị overlay | Overlay đỏ/trắng đen, phím O. | M | MVP | US-048 | Overlay phản ánh đúng alpha mask. |
| FR-071 | Luminosity zones preview | Xem zones 1–10 và tạo mask từ vùng sáng (Lights 1–4/Darks 1–4). | C | v1 | US-054 | Zones preview cập nhật ≤ 50 ms. |
| FR-072 | Điều chỉnh cục bộ | Mỗi mask có bộ slider: Exposure, Contrast, Highlights, Shadows, Temp, Tint, Sat, Texture, Clarity, Dehaze, Sharpness, Noise, Color. | M | MVP | US-048 | Mọi slider có thể áp dụng cho mask; Reset từng mask. |

## Heal / Clone / Remove

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-073 | Spot heal | Chấm sửa điểm nhỏ (bụi, mụn) với nguồn tự chọn. | M | MVP | US-061 | Kích thước/Feather điều chỉnh; kết quả không có viền lộ. |
| FR-074 | Clone | Clone từ điểm nguồn chọn tay, sửa nhiều spot. | M | MVP | US-061 | Điểm nguồn hiển thị overlay; kéo sửa lại không phá hủy. |
| FR-075 | Xóa vật thể bằng AI | Inpaint bằng LaMa (ONNX). | S | v1 | US-062 | Xóa vật 200×200 px trong < 4 s; không lặp pattern rõ rệt. |
| FR-076 | Visualize Spots | Hiển thị bản đồ chi tiết để phát hiện bụi. | C | v1 | US-062 | Ngưỡng chỉnh được; bật/tắt bằng phím. |
| FR-077 | Quét bụi cảm biến tự động | Phát hiện bụi lặp lại trên cả batch. | C | v1 | US-062 | Bụi cùng vị trí trên ≥ 3 ảnh được đề xuất đồng bộ. |

## Skin Retouch (Làm mịn da)

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-078 | Mask da từ face parsing | Tạo mask da mặt/cổ/thân loại trừ mắt, môi, lông mày, tóc. | S | v1 | US-053 | IoU da ≥ 0,88; viền tóc/môi không bị mịn. |
| FR-079 | Mịn da High-pass (giữ chi tiết) | Thuật toán 保留细节磨皮: out = base + mask·(blur(highpass_inverted)). | M | MVP | US-055 | 3 mức Nhẹ/Vừa/Mạnh; lỗ chân lông không biến mất hoàn toàn ở mức Nhẹ. |
| FR-080 | Mịn da Trung tính xám (Neutral Gray D&B) | Lớp quan sát neutral-gray và D&B tự động làm đều độ sáng/màu da, giữ nguyên texture. | S | v1 | US-056 | Độ lệch chuẩn luminance vùng da giảm 20–40% theo mức, texture giữ ≥ 80%. |
| FR-081 | Mịn da Tách tần số (Frequency Separation) | Tách low/high frequency, bán kính tự động theo kích thước mặt. | S | v1 | US-057 | Slider Low/High tách bạch; không tạo da nhựa ở mặc định (guardrail). |
| FR-082 | Mịn da AI | Model AI học xử lý da; Amount 0–100; chỉ cho nhóm GPU phù hợp. | C | v1 | US-058 | Kết quả vượt mịn high-pass ở bài đánh giá mù ≥ 60% trên bộ 50 ảnh. |
| FR-083 | Giữ texture da | Slider "Giữ kết cấu da" (Texture retention) liên kết với mọi thuật toán. | M | MVP | US-055, US-059 | Texture retention 100 = giữ nguyên high-frequency. |
| FR-084 | Đều màu da | Cân bằng vùng đỏ/vàng loang, làm đều tông da giữa mặt-cổ-tay. | S | v1 | US-063 | Chênh lệch màu trung bình giữa các vùng da giảm ≥ 30% (ΔE). |
| FR-085 | Làm mờ nếp nhăn | Slider giảm nếp nhăn có "giữ lại %". | C | v1 | US-063 | Giữ lại % điều khiển được 0–100%. |
| FR-086 | Giảm quầng thâm | Làm sáng vùng dưới mắt tự nhiên. | S | v1 | US-063 | Vùng dưới mắt tăng L* theo Amount, màu không xám. |
| FR-087 | Giảm đỏ da/mạch máu | Khử đỏ và mạch máu lộ. | C | v1 | US-063 | Độ đỏ vùng được chọn giảm theo Amount không lệch tông da. |
| FR-088 | Cool-white/Warm-white | Preset tông da: 冷白皮, 暖白皮, 奶油肌, 蜜糖肌 (có Amount). | S | v1 | US-035 | Mỗi tông định nghĩa bằng đường cong HSL + a*b*; kèm guardrail. |

## Blemish (Mụn & khuyết điểm)

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-089 | Tự phát hiện mụn/khuyết điểm | Heuristic (local contrast + đỏ) giai đoạn đầu; detector nhỏ ở v1. | S | v1 | US-060 | Recall ≥ 85%, precision ≥ 80% trên bộ 100 ảnh gán nhãn. |
| FR-090 | Xóa khuyết điểm tự động | Xóa mụn phát hiện được bằng inpaint nhẹ, giữ texture xung quanh. | S | v1 | US-060 | Kết quả không để lại vết loang; Amount điều chỉnh. |
| FR-091 | Duyệt/loại bỏ từng điểm | Danh sách/điểm hiển thị, bỏ chọn điểm không muốn sửa. | S | v1 | US-060 | Bỏ chọn 1 điểm làm hiện lại đúng điểm đó. |
| FR-092 | Giữ nốt ruồi | Tùy chọn giữ nốt ruồi/sẹo đặc trưng. | C | v1 | US-060 | Nốt ruồi có thể được đánh dấu "giữ" và bị loại khỏi auto-heal. |

## Dodge & Burn

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-093 | D&B bằng tay | Brush làm sáng/tối với Flow thấp, không phá hủy. | M | MVP | US-064 | Flow 1–5% tạo chuyển mượt; undo từng nét. |
| FR-094 | D&B tự động | So sánh luminance cục bộ với bản blur để làm phẳng ánh sáng da. | S | v1 | US-064 | Độ lệch luminance cục bộ giảm theo Amount; không đổi màu quá ΔE 2. |
| FR-095 | Tạo khối khuôn mặt | Slider "Tạo khối" dùng landmark để nhấn sáng sống mũi, gò má, tối hai bên. | C | v1 | US-064 | Slider điều khiển liên tục; hiển thị overlay vùng tác động. |
| FR-096 | Hiển thị lớp quan sát | Chế độ xem Grayscale/Contrast Curve để kiểm tra D&B. | C | v1 | US-056 | Lớp quan sát bật/tắt bằng phím. |

## Eyes / Teeth / Lips

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-097 | Sáng mắt | Làm sáng lòng trắng và tròng mắt, tăng catchlight nhẹ. | S | v1 | US-065 | Amount 0–100; không làm lòng trắng ngả màu. |
| FR-098 | Giảm đỏ mắt/mạch máu | Giảm đỏ lòng trắng. | C | v1 | US-065 | Độ đỏ vùng lòng trắng giảm theo Amount. |
| FR-099 | Làm nét mắt | Sharpen cục bộ vùng mắt/lông mi. | C | v1 | US-065 | Không halo quanh mắt. |
| FR-100 | Trắng răng | Làm trắng và giảm vàng răng tự nhiên. | S | v1 | US-065 | Giới hạn guardrail không trắng hơn ngưỡng tự nhiên (L* < 90). |
| FR-101 | Chỉnh màu môi | Tăng/giảm độ bão hòa, đổi tông môi, độ bóng. | C | v1 | US-065 | Không tràn ra ngoài viền môi. |

## Liquify mặt (Face-aware)

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-102 | Liquify mặt theo landmark | Slider Mắt to, Thon gọn mặt, V-line, Cằm, Mũi, Miệng, Trán dựa trên 478 landmark. | S | v1 | US-067 | Mỗi slider biến dạng mượt, không để lại đường gấp; Reset từng cái. |
| FR-103 | Liquify thủ công | Brush Push/Pucker/Bloat/Reconstruct trên lưới warp. | S | v1 | US-068 | Brush 60 FPS; Reconstruct khôi phục. |
| FR-104 | Overlay landmark | Hiển thị lưới/điểm để hiệu chỉnh. | C | v1 | US-067 | Overlay bật/tắt, điểm kéo chỉnh được. |
| FR-105 | Guardrail liquify | Cảnh báo khi biến dạng vượt ngưỡng tự nhiên. | S | v1 | US-069 | Cảnh báo hiện khi tổng độ dịch > ngưỡng profile. |

## Body reshape

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-106 | Thon eo | Slider thon eo/hông qua pose landmark. | C | v2 | US-070 | Biến dạng không làm cong các đường thẳng nền > 2 px. |
| FR-107 | Chân dài | Kéo dài chân, cân đối tỉ lệ. | C | v2 | US-070 | Tỉ lệ ≤ 5% mặc định; có guardrail. |
| FR-108 | Đầu-thân | Điều chỉnh tỉ lệ đầu thân. | W | v2 | US-071 | Ghi nhận cho v2. |
| FR-109 | Reshape thủ công | Lưới warp thân. | W | v2 | US-071 | Ghi nhận cho v2. |

## Effects

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-110 | Film grain | Amount/Size/Roughness, hạt theo luminance. | M | MVP | US-072 | Grain không lặp pattern; preview và export trùng khớp. |
| FR-111 | Vignette sau crop | Amount/Midpoint/Roundness/Feather/Highlights. | M | MVP | US-073 | Vignette bám theo khung crop. |
| FR-112 | Glow/Bloom | Bloom qua Gaussian pyramid với threshold, Orton. | S | v1 | US-074 | Glow ≤ 12 ms/24MP trên GPU tầm trung. |
| FR-113 | Halation | Quầng đỏ cam quanh vùng sáng kiểu phim. | S | v1 | US-074 | Halation chỉ ảnh hưởng vùng vượt ngưỡng. |
| FR-114 | Light rays (tia sáng) | Radial blur từ điểm nguồn trên mask vùng sáng. | C | v1 | US-075 | Điểm nguồn kéo được; cường độ/độ dài điều chỉnh. |
| FR-115 | Light leak (漏光) | Overlay texture light leak, blend Screen/Add. | C | v1 | US-075 | Có ≥ 10 texture; thêm texture ngoài .png/.jpg. |
| FR-116 | Lens blur | Làm mờ hậu cảnh theo depth map/mask. | W | v2 | US-076 | Ghi nhận cho v2. |
| FR-117 | Soft focus | Làm mềm nhẹ cho chân dung. | C | v1 | US-074 | Amount 0–100; giữ nét mắt. |

## Presets

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-118 | Định dạng preset JSON | Preset .literaw-preset.json: nhóm điều chỉnh, Amount mặc định, tags, ngữ cảnh, tên i18n. | M | MVP | US-042 | Schema validate; round-trip không mất thông số. |
| FR-119 | Áp dụng preset + Amount | Áp dụng preset 1 click; Amount 0–200; có Undo. | M | MVP | US-039 | Amount 0 = trạng thái trước; 100 = preset; 200 = ngoại suy tuyến tính, có clamp. |
| FR-120 | Nhập preset .xmp Lightroom/ACR | Đọc crs: tag chính (Exposure2012, Temperature, HSL, ToneCurve...) và báo tham số chưa hỗ trợ. | M | MVP | US-038 | ≥ 90% tham số phổ biến được map; báo cáo thông số bỏ qua. |
| FR-121 | Xuất .xmp | Xuất preset sang .xmp tương thích LR. | C | v1 | US-046 | File .xmp mở được trên Lightroom Classic. |
| FR-122 | Quản lý preset | Thư mục/nhóm, favorite, tìm kiếm, đổi tên, xóa, kéo-thả sắp xếp. | M | MVP | US-042 | Tìm preset < 100 ms; sắp xếp lưu bền. |
| FR-123 | Áp một phần preset | Chọn nhóm áp dụng (Color, Tone, Effects, Retouch). | S | MVP | US-043 | Bỏ chọn nhóm làm nhóm đó không bị ghi đè. |
| FR-124 | Tạo preset từ ảnh | Lưu preset từ trạng thái hiện tại, chọn nhóm. | M | MVP | US-042 | Preset mới xuất hiện ngay trong danh sách. |
| FR-125 | Preview khi di chuột | Rê chuột lên preset thấy preview tức thì trên ảnh. | M | MVP | US-040 | Preview hiển thị ≤ 150 ms; không thay đổi trạng thái ảnh. |
| FR-126 | Gói trend pack | Cài .literaw-pack (nhiều preset + LUT + ảnh mẫu); 50 preset trend ở v1. | S | v1 | US-041 | Pack cài/gỡ không ảnh hưởng preset người dùng; có chữ ký toàn vẹn. |
| FR-127 | Preset kèm LUT | Preset tham chiếu LUT .cube nhúng. | S | MVP | US-044 | LUT đi kèm được lưu và áp dụng đúng. |

## Context Profiles & Guardrails

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-128 | Profile ngữ cảnh chụp | Profile: Cưới, Kỷ yếu, Cổ phục, Studio/ảnh viện, Chân dung ngoài trời, Du lịch, Street, Sản phẩm. | S | v1 | US-047 | Chọn profile đặt giá trị mặc định, gợi ý preset và ngưỡng guardrail. |
| FR-129 | Cảnh báo "lạm dụng làm đẹp" | Cảnh báo khi smoothing/liquify/whitening vượt ngưỡng; có nút "Về mức tự nhiên". | S | v1 | US-066 | Ngưỡng cấu hình theo profile; cảnh báo không chặn, người dùng có thể bỏ qua. |
| FR-130 | Profile tông da | Gợi ý chỉnh theo Fitzpatrick/da châu Á, cảnh báo lệch tông. | C | v1 | US-066 | Kèm giải thích tooltip; có thể tắt. |
| FR-131 | Profile tùy chỉnh | Người dùng lưu profile riêng (ngưỡng + preset mặc định). | C | v1 | US-066 | Profile lưu/xuất .json. |
| FR-132 | Gợi ý preset theo ngữ cảnh | Gợi ý 3–5 preset phù hợp dựa trên profile và nội dung ảnh. | C | v1 | US-047 | Gợi ý hiển thị lý do ("vì ảnh trong nhà, da sáng"). |

## Batch / Sync / Group

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-133 | Copy/Paste settings | Sao chép chọn lọc nhóm setting giữa ảnh. | M | MVP | US-077 | Dán chính xác nhóm đã chọn; không thay đổi crop nếu không chọn. |
| FR-134 | Sync nhiều ảnh | Đồng bộ setting từ ảnh chủ sang N ảnh. | M | MVP | US-077 | Sync 200 ảnh < 3 s (chỉ ghi sidecar). |
| FR-135 | Auto sync | Chỉnh 1 ảnh cập nhật cho nhóm đang chọn. | S | MVP | US-078 | Chỉnh slider cập nhật preview ảnh chủ ≤ 33 ms; các ảnh khác cập nhật nền. |
| FR-136 | Match exposure/WB | Khớp phơi sáng/WB theo ảnh tham chiếu. | S | v1 | US-078 | Chênh lệch trung bình mean L* giữa ảnh khớp ≤ 2. |
| FR-137 | Nhóm theo người | Nhận diện khuôn mặt để gom nhóm, áp setting riêng theo nhóm. | S | v1 | US-079 | Gom đúng ≥ 90% trên bộ test 300 ảnh; chạy 100% cục bộ. |
| FR-138 | Batch retouch | Áp mịn da/blemish/liquify cho nhóm ảnh với Amount riêng. | S | v1 | US-080 | Xử lý 100 ảnh ≤ 15 phút trên GPU tầm trung (profile mặc định). |
| FR-139 | Hàng đợi tác vụ | Hàng đợi nền có tạm dừng/hủy, tiến độ. | M | MVP | US-081 | Hủy tác vụ ngay < 2 s; không mất dữ liệu. |

## Export

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-140 | Định dạng xuất | JPEG (quality/chroma), TIFF 8/16, PNG; WebP/HEIF ở v1. | M | MVP | US-082 | File xuất mở được trên Windows Photos, Photoshop, Lightroom. |
| FR-141 | Thay đổi kích thước | Long edge, short edge, % , MP, không phóng to. | M | MVP | US-082 | Kích thước chính xác ±1 px. |
| FR-142 | Sharpen đầu ra | Screen/Matte/Glossy × Low/Std/High. | S | MVP | US-087 | Không halo; có thể tắt. |
| FR-143 | Đặt tên file | Mẫu {original}, {date}, {seq}, {camera}, {preset}. | M | MVP | US-083 | Xem trước tên; không ghi đè file trùng (thêm hậu tố hoặc hỏi). |
| FR-144 | Preset export | Lưu bộ cấu hình export (Zalo/Facebook/Instagram/In/Web). | M | MVP | US-082 | Preset export mặc định theo ngữ cảnh; lưu/tải. |
| FR-145 | Không gian màu xuất | sRGB, AdobeRGB, Display P3 kèm ICC. | M | MVP | US-084 | ICC nhúng đúng; ΔE chuyển đổi sRGB ≤ 1. |
| FR-146 | Metadata & watermark | Giữ/xoá EXIF/GPS; watermark chữ/ảnh ở v1. | S | MVP | US-086 | Xóa GPS đúng; watermark vị trí/đệm lề tùy chọn (v1). |
| FR-147 | Xuất batch song song | Xuất nhiều ảnh song song, tile export giới hạn RAM. | M | MVP | US-082 | 100 × 24MP JPEG ≤ 6 phút (GPU tầm trung), RAM ≤ 2,5 GB. |
| FR-148 | Xuất mạng xã hội | Preset kích thước/tỉ lệ Zalo, Facebook, Instagram, TikTok. | S | v1 | US-085 | Mỗi preset khớp thông số khuyến nghị công khai. |
| FR-149 | Contact sheet | Xuất bản liệt kê ảnh (PDF/JPEG) với tên file. | C | v1 | US-088 | Lưới tùy chỉnh; tên file hiển thị. |

## History / Undo / Snapshot

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-150 | Undo/Redo | Undo/Redo không giới hạn trong phiên (Ctrl+Z/Y). | M | MVP | US-103 | Undo 100 bước không rò RAM. |
| FR-151 | Panel History | Danh sách bước chỉnh có tên i18n; click để quay về. | M | MVP | US-103 | Click bước cũ cho preview ≤ 100 ms. |
| FR-152 | Snapshots | Lưu trạng thái đặt tên, khôi phục. | S | MVP | US-104 | Snapshot lưu trong sidecar. |
| FR-153 | Autosave sidecar | Ghi sidecar .literaw.json tự động sau mỗi thay đổi (debounce 1 s), ghi nguyên tử. | M | MVP | US-105 | Mất điện giữa chừng không hỏng sidecar (ghi tạm + đổi tên). |
| FR-154 | Bản sao ảo | Nhiều phiên bản chỉnh cho cùng 1 ảnh. | C | v2 | US-107 | Ghi nhận cho v2. |
| FR-155 | Khôi phục ảnh gốc | Reset toàn bộ về ảnh gốc, xác nhận. | M | MVP | US-103 | Xác nhận và có Undo. |

## Internationalization

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-156 | Chuyển ngôn ngữ runtime | Đổi vi ↔ en tức thì, không restart. | M | MVP | US-089 | Chuyển ngôn ngữ ≤ 200 ms, 100% chuỗi đổi. |
| FR-157 | Mặc định tiếng Việt | Lần đầu mở: vi; nhớ lựa chọn người dùng. | M | MVP | US-089 | Máy Windows tiếng Anh vẫn hiện vi lần đầu; hỏi lại tùy chọn trong Onboarding. |
| FR-158 | File locale vi.json/en.json | Mọi chuỗi trong locales, ICU MessageFormat, cho phép thêm zh. | M | MVP | US-091, US-092 | Thêm locale zh không cần sửa code logic. |
| FR-159 | Định dạng số/ngày/đơn vị | Dùng Intl theo locale; hiển thị dấu thập phân/ngày đúng. | S | MVP | US-090 | vi: 1.234,5 và dd/MM/yyyy; en: 1,234.5 và MM/dd/yyyy. |
| FR-160 | Lint chuỗi hardcode | CI lint chặn chuỗi hardcode và key thiếu/thừa. | M | MVP | US-092 | PR có chuỗi hardcode bị CI fail. |
| FR-161 | Font hỗ trợ tiếng Việt | Font UI đầy đủ dấu tiếng Việt, kiểm tra stacked diacritics. | M | MVP | US-090 | Ký tự Ệ, Ữ, ở không bị cắt dòng. |
| FR-162 | Fallback & thiếu key | Thiếu key → fallback en rồi key; báo trong dev. | M | MVP | US-089 | Thiếu key không làm crash; log được. |
| FR-163 | Thuật ngữ nhất quán | UI dùng thuật ngữ trong 05_GLOSSARY.md. | S | MVP | US-090, US-091 | Kiểm tra tự động với danh sách thuật ngữ bắt buộc. |

## Tooltip & User Guide

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-164 | Tooltip ngắn | Mọi control có tooltip ngắn (1 dòng) sau 400 ms hover. | M | MVP | US-093 | 100% control có key .tooltip.short; không bị cắt. |
| FR-165 | Tooltip chi tiết | Giữ chuột 1,2 s hoặc phím Shift hiện tooltip dài: ý nghĩa, khi nào dùng, giá trị gợi ý, lỗi thường gặp. | M | MVP | US-094 | 100% slider/tool Tier 1–2 có .tooltip.long; hiện ≤ 100 ms sau trigger. |
| FR-166 | Sổ hướng dẫn tích hợp | Panel Help với bài viết theo chủ đề, ảnh minh họa trước/sau, tìm kiếm. | M | MVP | US-095 | ≥ 40 bài MVP; mở bằng F1/biểu tượng ?; offline hoàn toàn. |
| FR-167 | F1 theo ngữ cảnh | F1 trên control mở đúng bài hướng dẫn. | S | MVP | US-095 | Mapping control→bài ≥ 95%. |
| FR-168 | Minh họa trực quan | Tooltip dài có ảnh trước/sau hoặc GIF nhẹ. | S | v1 | US-096 | Ảnh/gif ≤ 150 KB, nằm trong gói app. |
| FR-169 | Từ điển thuật ngữ | Hover thuật ngữ chuyên môn xem định nghĩa từ glossary. | C | v1 | US-096 | Thuật ngữ gạch chân chấm có định nghĩa. |
| FR-170 | Tìm lệnh & hướng dẫn | Ctrl+K tìm tool, lệnh, bài hướng dẫn. | S | v1 | US-095 | Kết quả < 100 ms; hỗ trợ tìm không dấu tiếng Việt. |
| FR-171 | Bảng phím tắt | Hiển thị phím tắt (? hoặc Ctrl+/) và in được. | S | MVP | US-097 | Danh sách khớp thực tế; tìm kiếm. |

## Onboarding

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-172 | Tour giới thiệu | Hướng dẫn lần đầu 5 bước (mở ảnh, preset, slider, retouch, export). | S | MVP | US-098 | Hoàn thành tour ≤ 3 phút; có thể bỏ qua và mở lại. |
| FR-173 | Chọn trình độ | Chọn "Mới bắt đầu / Đã chụp / Chuyên nghiệp" → đặt tầng UI mặc định. | S | MVP | US-019, US-098 | Lựa chọn đặt tầng UI và mức tooltip. |
| FR-174 | Ảnh mẫu tích hợp | 3–5 ảnh RAW mẫu nhỏ (CC0) để thử tính năng. | S | MVP | US-099 | Bộ mẫu ≤ 40 MB cài kèm hoặc tải thêm. |
| FR-175 | Checklist khởi đầu | Danh sách việc cần làm, đánh dấu hoàn thành. | C | v1 | US-099 | Tiến độ lưu; ẩn được. |

## Settings & Performance

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-176 | Chọn GPU/backend | Liệt kê GPU, chọn DX12/Vulkan, fallback CPU/WARP; hiển thị tier. | M | MVP | US-100 | Đổi GPU áp dụng sau khi khởi động lại pipeline < 5 s; phát hiện sai driver báo lỗi rõ. |
| FR-177 | Quản lý cache | Đặt dung lượng, vị trí, xóa cache; hiển thị dung lượng. | M | MVP | US-101 | Cache vượt giới hạn tự dọn LRU. |
| FR-178 | Chất lượng preview | Preview Low/Med/High, giới hạn RAM, số thread. | S | MVP | US-100, US-106 | Chế độ Low giữ ≥ 30 FPS trên iGPU. |
| FR-179 | Tùy chỉnh phím tắt | Gán phím, preset Lightroom-like. | S | v1 | US-102 | Xung đột phím được phát hiện. |
| FR-180 | Giao diện | Dark/Light, độ sáng nền, cỡ chữ 100–150%. | M | MVP | US-101 | Cỡ chữ 150% không vỡ layout. |
| FR-181 | Đường dẫn & sidecar | Vị trí cache/preset/log; sidecar MVP chỉ `<file.ext>.literaw.json` + thư mục dự phòng, kiểu sidecar khác hoãn v1.1 (Q-P13-10). | S | MVP | US-101 | Đổi đường dẫn có xác nhận, di chuyển dữ liệu. |
| FR-182 | Hiệu chuẩn màn hình | Chọn profile ICC màn hình, cảnh báo màn không hiệu chuẩn. | C | v1 | US-045 | Nhận diện ICC hệ thống. |

## License & Activation

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-183 | Dùng thử | Dùng thử 14 ngày đầy đủ tính năng, export có watermark nhẹ sau hết hạn (hoặc giới hạn). | S | MVP | US-108 | Hết hạn hiển thị thông báo rõ; không xóa dữ liệu. |
| FR-184 | Kích hoạt license | Nhập key; kích hoạt online 1 lần (tùy chọn offline). | M | MVP | US-109 | Kích hoạt < 5 s; lỗi mạng cho phép thử lại. |
| FR-185 | Kích hoạt offline | Quy trình file challenge/response. | S | MVP | US-110 | Hoàn tất không cần Internet trên máy đích. |
| FR-186 | Quản lý thiết bị | Hủy kích hoạt, chuyển máy (≥ 2 máy mỗi key). | S | MVP | US-110 | Hủy kích hoạt giải phóng slot ngay. |
| FR-187 | Chống giả mạo nhẹ | Chữ ký số license, không DRM xâm lấn. | S | MVP | US-109 | Key giả bị từ chối; app không chạm vào dữ liệu người dùng. |

## Auto-update

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-188 | Kiểm tra cập nhật | Kiểm tra manifest ký số khi khởi động (tùy chọn). | M | MVP | US-111 | Không chặn khởi động; tắt được. |
| FR-189 | Tải & cài cập nhật | Tải delta/đầy đủ, xác minh chữ ký, cài khi đóng app. | S | v1 | US-112 | Cập nhật thất bại giữ nguyên bản cũ. |
| FR-190 | Rollback phiên bản | Quay lại phiên bản trước. | C | v1 | US-112 | Giữ 1 bản trước; hoạt động offline. |
| FR-191 | Kênh stable/beta | Chọn kênh cập nhật. | C | v1 | US-112 | Đổi kênh không mất dữ liệu. |
| FR-192 | Release notes tiếng Việt | Hiển thị ghi chú phát hành vi/en. | S | v1 | US-112 | Ghi chú hiển thị đúng locale. |

## Crash report & Telemetry

| ID | Tên | Mô tả | Ưu tiên | Release | US | Tiêu chí chấp nhận |
|---|---|---|---|---|---|---|
| FR-193 | Báo cáo crash (opt-in) | Sentry minidump, chỉ gửi khi người dùng đồng ý. | S | MVP | US-113 | Mặc định tắt; gửi được bản crash ≤ 5 MB. |
| FR-194 | Telemetry opt-in | Thu thập ẩn danh sử dụng tính năng, có màn hình đồng ý rõ ràng. | S | MVP | US-113 | Không gửi gì trước khi đồng ý; tắt bất cứ lúc nào. |
| FR-195 | Gói chẩn đoán | Xuất file zip log + cấu hình cho hỗ trợ (không ảnh). | M | MVP | US-114 | Luôn che đường dẫn cá nhân, không có tuỳ chọn tắt (DEC-025). |
| FR-196 | Minh bạch dữ liệu | Trang xem chính xác dữ liệu sẽ gửi. | S | MVP | US-113 | Hiển thị payload mẫu trước khi gửi. |

