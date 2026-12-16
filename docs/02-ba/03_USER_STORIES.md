# 03 — User Stories (Câu chuyện người dùng)

| Mục | Nội dung |
|---|---|
| Mục đích | Mô tả nhu cầu người dùng theo epic, có tiêu chí chấp nhận Given/When/Then, ưu tiên MoSCoW, release và ước lượng story points. |
| Phạm vi | 13 epic, toàn bộ MVP/v1/v2; truy vết sang FR trong 03-requirements/01_SRS_FUNCTIONAL.md |
| Chủ sở hữu | BA/Product |
| Trạng thái | Draft v0.1 |
| Liên kết liên quan | 01_BRD.md, 02_PERSONAS_JOURNEYS.md, ../03-requirements/01_SRS_FUNCTIONAL.md, ../03-requirements/04_RTM.md |

## Quy ước
- Persona: P1 Studio/Ảnh viện Retoucher, P2 Wedding, P3 Kỷ yếu, P4 Freelance Portrait, P5 Travel/Street (Fuji), P6 Social Creator/Người mới (xem 02_PERSONAS_JOURNEYS.md).
- MoSCoW: M=Must, S=Should, C=Could, W=Won't (kỳ này, ghi nhận).
- Story points theo dãy Fibonacci (1,2,3,5,8,13) — 1 SP ≈ nửa ngày kỹ sư (ước tính thô, phải hiệu chỉnh khi sprint planning).
- Định dạng chấp nhận: **Given** (Cho) / **When** (Khi) / **Then** (Thì).
- Mỗi US liên kết FR (cột "FR"); chi tiết ở SRS.

## Tổng quan
| Chỉ số | MVP | v1 | v2 | Tổng |
|---|---|---|---|---|
| Số US | 67 | 40 | 7 | 114 |
| Tổng SP | 269 | 229 | 48 | 546 |

### Phân bổ theo epic
| Epic | Tên | Số US | SP |
|---|---|---|---|
| EP-01 | Import & Browse (Nhập & duyệt ảnh) | 13 | 50 |
| EP-02 | RAW Develop (Phát triển ảnh RAW) | 20 | 82 |
| EP-03 | Color & Preset (Màu & Preset) | 14 | 66 |
| EP-04 | Masking (Mặt nạ & chỉnh cục bộ) | 7 | 39 |
| EP-05 | Retouch Skin (Làm mịn da & khuyết điểm) | 12 | 76 |
| EP-06 | Face/Body Reshape (Tạo hình mặt & thân) | 5 | 31 |
| EP-07 | Effects (Hiệu ứng glow/ánh sáng/grain) | 5 | 23 |
| EP-08 | Batch & Sync | 5 | 32 |
| EP-09 | Export | 7 | 25 |
| EP-10 | Internationalization (Đa ngôn ngữ) | 4 | 13 |
| EP-11 | Help, Tooltip & Onboarding | 7 | 41 |
| EP-12 | Settings & Performance | 8 | 35 |
| EP-13 | License & Update | 7 | 33 |

## EP-01 — Import & Browse (Nhập & duyệt ảnh)

| ID | Persona | Câu chuyện | Tiêu chí chấp nhận (G/W/T) | MoSCoW | Release | SP | FR |
|---|---|---|---|---|---|---|---|
| US-001 | P5 | Là **travel/street photographer (Fuji)**, tôi muốn mở trực tiếp file RAF Fujifilm X-Trans mà không cần import vào catalog để bắt đầu chỉnh ngay sau khi chụp. | **Given** ảnh .RAF 26MP trong thư mục; **When** tôi chọn file; **Then** preview hiện < 1,5 s và không có artifact giun/maze. | M | MVP | 5 | FR-001, FR-008, FR-006, FR-009 |
| US-002 | P2 | Là **wedding photographer**, tôi muốn mở một thư mục 2.000 ảnh cưới và thấy thumbnail ngay để tiết kiệm thời gian chờ catalog. | **Given** thư mục 2.000 ảnh RAW Sony ARW; **When** tôi mở thư mục; **Then** lưới thumbnail đầu tiên hiện < 1 s, RAM tăng < 150 MB. | M | MVP | 5 | FR-003, FR-011, FR-012 |
| US-003 | P1 | Là **retoucher ảnh viện**, tôi muốn kéo thả cả thư mục vào app để mở nhanh job của khách. | **Given** app đang chạy; **When** tôi kéo thư mục từ Explorer vào cửa sổ; **Then** thư mục được mở và hiển thị lưới. | S | MVP | 2 | FR-004 |
| US-004 | P3 | Là **photographer kỷ yếu**, tôi muốn nhập ảnh từ thẻ nhớ vào thư mục theo ngày/tên lớp để giữ cấu trúc lưu trữ gọn. | **Given** thẻ nhớ chứa 800 ảnh; **When** tôi chọn "Nhập từ thẻ" với mẫu tên; **Then** ảnh được sao chép, checksum khớp, không ghi đè trùng tên. | S | v1 | 5 | FR-005 |
| US-005 | P6 | Là **social creator/người mới**, tôi muốn mở ảnh JPEG/HEIC từ điện thoại để chỉnh ảnh điện thoại ngoài RAW. | **Given** ảnh HEIC từ iPhone; **When** tôi mở file; **Then** ảnh hiển thị đúng màu và có thể chỉnh. | S | v1 | 3 | FR-002 |
| US-006 | P2 | Là **wedding photographer**, tôi muốn đánh dấu sao/cờ bằng phím tắt khi cull để chọn ảnh đẹp nhanh. | **Given** đang xem loupe; **When** tôi nhấn 1–5, P, X; **Then** nhãn được lưu và hiển thị trên thumbnail. | M | MVP | 3 | FR-013, FR-015 |
| US-007 | P3 | Là **photographer kỷ yếu**, tôi muốn lọc ảnh theo cờ/sao/trạng thái đã chỉnh để chỉ giao ảnh đã duyệt cho lớp. | **Given** thư mục đã gắn nhãn; **When** tôi bật bộ lọc; **Then** chỉ hiện ảnh khớp, ≤ 200 ms. | M | MVP | 3 | FR-014 |
| US-008 | P4 | Là **freelance portrait photographer**, tôi muốn so sánh 2–4 ảnh cạnh nhau với zoom đồng bộ để chọn bức nét nhất. | **Given** đã chọn 3 ảnh; **When** tôi vào chế độ so sánh; **Then** zoom/pan đồng bộ giữa các ô. | S | v1 | 5 | FR-016 |
| US-009 | P2 | Là **wedding photographer**, tôi muốn tự động gắn cờ ảnh nhắm mắt/mờ để giảm thời gian cull. | **Given** thư mục sự kiện 1.500 ảnh; **When** tôi chạy "Gợi ý loại"; **Then** ảnh nhắm mắt/mờ được gắn cờ gợi ý, tôi có thể đảo. | S | v1 | 8 | FR-017 |
| US-010 | P1 | Là **retoucher ảnh viện**, tôi muốn xóa/di chuyển ảnh an toàn để không mất ảnh khi thao tác nhầm. | **Given** đang ở lưới; **When** tôi xóa ảnh; **Then** ảnh và sidecar vào Thùng rác, có Undo. | S | MVP | 3 | FR-018 |
| US-011 | P5 | Là **travel/street photographer (Fuji)**, tôi muốn xem metadata ống kính, ISO, tốc độ để biết điều kiện chụp để chỉnh. | **Given** ảnh có EXIF; **When** tôi mở panel Info; **Then** hiển thị đầy đủ ≥ 20 trường. | M | MVP | 2 | FR-007 |
| US-012 | P3 | Là **photographer kỷ yếu**, tôi muốn thư mục tự cập nhật khi có ảnh mới để không phải làm mới thủ công. | **Given** thư mục đang mở; **When** file mới được chép vào; **Then** lưới cập nhật < 3 s. | C | v1 | 3 | FR-010 |
| US-013 | P4 | Là **freelance portrait photographer**, tôi muốn tìm ảnh theo tên/từ khóa để nhanh tìm ảnh khách cũ. | **Given** thư mục có ghi chú; **When** tôi nhập từ khóa; **Then** kết quả < 300 ms. | C | v1 | 3 | FR-019, FR-020 |

## EP-02 — RAW Develop (Phát triển ảnh RAW)

| ID | Persona | Câu chuyện | Tiêu chí chấp nhận (G/W/T) | MoSCoW | Release | SP | FR |
|---|---|---|---|---|---|---|---|
| US-014 | P4 | Là **freelance portrait photographer**, tôi muốn chỉnh cân bằng trắng bằng eyedropper để da và nền đúng màu. | **Given** ảnh có vùng xám; **When** tôi chấm vào vùng xám; **Then** WB đổi, ΔE xám < 2. | M | MVP | 3 | FR-021 |
| US-015 | P5 | Là **travel/street photographer (Fuji)**, tôi muốn điều chỉnh phơi sáng và tương phản để cứu ảnh thiếu/ thừa sáng. | **Given** ảnh RAW thiếu sáng 1 EV; **When** tôi kéo Exposure +1; **Then** sáng đúng trong linear, slider ≤ 33 ms. | M | MVP | 3 | FR-022 |
| US-016 | P4 | Là **freelance portrait photographer**, tôi muốn kéo Highlights/Shadows/Whites/Blacks để giữ chi tiết trời và bóng tối. | **Given** ảnh ngược sáng; **When** tôi kéo các slider; **Then** chi tiết phục hồi, không halo. | M | MVP | 3 | FR-023 |
| US-017 | P4 | Là **freelance portrait photographer**, tôi muốn dùng Texture/Clarity/Dehaze để tăng độ sắc nét tự nhiên. | **Given** ảnh phong cảnh sương mù; **When** tôi tăng Dehaze; **Then** độ tương phản tăng, không cháy màu. | M | MVP | 5 | FR-024, FR-025 |
| US-018 | P6 | Là **social creator/người mới**, tôi muốn nhấn nút Auto để ảnh đẹp ngay mà không cần biết chỉnh. | **Given** ảnh chưa chỉnh; **When** tôi bấm Auto; **Then** exposure/WB/contrast hợp lý, undo được. | S | MVP | 5 | FR-026 |
| US-019 | P6 | Là **social creator/người mới**, tôi muốn chuyển tầng One-click / Cơ bản / Chuyên sâu để không bị choáng ngợp. | **Given** người mới; **When** tôi chọn tầng One-click; **Then** chỉ thấy ≤ 8 control. | M | MVP | 3 | FR-030, FR-173 |
| US-020 | P1 | Là **retoucher ảnh viện**, tôi muốn xem trước/sau bằng một phím để kiểm tra mức chỉnh. | **Given** ảnh đã chỉnh; **When** tôi nhấn phím Backslash; **Then** hiển thị bản gốc <100 ms. | M | MVP | 2 | FR-028 |
| US-021 | P1 | Là **retoucher ảnh viện**, tôi muốn xem histogram và cảnh báo cháy sáng/mất đen để tránh mất chi tiết. | **Given** ảnh cháy sáng; **When** tôi bật cảnh báo; **Then** vùng clip hiện màu đỏ/xanh. | M | MVP | 2 | FR-027 |
| US-022 | P4 | Là **freelance portrait photographer**, tôi muốn zoom 1:1 mượt để kiểm tra nét mắt. | **Given** ảnh 61MP; **When** tôi zoom 100%; **Then** hiển thị ≤ 200 ms, pan ≥ 55 FPS. | M | MVP | 3 | FR-029 |
| US-023 | P2 | Là **wedding photographer**, tôi muốn double-click slider để reset để sửa nhanh khi sai. | **Given** slider đã kéo; **When** tôi double-click; **Then** về mặc định, có History. | M | MVP | 1 | FR-031, FR-032 |
| US-024 | P5 | Là **travel/street photographer (Fuji)**, tôi muốn hiệu chỉnh ống kính và khử viền tím tự động để ảnh sạch từ ống kính cũ. | **Given** ảnh có CA; **When** tôi bật Lens Correction; **Then** méo/vignette/CA giảm đáng kể. | M | MVP | 5 | FR-054, FR-055, FR-056 |
| US-025 | P2 | Là **wedding photographer**, tôi muốn giảm nhiễu và làm nét hợp lý để ảnh ISO cao dùng được. | **Given** ảnh ISO 6400; **When** tôi chỉnh Noise/Sharpen; **Then** nhiễu màu hết, giữ chi tiết. | M | MVP | 5 | FR-051, FR-050 |
| US-026 | P1 | Là **retoucher ảnh viện**, tôi muốn AI denoise cho ISO rất cao để cứu ảnh thiếu sáng đám cưới. | **Given** ảnh ISO 12800; **When** tôi bật AI Denoise; **Then** nhiễu giảm, chi tiết giữ, < 8 s. | S | v1 | 8 | FR-052 |
| US-027 | P5 | Là **travel/street photographer (Fuji)**, tôi muốn crop theo tỉ lệ 4:5 / 9:16 và nắn ngang để đăng IG/TikTok. | **Given** ảnh nghiêng; **When** tôi chọn tỉ lệ và kéo đường; **Then** ảnh crop đúng không phá hủy. | M | MVP | 3 | FR-057, FR-058, FR-033 |
| US-028 | P5 | Là **travel/street photographer (Fuji)**, tôi muốn nắn phối cảnh dọc để ảnh kiến trúc đường phố thẳng. | **Given** ảnh nghiêng phối cảnh; **When** tôi kéo Vertical; **Then** đường dọc thẳng. | S | v1 | 3 | FR-059 |
| US-029 | P4 | Là **freelance portrait photographer**, tôi muốn tự động áp profile camera khi mở RAW để màu sát JPEG máy. | **Given** ảnh Sony ARW; **When** tôi mở; **Then** profile đúng hãng, ΔE ≤ 4. | M | MVP | 5 | FR-045 |
| US-030 | P5 | Là **travel/street photographer (Fuji)**, tôi muốn áp film sim Fuji (Classic Chrome, Velvia...) để giữ gu ảnh phim của Fuji. | **Given** ảnh RAF; **When** tôi chọn film sim; **Then** màu gần JPEG máy ΔE ≤ 6. | S | v1 | 8 | FR-046 |
| US-031 | P1 | Là **retoucher ảnh viện**, tôi muốn kéo nhiều mẫu ảnh và so sánh theo vùng zoom để kiểm tra chi tiết. | **Given** đã zoom; **When** tôi pan; **Then** điều hướng mượt. | C | v1 | 2 | FR-029 |
| US-032 | P4 | Là **freelance portrait photographer**, tôi muốn nâng độ phân giải 2× bằng AI (v2) để in khổ lớn. | **Given** ảnh 12MP; **When** tôi chọn Super Resolution; **Then** ghi nhận v2. | W | v2 | 8 | FR-053 |
| US-033 | P5 | Là **travel/street photographer (Fuji)**, tôi muốn tự nắn phối cảnh Upright (v2) để nắn nhanh ảnh kiến trúc. | **Given** ảnh nghiêng; **When** tôi bấm Upright; **Then** ghi nhận v2. | W | v2 | 5 | FR-060 |

## EP-03 — Color & Preset (Màu & Preset)

| ID | Persona | Câu chuyện | Tiêu chí chấp nhận (G/W/T) | MoSCoW | Release | SP | FR |
|---|---|---|---|---|---|---|---|
| US-034 | P4 | Là **freelance portrait photographer**, tôi muốn dùng HSL chỉnh tông da cam/đỏ để da đẹp tự nhiên. | **Given** ảnh chân dung da hơi vàng; **When** tôi chỉnh Orange Hue/Sat/Lum; **Then** da hồng hào, nền không đổi. | M | MVP | 5 | FR-038, FR-039 |
| US-035 | P4 | Là **freelance portrait photographer**, tôi muốn dùng bảng "Tông da" với các nút Hồng hào/Trắng sáng/Ấm vàng/Đồng để không cần nhớ công thức. | **Given** da hơi xỉn; **When** tôi chọn "Trắng sáng"; **Then** slider HSL tự đặt, có Amount. | S | v1 | 5 | FR-041, FR-088, FR-040 |
| US-036 | P5 | Là **travel/street photographer (Fuji)**, tôi muốn vẽ tone curve với Fade nhanh để có look phim mờ. | **Given** ảnh tương phản cao; **When** tôi kéo Fade; **Then** điểm đen nâng lên đúng. | M | MVP | 3 | FR-034, FR-036, FR-037, FR-035 |
| US-037 | P4 | Là **freelance portrait photographer**, tôi muốn color grading 3 vùng để tạo tông ấm/lạnh theo ý. | **Given** ảnh hoàng hôn; **When** tôi chỉnh Shadows xanh, Highlights cam; **Then** màu phân vùng đúng. | M | MVP | 5 | FR-042, FR-043, FR-044 |
| US-038 | P1 | Là **retoucher ảnh viện**, tôi muốn import preset .xmp Lightroom để tận dụng bộ preset đã mua. | **Given** file .xmp từ Lightroom; **When** tôi kéo vào mục Preset; **Then** preset hiển thị, báo tham số bị bỏ qua. | M | MVP | 8 | FR-120 |
| US-039 | P2 | Là **wedding photographer**, tôi muốn áp preset và kéo Amount 0–200 để điều chỉnh độ đậm look. | **Given** ảnh đã mở; **When** tôi chọn preset và kéo Amount 70; **Then** hiệu ứng giảm tuyến tính. | M | MVP | 5 | FR-119 |
| US-040 | P6 | Là **social creator/người mới**, tôi muốn rê chuột lên preset để xem trước để chọn nhanh look. | **Given** danh sách preset; **When** tôi hover; **Then** preview tức thì ≤ 150 ms. | M | MVP | 3 | FR-125 |
| US-041 | P3 | Là **photographer kỷ yếu**, tôi muốn cài trend pack Tone kem / Hàn / Cổ phục để có look mới mà không tự chỉnh. | **Given** gói pack đã tải; **When** tôi cài; **Then** preset xuất hiện, gỡ được. | S | v1 | 5 | FR-126 |
| US-042 | P4 | Là **freelance portrait photographer**, tôi muốn lưu preset từ ảnh hiện tại để tái dùng look riêng. | **Given** ảnh đã chỉnh; **When** tôi bấm "Lưu preset" chọn nhóm; **Then** preset mới trong danh sách. | M | MVP | 3 | FR-124, FR-118, FR-122 |
| US-043 | P2 | Là **wedding photographer**, tôi muốn áp một phần preset (chỉ màu hoặc chỉ tone) để không ghi đè crop/retouch. | **Given** preset đầy đủ; **When** tôi bỏ chọn nhóm Retouch; **Then** nhóm đó giữ nguyên. | S | MVP | 3 | FR-123 |
| US-044 | P4 | Là **freelance portrait photographer**, tôi muốn nhập LUT .cube và chỉnh Amount để dùng LUT mua sẵn. | **Given** file .cube; **When** tôi kéo vào; **Then** LUT áp dụng ≤ 10 ms, Amount 0–100. | M | MVP | 5 | FR-047, FR-048, FR-127 |
| US-045 | P4 | Là **freelance portrait photographer**, tôi muốn xem ảnh đúng màu trên màn hình wide-gamut và soft-proof sRGB để màu in/web khớp. | **Given** màn hình P3; **When** tôi bật soft-proof; **Then** cảnh báo ngoài gam. | S | v1 | 8 | FR-049, FR-182 |
| US-046 | P2 | Là **wedding photographer**, tôi muốn xuất preset sang .xmp để dùng lại trên Lightroom. | **Given** preset có sẵn; **When** tôi chọn xuất .xmp; **Then** file mở được trên LR Classic. | C | v1 | 3 | FR-121 |
| US-047 | P3 | Là **photographer kỷ yếu**, tôi muốn chọn profile Kỷ yếu/Cổ phục để nhận gợi ý để đúng gu theo ngữ cảnh. | **Given** chọn profile; **When** tôi mở danh sách preset; **Then** 3–5 gợi ý kèm lý do. | C | v1 | 5 | FR-132, FR-128 |

## EP-04 — Masking (Mặt nạ & chỉnh cục bộ)

| ID | Persona | Câu chuyện | Tiêu chí chấp nhận (G/W/T) | MoSCoW | Release | SP | FR |
|---|---|---|---|---|---|---|---|
| US-048 | P4 | Là **freelance portrait photographer**, tôi muốn vẽ brush mask với Auto Mask để chỉnh vùng nhỏ chính xác. | **Given** ảnh chân dung; **When** tôi vẽ brush; **Then** mask bám biên. | M | MVP | 5 | FR-061, FR-072, FR-070 |
| US-049 | P5 | Là **travel/street photographer (Fuji)**, tôi muốn dùng linear/radial gradient để làm tối trời, sáng chủ thể. | **Given** ảnh phong cảnh; **When** tôi kéo gradient; **Then** điều chỉnh mượt ≤ 33 ms. | M | MVP | 3 | FR-062, FR-063, FR-069 |
| US-050 | P4 | Là **freelance portrait photographer**, tôi muốn dùng range mask theo luminance/color để chỉnh vùng sáng/màu cụ thể. | **Given** ảnh cây xanh; **When** tôi tạo Color Range; **Then** chỉ vùng xanh bị ảnh hưởng. | M | MVP | 5 | FR-064, FR-068 |
| US-051 | P4 | Là **freelance portrait photographer**, tôi muốn chọn chủ thể bằng AI để tách chủ thể nhanh. | **Given** ảnh chân dung; **When** tôi bấm Select Subject; **Then** mask IoU ≥ 0,90 < 2 s. | S | v1 | 8 | FR-065 |
| US-052 | P5 | Là **travel/street photographer (Fuji)**, tôi muốn chọn trời bằng AI để chỉnh trời riêng. | **Given** ảnh phong cảnh; **When** tôi bấm Select Sky; **Then** mask trời chính xác. | S | v1 | 5 | FR-066 |
| US-053 | P1 | Là **retoucher ảnh viện**, tôi muốn chọn riêng da/mắt/môi/tóc bằng AI để chỉnh từng phần chân dung. | **Given** ảnh chân dung; **When** tôi chọn Eyes; **Then** mask đúng vùng. | S | v1 | 8 | FR-067, FR-078 |
| US-054 | P5 | Là **travel/street photographer (Fuji)**, tôi muốn xem mask zones sáng/tối để chỉnh chuyên sâu ảnh phong cảnh. | **Given** tôi bật Zones; **When** chọn Lights 2; **Then** mask ánh sáng áp dụng. | C | v1 | 5 | FR-071 |

## EP-05 — Retouch Skin (Làm mịn da & khuyết điểm)

| ID | Persona | Câu chuyện | Tiêu chí chấp nhận (G/W/T) | MoSCoW | Release | SP | FR |
|---|---|---|---|---|---|---|---|
| US-055 | P1 | Là **retoucher ảnh viện**, tôi muốn mịn da 1 click mức Nhẹ/Vừa/Mạnh để xử lý hàng loạt nhanh. | **Given** ảnh chân dung; **When** tôi chọn mức Vừa; **Then** da đều, giữ lỗ chân lông. | M | MVP | 8 | FR-079, FR-083 |
| US-056 | P1 | Là **retoucher ảnh viện**, tôi muốn mịn da kiểu Trung tính xám để đều màu da kiểu ảnh viện. | **Given** ảnh chân dung; **When** tôi bật Neutral Gray; **Then** độ lệch luminance giảm 30%. | S | v1 | 8 | FR-080, FR-096 |
| US-057 | P1 | Là **retoucher ảnh viện**, tôi muốn dùng tách tần số với slider Low/High để kiểm soát tinh. | **Given** ảnh nhiều vết; **When** tôi chỉnh; **Then** không da nhựa. | S | v1 | 8 | FR-081 |
| US-058 | P4 | Là **freelance portrait photographer**, tôi muốn mịn da AI để kết quả tự nhiên hơn. | **Given** GPU hỗ trợ; **When** tôi bật AI; **Then** so với high-pass thắng mù ≥ 60%. | C | v1 | 8 | FR-082 |
| US-059 | P1 | Là **retoucher ảnh viện**, tôi muốn giữ texture da bằng slider để tránh da "nhựa". | **Given** mịn da đang bật; **When** tôi kéo Texture 70; **Then** texture giữ ≥ 70%. | M | MVP | 2 | FR-083 |
| US-060 | P1 | Là **retoucher ảnh viện**, tôi muốn xóa mụn tự động và duyệt từng điểm để tiết kiệm thời gian dặm. | **Given** ảnh nhiều mụn; **When** tôi bấm Auto Blemish; **Then** điểm phát hiện hiện overlay, bỏ chọn được. | S | v1 | 8 | FR-089, FR-090, FR-091, FR-092 |
| US-061 | P1 | Là **retoucher ảnh viện**, tôi muốn spot heal & clone thủ công để dọn bụi, vật nhỏ. | **Given** ảnh có bụi; **When** tôi chấm Heal; **Then** vết biến mất không lộ viền. | M | MVP | 5 | FR-073, FR-074 |
| US-062 | P3 | Là **photographer kỷ yếu**, tôi muốn xóa người/vật thừa bằng AI để dọn nền cho ảnh tập thể. | **Given** ảnh có người đi qua; **When** tôi vẽ lên vật; **Then** vật biến mất < 4 s. | S | v1 | 8 | FR-075, FR-076, FR-077 |
| US-063 | P1 | Là **retoucher ảnh viện**, tôi muốn đều màu da và giảm quầng thâm để da khỏe, tự nhiên. | **Given** da loang đỏ; **When** tôi bật Đều màu; **Then** ΔE giữa vùng giảm 30%. | S | v1 | 5 | FR-084, FR-086, FR-087, FR-085 |
| US-064 | P1 | Là **retoucher ảnh viện**, tôi muốn D&B tự động và bằng tay để làm phẳng ánh sáng da. | **Given** ảnh chân dung; **When** tôi bật Auto D&B; **Then** ánh sáng da đều. | S | v1 | 8 | FR-093, FR-094, FR-095 |
| US-065 | P1 | Là **retoucher ảnh viện**, tôi muốn làm sáng mắt, trắng răng, chỉnh môi để chân dung cuốn hút. | **Given** ảnh chân dung; **When** tôi tăng Sáng mắt; **Then** không ngả màu. | S | v1 | 5 | FR-097, FR-098, FR-099, FR-100, FR-101 |
| US-066 | P2 | Là **wedding photographer**, tôi muốn nhận cảnh báo khi làm mịn quá mức để ảnh vẫn tự nhiên. | **Given** mịn da > ngưỡng; **When** tôi kéo Amount cao; **Then** cảnh báo hiện, có nút "Về mức tự nhiên". | S | v1 | 3 | FR-129, FR-130, FR-131 |

## EP-06 — Face/Body Reshape (Tạo hình mặt & thân)

| ID | Persona | Câu chuyện | Tiêu chí chấp nhận (G/W/T) | MoSCoW | Release | SP | FR |
|---|---|---|---|---|---|---|---|
| US-067 | P1 | Là **retoucher ảnh viện**, tôi muốn chỉnh mắt/cằm/mũi bằng slider dựa landmark để chỉnh nhanh không cần liquify tay. | **Given** chân dung rõ mặt; **When** tôi kéo "Thon gọn mặt"; **Then** mặt biến dạng mượt, không gập. | S | v1 | 8 | FR-102, FR-104 |
| US-068 | P1 | Là **retoucher ảnh viện**, tôi muốn liquify thủ công để sửa chi tiết. | **Given** đã bật Liquify; **When** tôi kéo Push; **Then** vùng đẩy mượt, 60 FPS. | S | v1 | 5 | FR-103 |
| US-069 | P2 | Là **wedding photographer**, tôi muốn nhận cảnh báo biến dạng quá mức để tránh khách phản ánh. | **Given** slider vượt ngưỡng; **When** tôi kéo tiếp; **Then** cảnh báo hiện. | S | v1 | 2 | FR-105 |
| US-070 | P1 | Là **retoucher ảnh viện**, tôi muốn thon eo/chân dài (v2) để chỉnh dáng người. | **Given** ảnh toàn thân; **When** tôi kéo "Thon eo"; **Then** nền không cong. | C | v2 | 8 | FR-106, FR-107 |
| US-071 | P1 | Là **retoucher ảnh viện**, tôi muốn chỉnh tỉ lệ đầu-thân & thủ công (v2) để hoàn thiện dáng. | **Given** tôi mở body; **When** tôi kéo; **Then** ghi nhận v2. | W | v2 | 8 | FR-108, FR-109 |

## EP-07 — Effects (Hiệu ứng glow/ánh sáng/grain)

| ID | Persona | Câu chuyện | Tiêu chí chấp nhận (G/W/T) | MoSCoW | Release | SP | FR |
|---|---|---|---|---|---|---|---|
| US-072 | P5 | Là **travel/street photographer (Fuji)**, tôi muốn thêm film grain để ảnh có chất phim. | **Given** ảnh sạch; **When** tôi kéo Grain Amount; **Then** hạt tự nhiên. | M | MVP | 3 | FR-110 |
| US-073 | P2 | Là **wedding photographer**, tôi muốn thêm vignette bám crop để dẫn mắt vào chủ thể. | **Given** ảnh đã crop; **When** tôi kéo Vignette; **Then** vignette theo khung crop. | M | MVP | 2 | FR-111 |
| US-074 | P6 | Là **social creator/người mới**, tôi muốn thêm glow/halation kiểu phim để ảnh mơ màng, lãng mạn. | **Given** ảnh nền đèn; **When** tôi bật Glow; **Then** vùng sáng tỏa quầng. | S | v1 | 5 | FR-112, FR-113, FR-117 |
| US-075 | P6 | Là **social creator/người mới**, tôi muốn thêm light leak / tia sáng để ảnh nghệ thuật. | **Given** ảnh ngoài nắng; **When** tôi chọn light leak; **Then** overlay screen đúng. | C | v1 | 5 | FR-115, FR-114 |
| US-076 | P6 | Là **social creator/người mới**, tôi muốn lens blur nền (v2) để tách nền. | **Given** có depth; **When** tôi bật; **Then** ghi nhận v2. | W | v2 | 8 | FR-116 |

## EP-08 — Batch & Sync

| ID | Persona | Câu chuyện | Tiêu chí chấp nhận (G/W/T) | MoSCoW | Release | SP | FR |
|---|---|---|---|---|---|---|---|
| US-077 | P2 | Là **wedding photographer**, tôi muốn copy setting từ ảnh A sang 300 ảnh để đồng bộ look cả lễ cưới. | **Given** chọn 300 ảnh; **When** tôi Paste; **Then** ghi sidecar < 3 s. | M | MVP | 3 | FR-133, FR-134 |
| US-078 | P2 | Là **wedding photographer**, tôi muốn Auto Sync khi chỉnh để nhanh hơn. | **Given** chọn 50 ảnh; **When** tôi chỉnh 1 ảnh; **Then** 50 ảnh cập nhật. | S | MVP | 5 | FR-135, FR-136 |
| US-079 | P1 | Là **retoucher ảnh viện**, tôi muốn nhóm ảnh theo từng người để mỗi người một setting. | **Given** ảnh album nhiều người; **When** tôi chạy Nhóm; **Then** đúng ≥ 90%. | S | v1 | 13 | FR-137 |
| US-080 | P1 | Là **retoucher ảnh viện**, tôi muốn batch retouch cho 100 ảnh để giao khách đúng hạn. | **Given** có 100 ảnh; **When** tôi chạy; **Then** ≤ 15 phút. | S | v1 | 8 | FR-138 |
| US-081 | P2 | Là **wedding photographer**, tôi muốn hàng đợi nền có tạm dừng/hủy để tiếp tục làm việc. | **Given** batch chạy; **When** tôi hủy; **Then** hủy < 2 s. | M | MVP | 3 | FR-139 |

## EP-09 — Export

| ID | Persona | Câu chuyện | Tiêu chí chấp nhận (G/W/T) | MoSCoW | Release | SP | FR |
|---|---|---|---|---|---|---|---|
| US-082 | P2 | Là **wedding photographer**, tôi muốn xuất 500 ảnh JPEG theo preset "Web 2048px" để giao nhanh. | **Given** ảnh đã chỉnh; **When** tôi chọn preset; **Then** file đúng kích thước. | M | MVP | 5 | FR-140, FR-141, FR-144, FR-147 |
| US-083 | P3 | Là **photographer kỷ yếu**, tôi muốn đặt tên file theo mẫu {lớp}_{seq} để giao đúng chuẩn. | **Given** mẫu đặt; **When** tôi xuất; **Then** tên đúng, không ghi đè. | M | MVP | 3 | FR-143 |
| US-084 | P4 | Là **freelance portrait photographer**, tôi muốn xuất đúng màu sRGB/Display P3 kèm ICC để ảnh đúng trên web. | **Given** tôi chọn ICC; **When** xuất xong; **Then** ICC nhúng đúng. | M | MVP | 3 | FR-145 |
| US-085 | P6 | Là **social creator/người mới**, tôi muốn xuất preset Zalo/Facebook/Instagram/TikTok để đăng nhanh. | **Given** chọn preset; **When** xuất; **Then** kích thước chuẩn. | S | v1 | 3 | FR-148 |
| US-086 | P2 | Là **wedding photographer**, tôi muốn thêm watermark và xóa GPS để bảo vệ ảnh và quyền riêng tư. | **Given** tùy chọn; **When** xuất; **Then** watermark/GPS đúng. | S | MVP | 5 | FR-146 |
| US-087 | P1 | Là **retoucher ảnh viện**, tôi muốn sharpen đầu ra theo Screen/Matte để ảnh nét khi dùng. | **Given** chọn Screen; **When** xuất; **Then** không halo. | S | MVP | 3 | FR-142 |
| US-088 | P3 | Là **photographer kỷ yếu**, tôi muốn xuất contact sheet để gửi nhanh cho lớp. | **Given** chọn ảnh; **When** tôi chọn; **Then** PDF tạo xong. | C | v1 | 3 | FR-149 |

## EP-10 — Internationalization (Đa ngôn ngữ)

| ID | Persona | Câu chuyện | Tiêu chí chấp nhận (G/W/T) | MoSCoW | Release | SP | FR |
|---|---|---|---|---|---|---|---|
| US-089 | P6 | Là **social creator/người mới**, tôi muốn chuyển UI Việt ↔ English tức thì để dùng khi làm việc nhóm quốc tế. | **Given** app đang mở; **When** tôi đổi ngôn ngữ; **Then** toàn bộ UI đổi < 200 ms. | M | MVP | 5 | FR-156, FR-157, FR-162 |
| US-090 | P5 | Là **travel/street photographer (Fuji)**, tôi muốn đọc đúng dấu tiếng Việt, định dạng số/ngày để không lỗi hiển thị. | **Given** ngôn ngữ vi; **When** tôi xem UI; **Then** font đầy đủ dấu, 1.234,5. | M | MVP | 3 | FR-159, FR-161, FR-163 |
| US-091 | P6 | Là **social creator/người mới**, tôi muốn thuật ngữ ảnh nhất quán tiếng Việt để dễ hiểu và học. | **Given** vi; **When** tôi mở các panel; **Then** dùng đúng thuật ngữ. | S | MVP | 2 | FR-163, FR-158 |
| US-092 | P1 | Là **retoucher ảnh viện**, tôi muốn thêm ngôn ngữ 中文 sau này không phải sửa code để mở rộng thị trường. | **Given** locale mới; **When** tôi thêm zh.json; **Then** app dùng được. | C | v2 | 3 | FR-158, FR-160 |

## EP-11 — Help, Tooltip & Onboarding

| ID | Persona | Câu chuyện | Tiêu chí chấp nhận (G/W/T) | MoSCoW | Release | SP | FR |
|---|---|---|---|---|---|---|---|
| US-093 | P6 | Là **social creator/người mới**, tôi muốn di chuột lên mọi control xem tooltip để biết công dụng. | **Given** hover 0,4 s; **When** tôi đứng yên; **Then** tooltip ngắn hiện. | M | MVP | 5 | FR-164 |
| US-094 | P6 | Là **social creator/người mới**, tôi muốn giữ chuột để xem tooltip chi tiết để hiểu khi nào dùng. | **Given** hover 1,2 s; **When** tôi giữ; **Then** tooltip dài có ví dụ. | M | MVP | 8 | FR-165 |
| US-095 | P6 | Là **social creator/người mới**, tôi muốn mở sổ hướng dẫn offline để học mà không cần Internet. | **Given** F1; **When** tôi mở; **Then** ≥ 40 bài, tìm kiếm. | M | MVP | 13 | FR-166, FR-167, FR-170 |
| US-096 | P6 | Là **social creator/người mới**, tôi muốn xem ảnh trước/sau trong tooltip để hiểu tác dụng. | **Given** tooltip dài; **When** hover; **Then** ảnh minh họa. | S | v1 | 5 | FR-168, FR-169 |
| US-097 | P4 | Là **freelance portrait photographer**, tôi muốn xem bảng phím tắt để làm nhanh. | **Given** ? nhấn; **When** mở; **Then** danh sách đúng. | S | MVP | 2 | FR-171 |
| US-098 | P6 | Là **social creator/người mới**, tôi muốn đi qua tour 5 bước lần đầu để bắt đầu nhanh. | **Given** lần chạy đầu; **When** tôi làm tour; **Then** ≤ 3 phút. | S | MVP | 5 | FR-172, FR-173 |
| US-099 | P6 | Là **social creator/người mới**, tôi muốn thử trên ảnh mẫu để không cần có ảnh. | **Given** tour; **When** tôi mở ảnh mẫu; **Then** mở được. | S | MVP | 3 | FR-174, FR-175 |

## EP-12 — Settings & Performance

| ID | Persona | Câu chuyện | Tiêu chí chấp nhận (G/W/T) | MoSCoW | Release | SP | FR |
|---|---|---|---|---|---|---|---|
| US-100 | P5 | Là **travel/street photographer (Fuji)**, tôi muốn chọn GPU/backend để tận dụng GPU rời. | **Given** có 2 GPU; **When** tôi chọn GPU; **Then** áp dụng < 5 s. | M | MVP | 5 | FR-176, FR-178 |
| US-101 | P6 | Là **social creator/người mới**, tôi muốn quản lý cache và đổi giao diện sáng/tối để tiết kiệm ổ cứng. | **Given** cache lớn; **When** tôi đặt giới hạn; **Then** dọn LRU. | M | MVP | 3 | FR-177, FR-180, FR-181 |
| US-102 | P4 | Là **freelance portrait photographer**, tôi muốn tùy chỉnh phím tắt để giống Lightroom. | **Given** menu; **When** tôi gán; **Then** không xung đột. | S | v1 | 3 | FR-179 |
| US-103 | P1 | Là **retoucher ảnh viện**, tôi muốn undo/redo và xem history để an tâm khi chỉnh. | **Given** đã chỉnh 50 bước; **When** tôi Ctrl+Z; **Then** quay lại. | M | MVP | 5 | FR-150, FR-151, FR-155 |
| US-104 | P1 | Là **retoucher ảnh viện**, tôi muốn lưu snapshot để thử nhiều hướng. | **Given** đang chỉnh; **When** tôi tạo snapshot; **Then** khôi phục được. | S | MVP | 3 | FR-152 |
| US-105 | P2 | Là **wedding photographer**, tôi muốn tự động lưu sidecar để không mất việc khi mất điện. | **Given** chỉnh xong; **When** app crash; **Then** mở lại còn nguyên. | M | MVP | 5 | FR-153 |
| US-106 | P5 | Là **travel/street photographer (Fuji)**, tôi muốn giới hạn RAM và số thread để máy yếu vẫn mượt. | **Given** máy 8GB; **When** tôi chọn Low; **Then** giữ ≥ 30 FPS. | S | MVP | 3 | FR-178 |
| US-107 | P3 | Là **photographer kỷ yếu**, tôi muốn bản sao ảo nhiều phiên bản để thử nhiều look (v2). | **Given** ảnh; **When** tôi tạo bản sao; **Then** có 2 phiên bản. | C | v2 | 8 | FR-154 |

## EP-13 — License & Update

| ID | Persona | Câu chuyện | Tiêu chí chấp nhận (G/W/T) | MoSCoW | Release | SP | FR |
|---|---|---|---|---|---|---|---|
| US-108 | P4 | Là **freelance portrait photographer**, tôi muốn dùng thử 14 ngày để thử trước khi mua. | **Given** mới cài; **When** tôi dùng; **Then** đủ tính năng. | S | MVP | 5 | FR-183 |
| US-109 | P4 | Là **freelance portrait photographer**, tôi muốn kích hoạt key mua đứt để dùng vĩnh viễn. | **Given** có key; **When** tôi nhập; **Then** < 5 s. | M | MVP | 5 | FR-184, FR-187 |
| US-110 | P2 | Là **wedding photographer**, tôi muốn kích hoạt offline để máy studio không có Internet. | **Given** máy offline; **When** tôi làm challenge/response; **Then** xong. | S | MVP | 8 | FR-185, FR-186 |
| US-111 | P6 | Là **social creator/người mới**, tôi muốn bật/tắt kiểm tra cập nhật để chủ động. | **Given** cài đặt; **When** tôi tắt; **Then** không kiểm tra. | M | MVP | 2 | FR-188 |
| US-112 | P4 | Là **freelance portrait photographer**, tôi muốn cập nhật không rủi ro và rollback để an tâm cập nhật. | **Given** có bản mới; **When** tôi cài; **Then** thất bại vẫn giữ bản cũ. | S | v1 | 8 | FR-189, FR-190, FR-191, FR-192 |
| US-113 | P6 | Là **social creator/người mới**, tôi muốn quyết định gửi crash report hay không để riêng tư. | **Given** lần đầu; **When** tôi đồng ý/không; **Then** không gửi nếu không. | S | MVP | 3 | FR-193, FR-194, FR-196 |
| US-114 | P1 | Là **retoucher ảnh viện**, tôi muốn xuất gói chẩn đoán để nhờ hỗ trợ. | **Given** lỗi; **When** tôi xuất; **Then** zip không chứa ảnh. | S | MVP | 2 | FR-195 |

