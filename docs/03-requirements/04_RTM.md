# 04 — Requirements Traceability Matrix (RTM)

| Mục | Nội dung |
|---|---|
| Mục đích | Truy vết hai chiều: yêu cầu (FR/NFR) ↔ User Story ↔ loại test ↔ release. |
| Phạm vi | Toàn bộ FR và NFR; ID test case chi tiết do QA gán (TC-<LOẠI>-<MODULE>-nnn) |
| Chủ sở hữu | BA + QA |
| Trạng thái | Draft v0.1 |
| Liên kết liên quan | 01_SRS_FUNCTIONAL.md, 02_NFR.md, ../02-ba/03_USER_STORIES.md, ../08-qa/ |

## Quy ước TC
- `TC-UNIT-<MOD>-nnn`: unit test Rust/TS; `TC-INT-<MOD>-nnn`: integration; `TC-E2E-<MOD>-nnn`: Playwright/tauri-driver; `TC-PERF-<MOD>-nnn`: benchmark criterion/đo thực tế; `TC-GOLD-<MOD>-nnn`: golden image (ΔE2000/SSIM).
- Cột "Test" liệt kê các tiền tố bắt buộc; QA chi tiết hóa số thứ tự trong 08-qa.
- Mỗi yêu cầu chỉ được đóng khi tất cả loại test bắt buộc đạt (xem 05_ACCEPTANCE_CRITERIA_MVP.md).

## 1. RTM chức năng (FR)
| FR | Tên | US | Test | Release |
|---|---|---|---|---|
| FR-001 | Mở RAW đa hãng | US-001 | TC-UNIT-IMP-*, TC-INT-IMP-*, TC-PERF-IMP-* | MVP |
| FR-002 | Mở ảnh chuẩn | US-005 | TC-UNIT-IMP-*, TC-INT-IMP-*, TC-PERF-IMP-* | MVP |
| FR-003 | Duyệt theo thư mục (không catalog) | US-002 | TC-UNIT-IMP-*, TC-INT-IMP-*, TC-PERF-IMP-* | MVP |
| FR-004 | Kéo-thả & liên kết file | US-003 | TC-UNIT-IMP-*, TC-INT-IMP-*, TC-PERF-IMP-* | MVP |
| FR-005 | Nhập từ thẻ nhớ | US-004 | TC-UNIT-IMP-*, TC-INT-IMP-*, TC-PERF-IMP-* | v1 |
| FR-006 | Hiển thị JPEG nhúng trước | US-001 | TC-UNIT-IMP-*, TC-INT-IMP-*, TC-PERF-IMP-* | MVP |
| FR-007 | Đọc metadata | US-011 | TC-UNIT-IMP-*, TC-INT-IMP-*, TC-PERF-IMP-* | MVP |
| FR-008 | Demosaic X-Trans chất lượng cao | US-001 | TC-UNIT-IMP-*, TC-INT-IMP-*, TC-PERF-IMP-* | MVP |
| FR-009 | Xử lý file lỗi/không hỗ trợ | US-001 | TC-UNIT-IMP-*, TC-INT-IMP-*, TC-PERF-IMP-* | MVP |
| FR-010 | Theo dõi thư mục | US-012 | TC-UNIT-IMP-*, TC-INT-IMP-*, TC-PERF-IMP-* | v1 |
| FR-011 | Lưới thumbnail ảo hóa | US-002 | TC-INT-LIB-*, TC-E2E-LIB-*, TC-PERF-LIB-* | MVP |
| FR-012 | Cache thumbnail SQLite | US-002 | TC-INT-LIB-*, TC-E2E-LIB-*, TC-PERF-LIB-* | MVP |
| FR-013 | Sao, cờ, nhãn màu | US-006 | TC-INT-LIB-*, TC-E2E-LIB-*, TC-PERF-LIB-* | MVP |
| FR-014 | Lọc & sắp xếp | US-007 | TC-INT-LIB-*, TC-E2E-LIB-*, TC-PERF-LIB-* | MVP |
| FR-015 | Xem loupe & filmstrip | US-006 | TC-INT-LIB-*, TC-E2E-LIB-*, TC-PERF-LIB-* | MVP |
| FR-016 | So sánh 2–4 ảnh | US-008 | TC-INT-LIB-*, TC-E2E-LIB-*, TC-PERF-LIB-* | v1 |
| FR-017 | Lọc ảnh nhắm mắt/mờ (AI) | US-009 | TC-INT-LIB-*, TC-E2E-LIB-*, TC-PERF-LIB-* | v1 |
| FR-018 | Thao tác file an toàn | US-010 | TC-INT-LIB-*, TC-E2E-LIB-*, TC-PERF-LIB-* | MVP |
| FR-019 | Tìm kiếm trong thư mục | US-013 | TC-INT-LIB-*, TC-E2E-LIB-*, TC-PERF-LIB-* | v1 |
| FR-020 | Từ khóa & ghi chú | US-013 | TC-INT-LIB-*, TC-E2E-LIB-*, TC-PERF-LIB-* | v1 |
| FR-021 | Cân bằng trắng | US-014 | TC-UNIT-DEV-*, TC-GOLD-DEV-*, TC-E2E-DEV-*, TC-PERF-DEV-* | MVP |
| FR-022 | Phơi sáng & tương phản | US-015 | TC-UNIT-DEV-*, TC-GOLD-DEV-*, TC-E2E-DEV-*, TC-PERF-DEV-* | MVP |
| FR-023 | Highlights/Shadows/Whites/Blacks | US-016 | TC-UNIT-DEV-*, TC-GOLD-DEV-*, TC-E2E-DEV-*, TC-PERF-DEV-* | MVP |
| FR-024 | Texture/Clarity/Dehaze | US-017 | TC-UNIT-DEV-*, TC-GOLD-DEV-*, TC-E2E-DEV-*, TC-PERF-DEV-* | MVP |
| FR-025 | Vibrance & Saturation | US-017 | TC-UNIT-DEV-*, TC-GOLD-DEV-*, TC-E2E-DEV-*, TC-PERF-DEV-* | MVP |
| FR-026 | Auto tone / One-click | US-018 | TC-UNIT-DEV-*, TC-GOLD-DEV-*, TC-E2E-DEV-*, TC-PERF-DEV-* | MVP |
| FR-027 | Histogram & cảnh báo clipping | US-021 | TC-UNIT-DEV-*, TC-GOLD-DEV-*, TC-E2E-DEV-*, TC-PERF-DEV-* | MVP |
| FR-028 | So sánh Trước/Sau | US-020 | TC-UNIT-DEV-*, TC-GOLD-DEV-*, TC-E2E-DEV-*, TC-PERF-DEV-* | MVP |
| FR-029 | Zoom & pan | US-022, US-031 | TC-UNIT-DEV-*, TC-GOLD-DEV-*, TC-E2E-DEV-*, TC-PERF-DEV-* | MVP |
| FR-030 | UI 3 tầng | US-019 | TC-UNIT-DEV-*, TC-GOLD-DEV-*, TC-E2E-DEV-*, TC-PERF-DEV-* | MVP |
| FR-031 | Reset & giá trị mặc định | US-023 | TC-UNIT-DEV-*, TC-GOLD-DEV-*, TC-E2E-DEV-*, TC-PERF-DEV-* | MVP |
| FR-032 | Nhập số & phím tắt slider | US-023 | TC-UNIT-DEV-*, TC-GOLD-DEV-*, TC-E2E-DEV-*, TC-PERF-DEV-* | MVP |
| FR-033 | Xoay/lật ảnh | US-027 | TC-UNIT-DEV-*, TC-GOLD-DEV-*, TC-E2E-DEV-*, TC-PERF-DEV-* | MVP |
| FR-034 | Point curve | US-036 | TC-UNIT-CRV-*, TC-GOLD-CRV-* | MVP |
| FR-035 | Parametric curve | US-036 | TC-UNIT-CRV-*, TC-GOLD-CRV-* | MVP |
| FR-036 | Curve từng kênh RGB | US-036 | TC-UNIT-CRV-*, TC-GOLD-CRV-* | MVP |
| FR-037 | Fade/nâng điểm đen nhanh | US-036 | TC-UNIT-CRV-*, TC-GOLD-CRV-* | MVP |
| FR-038 | HSL 8 dải màu | US-034 | TC-UNIT-HSL-*, TC-GOLD-HSL-* | MVP |
| FR-039 | Công cụ chọn màu trực tiếp (TAT) | US-034 | TC-UNIT-HSL-*, TC-GOLD-HSL-* | MVP |
| FR-040 | Point Color | US-035 | TC-UNIT-HSL-*, TC-GOLD-HSL-* | v1 |
| FR-041 | Hỗ trợ tông da | US-035 | TC-UNIT-HSL-*, TC-GOLD-HSL-* | v1 |
| FR-042 | Color grading 3 vùng | US-037 | TC-UNIT-CG-*, TC-GOLD-CG-* | MVP |
| FR-043 | Blending & Balance | US-037 | TC-UNIT-CG-*, TC-GOLD-CG-* | MVP |
| FR-044 | Wheel Global | US-037 | TC-UNIT-CG-*, TC-GOLD-CG-* | v1 |
| FR-045 | Profile camera | US-029 | TC-UNIT-PRF-*, TC-GOLD-PRF-* | MVP |
| FR-046 | Mô phỏng film Fuji | US-030 | TC-UNIT-PRF-*, TC-GOLD-PRF-* | v1 |
| FR-047 | Nhập LUT .cube 3D | US-044 | TC-UNIT-PRF-*, TC-GOLD-PRF-* | MVP |
| FR-048 | Amount cho LUT | US-044 | TC-UNIT-PRF-*, TC-GOLD-PRF-* | MVP |
| FR-049 | Quản lý màu & ICC | US-045 | TC-UNIT-PRF-*, TC-GOLD-PRF-* | v1 |
| FR-050 | Sharpening | US-025 | TC-GOLD-DET-*, TC-PERF-DET-* | MVP |
| FR-051 | Giảm nhiễu cổ điển | US-025 | TC-GOLD-DET-*, TC-PERF-DET-* | MVP |
| FR-052 | AI denoise | US-026 | TC-GOLD-DET-*, TC-PERF-DET-* | v1 |
| FR-053 | Super resolution | US-032 | TC-GOLD-DET-*, TC-PERF-DET-* | v2 |
| FR-054 | Hiệu chỉnh ống kính | US-024 | TC-UNIT-OPT-*, TC-GOLD-OPT-* | MVP |
| FR-055 | Khử quang sai màu | US-024 | TC-UNIT-OPT-*, TC-GOLD-OPT-* | MVP |
| FR-056 | Vignette ống kính | US-024 | TC-UNIT-OPT-*, TC-GOLD-OPT-* | MVP |
| FR-057 | Crop & tỉ lệ | US-027 | TC-UNIT-GEO-*, TC-GOLD-GEO-* | MVP |
| FR-058 | Straighten | US-027 | TC-UNIT-GEO-*, TC-GOLD-GEO-* | MVP |
| FR-059 | Biến đổi phối cảnh | US-028 | TC-UNIT-GEO-*, TC-GOLD-GEO-* | v1 |
| FR-060 | Upright tự động | US-033 | TC-UNIT-GEO-*, TC-GOLD-GEO-* | v2 |
| FR-061 | Brush mask | US-048 | TC-UNIT-MSK-*, TC-GOLD-MSK-*, TC-E2E-MSK-* | MVP |
| FR-062 | Linear gradient | US-049 | TC-UNIT-MSK-*, TC-GOLD-MSK-*, TC-E2E-MSK-* | MVP |
| FR-063 | Radial gradient | US-049 | TC-UNIT-MSK-*, TC-GOLD-MSK-*, TC-E2E-MSK-* | MVP |
| FR-064 | Range mask (Luminance/Color) | US-050 | TC-UNIT-MSK-*, TC-GOLD-MSK-*, TC-E2E-MSK-* | MVP |
| FR-065 | AI chọn chủ thể | US-051 | TC-UNIT-MSK-*, TC-GOLD-MSK-*, TC-E2E-MSK-* | v1 |
| FR-066 | AI chọn trời | US-052 | TC-UNIT-MSK-*, TC-GOLD-MSK-*, TC-E2E-MSK-* | v1 |
| FR-067 | AI chọn phần người | US-053 | TC-UNIT-MSK-*, TC-GOLD-MSK-*, TC-E2E-MSK-* | v1 |
| FR-068 | Kết hợp mask | US-050 | TC-UNIT-MSK-*, TC-GOLD-MSK-*, TC-E2E-MSK-* | MVP |
| FR-069 | Invert/Feather/Refine | US-049 | TC-UNIT-MSK-*, TC-GOLD-MSK-*, TC-E2E-MSK-* | MVP |
| FR-070 | Hiển thị overlay | US-048 | TC-UNIT-MSK-*, TC-GOLD-MSK-*, TC-E2E-MSK-* | MVP |
| FR-071 | Luminosity zones preview | US-054 | TC-UNIT-MSK-*, TC-GOLD-MSK-*, TC-E2E-MSK-* | v1 |
| FR-072 | Điều chỉnh cục bộ | US-048 | TC-UNIT-MSK-*, TC-GOLD-MSK-*, TC-E2E-MSK-* | MVP |
| FR-073 | Spot heal | US-061 | TC-GOLD-HEAL-*, TC-E2E-HEAL-* | MVP |
| FR-074 | Clone | US-061 | TC-GOLD-HEAL-*, TC-E2E-HEAL-* | MVP |
| FR-075 | Xóa vật thể bằng AI | US-062 | TC-GOLD-HEAL-*, TC-E2E-HEAL-* | v1 |
| FR-076 | Visualize Spots | US-062 | TC-GOLD-HEAL-*, TC-E2E-HEAL-* | v1 |
| FR-077 | Quét bụi cảm biến tự động | US-062 | TC-GOLD-HEAL-*, TC-E2E-HEAL-* | v1 |
| FR-078 | Mask da từ face parsing | US-053 | TC-GOLD-SKIN-*, TC-PERF-SKIN-*, TC-E2E-SKIN-* | v1 |
| FR-079 | Mịn da High-pass (giữ chi tiết) | US-055 | TC-GOLD-SKIN-*, TC-PERF-SKIN-*, TC-E2E-SKIN-* | MVP |
| FR-080 | Mịn da Trung tính xám (Neutral Gray D&B) | US-056 | TC-GOLD-SKIN-*, TC-PERF-SKIN-*, TC-E2E-SKIN-* | v1 |
| FR-081 | Mịn da Tách tần số (Frequency Separation) | US-057 | TC-GOLD-SKIN-*, TC-PERF-SKIN-*, TC-E2E-SKIN-* | v1 |
| FR-082 | Mịn da AI | US-058 | TC-GOLD-SKIN-*, TC-PERF-SKIN-*, TC-E2E-SKIN-* | v1 |
| FR-083 | Giữ texture da | US-055, US-059 | TC-GOLD-SKIN-*, TC-PERF-SKIN-*, TC-E2E-SKIN-* | MVP |
| FR-084 | Đều màu da | US-063 | TC-GOLD-SKIN-*, TC-PERF-SKIN-*, TC-E2E-SKIN-* | v1 |
| FR-085 | Làm mờ nếp nhăn | US-063 | TC-GOLD-SKIN-*, TC-PERF-SKIN-*, TC-E2E-SKIN-* | v1 |
| FR-086 | Giảm quầng thâm | US-063 | TC-GOLD-SKIN-*, TC-PERF-SKIN-*, TC-E2E-SKIN-* | v1 |
| FR-087 | Giảm đỏ da/mạch máu | US-063 | TC-GOLD-SKIN-*, TC-PERF-SKIN-*, TC-E2E-SKIN-* | v1 |
| FR-088 | Cool-white/Warm-white | US-035 | TC-GOLD-SKIN-*, TC-PERF-SKIN-*, TC-E2E-SKIN-* | v1 |
| FR-089 | Tự phát hiện mụn/khuyết điểm | US-060 | TC-GOLD-BLM-*, TC-E2E-BLM-* | v1 |
| FR-090 | Xóa khuyết điểm tự động | US-060 | TC-GOLD-BLM-*, TC-E2E-BLM-* | v1 |
| FR-091 | Duyệt/loại bỏ từng điểm | US-060 | TC-GOLD-BLM-*, TC-E2E-BLM-* | v1 |
| FR-092 | Giữ nốt ruồi | US-060 | TC-GOLD-BLM-*, TC-E2E-BLM-* | v1 |
| FR-093 | D&B bằng tay | US-064 | TC-GOLD-DB-*, TC-E2E-DB-* | MVP |
| FR-094 | D&B tự động | US-064 | TC-GOLD-DB-*, TC-E2E-DB-* | v1 |
| FR-095 | Tạo khối khuôn mặt | US-064 | TC-GOLD-DB-*, TC-E2E-DB-* | v1 |
| FR-096 | Hiển thị lớp quan sát | US-056 | TC-GOLD-DB-*, TC-E2E-DB-* | v1 |
| FR-097 | Sáng mắt | US-065 | TC-GOLD-EYE-* | v1 |
| FR-098 | Giảm đỏ mắt/mạch máu | US-065 | TC-GOLD-EYE-* | v1 |
| FR-099 | Làm nét mắt | US-065 | TC-GOLD-EYE-* | v1 |
| FR-100 | Trắng răng | US-065 | TC-GOLD-TEETH-* | v1 |
| FR-101 | Chỉnh màu môi | US-065 | TC-GOLD-LIP-* | v1 |
| FR-102 | Liquify mặt theo landmark | US-067 | TC-GOLD-LIQ-*, TC-E2E-LIQ-* | v1 |
| FR-103 | Liquify thủ công | US-068 | TC-GOLD-LIQ-*, TC-E2E-LIQ-* | v1 |
| FR-104 | Overlay landmark | US-067 | TC-GOLD-LIQ-*, TC-E2E-LIQ-* | v1 |
| FR-105 | Guardrail liquify | US-069 | TC-GOLD-LIQ-*, TC-E2E-LIQ-* | v1 |
| FR-106 | Thon eo | US-070 | TC-GOLD-BODY-*, TC-E2E-BODY-* | v2 |
| FR-107 | Chân dài | US-070 | TC-GOLD-BODY-*, TC-E2E-BODY-* | v2 |
| FR-108 | Đầu-thân | US-071 | TC-GOLD-BODY-*, TC-E2E-BODY-* | v2 |
| FR-109 | Reshape thủ công | US-071 | TC-GOLD-BODY-*, TC-E2E-BODY-* | v2 |
| FR-110 | Film grain | US-072 | TC-GOLD-FX-*, TC-PERF-FX-* | MVP |
| FR-111 | Vignette sau crop | US-073 | TC-GOLD-FX-*, TC-PERF-FX-* | MVP |
| FR-112 | Glow/Bloom | US-074 | TC-GOLD-FX-*, TC-PERF-FX-* | v1 |
| FR-113 | Halation | US-074 | TC-GOLD-FX-*, TC-PERF-FX-* | v1 |
| FR-114 | Light rays (tia sáng) | US-075 | TC-GOLD-FX-*, TC-PERF-FX-* | v1 |
| FR-115 | Light leak (漏光) | US-075 | TC-GOLD-FX-*, TC-PERF-FX-* | v1 |
| FR-116 | Lens blur | US-076 | TC-GOLD-FX-*, TC-PERF-FX-* | v2 |
| FR-117 | Soft focus | US-074 | TC-GOLD-FX-*, TC-PERF-FX-* | v1 |
| FR-118 | Định dạng preset JSON | US-042 | TC-UNIT-PRE-*, TC-INT-PRE-*, TC-GOLD-PRE-* | MVP |
| FR-119 | Áp dụng preset + Amount | US-039 | TC-UNIT-PRE-*, TC-INT-PRE-*, TC-GOLD-PRE-* | MVP |
| FR-120 | Nhập preset .xmp Lightroom/ACR | US-038 | TC-UNIT-PRE-*, TC-INT-PRE-*, TC-GOLD-PRE-* | MVP |
| FR-121 | Xuất .xmp | US-046 | TC-UNIT-PRE-*, TC-INT-PRE-*, TC-GOLD-PRE-* | v1 |
| FR-122 | Quản lý preset | US-042 | TC-UNIT-PRE-*, TC-INT-PRE-*, TC-GOLD-PRE-* | MVP |
| FR-123 | Áp một phần preset | US-043 | TC-UNIT-PRE-*, TC-INT-PRE-*, TC-GOLD-PRE-* | MVP |
| FR-124 | Tạo preset từ ảnh | US-042 | TC-UNIT-PRE-*, TC-INT-PRE-*, TC-GOLD-PRE-* | MVP |
| FR-125 | Preview khi di chuột | US-040 | TC-UNIT-PRE-*, TC-INT-PRE-*, TC-GOLD-PRE-* | MVP |
| FR-126 | Gói trend pack | US-041 | TC-UNIT-PRE-*, TC-INT-PRE-*, TC-GOLD-PRE-* | v1 |
| FR-127 | Preset kèm LUT | US-044 | TC-UNIT-PRE-*, TC-INT-PRE-*, TC-GOLD-PRE-* | MVP |
| FR-128 | Profile ngữ cảnh chụp | US-047 | TC-UNIT-CTX-*, TC-UNIT-GRD-008…009, TC-INT-GRD-004, TC-E2E-CTX-* | v1 |
| FR-129 | Cảnh báo "lạm dụng làm đẹp" | US-066 | TC-UNIT-CTX-*, TC-UNIT-GRD-001…006, TC-UNIT-GRD-010, TC-PERF-GRD-001, TC-INT-GRD-001, TC-INT-GRD-005, TC-E2E-CTX-* | v1 |
| FR-130 | Profile tông da | US-066 | TC-UNIT-CTX-*, TC-UNIT-GRD-004, TC-E2E-CTX-* | v1 |
| FR-131 | Profile tùy chỉnh | US-066 | TC-UNIT-CTX-*, TC-E2E-CTX-* | v1 |
| FR-132 | Gợi ý preset theo ngữ cảnh | US-047 | TC-UNIT-CTX-*, TC-E2E-CTX-* | v1 |
| FR-133 | Copy/Paste settings | US-077 | TC-INT-BAT-*, TC-PERF-BAT-* | MVP |
| FR-134 | Sync nhiều ảnh | US-077 | TC-INT-BAT-*, TC-PERF-BAT-* | MVP |
| FR-135 | Auto sync | US-078 | TC-INT-BAT-*, TC-PERF-BAT-* | MVP |
| FR-136 | Match exposure/WB | US-078 | TC-INT-BAT-*, TC-PERF-BAT-* | v1 |
| FR-137 | Nhóm theo người | US-079 | TC-INT-BAT-*, TC-PERF-BAT-* | v1 |
| FR-138 | Batch retouch | US-080 | TC-INT-BAT-*, TC-PERF-BAT-* | v1 |
| FR-139 | Hàng đợi tác vụ | US-081 | TC-INT-BAT-*, TC-PERF-BAT-* | MVP |
| FR-140 | Định dạng xuất | US-082 | TC-INT-EXP-*, TC-GOLD-EXP-*, TC-PERF-EXP-* | MVP |
| FR-141 | Thay đổi kích thước | US-082 | TC-INT-EXP-*, TC-GOLD-EXP-*, TC-PERF-EXP-* | MVP |
| FR-142 | Sharpen đầu ra | US-087 | TC-INT-EXP-*, TC-GOLD-EXP-*, TC-PERF-EXP-* | MVP |
| FR-143 | Đặt tên file | US-083 | TC-INT-EXP-*, TC-GOLD-EXP-*, TC-PERF-EXP-* | MVP |
| FR-144 | Preset export | US-082 | TC-INT-EXP-*, TC-GOLD-EXP-*, TC-PERF-EXP-* | MVP |
| FR-145 | Không gian màu xuất | US-084 | TC-INT-EXP-*, TC-GOLD-EXP-*, TC-PERF-EXP-* | MVP |
| FR-146 | Metadata & watermark | US-086 | TC-INT-EXP-*, TC-GOLD-EXP-*, TC-PERF-EXP-* | MVP |
| FR-147 | Xuất batch song song | US-082 | TC-INT-EXP-*, TC-GOLD-EXP-*, TC-PERF-EXP-* | MVP |
| FR-148 | Xuất mạng xã hội | US-085 | TC-INT-EXP-*, TC-GOLD-EXP-*, TC-PERF-EXP-* | v1 |
| FR-149 | Contact sheet | US-088 | TC-INT-EXP-*, TC-GOLD-EXP-*, TC-PERF-EXP-* | v1 |
| FR-150 | Undo/Redo | US-103 | TC-UNIT-HIST-*, TC-INT-HIST-* | MVP |
| FR-151 | Panel History | US-103 | TC-UNIT-HIST-*, TC-INT-HIST-* | MVP |
| FR-152 | Snapshots | US-104 | TC-UNIT-HIST-*, TC-INT-HIST-* | MVP |
| FR-153 | Autosave sidecar | US-105 | TC-UNIT-HIST-*, TC-INT-HIST-* | MVP |
| FR-154 | Bản sao ảo | US-107 | TC-UNIT-HIST-*, TC-INT-HIST-* | v2 |
| FR-155 | Khôi phục ảnh gốc | US-103 | TC-UNIT-HIST-*, TC-INT-HIST-* | MVP |
| FR-156 | Chuyển ngôn ngữ runtime | US-089 | TC-UNIT-I18N-*, TC-E2E-I18N-* | MVP |
| FR-157 | Mặc định tiếng Việt | US-089 | TC-UNIT-I18N-*, TC-E2E-I18N-* | MVP |
| FR-158 | File locale vi.json/en.json | US-091, US-092 | TC-UNIT-I18N-*, TC-E2E-I18N-* | MVP |
| FR-159 | Định dạng số/ngày/đơn vị | US-090 | TC-UNIT-I18N-*, TC-E2E-I18N-* | MVP |
| FR-160 | Lint chuỗi hardcode | US-092 | TC-UNIT-I18N-*, TC-E2E-I18N-* | MVP |
| FR-161 | Font hỗ trợ tiếng Việt | US-090 | TC-UNIT-I18N-*, TC-E2E-I18N-* | MVP |
| FR-162 | Fallback & thiếu key | US-089 | TC-UNIT-I18N-*, TC-E2E-I18N-* | MVP |
| FR-163 | Thuật ngữ nhất quán | US-090, US-091 | TC-UNIT-I18N-*, TC-E2E-I18N-* | MVP |
| FR-164 | Tooltip ngắn | US-093 | TC-UNIT-TIP-*, TC-E2E-TIP-* | MVP |
| FR-165 | Tooltip chi tiết | US-094 | TC-UNIT-TIP-*, TC-E2E-TIP-* | MVP |
| FR-166 | Sổ hướng dẫn tích hợp | US-095 | TC-UNIT-TIP-*, TC-E2E-TIP-* | MVP |
| FR-167 | F1 theo ngữ cảnh | US-095 | TC-UNIT-TIP-*, TC-E2E-TIP-* | MVP |
| FR-168 | Minh họa trực quan | US-096 | TC-UNIT-TIP-*, TC-E2E-TIP-* | v1 |
| FR-169 | Từ điển thuật ngữ | US-096 | TC-UNIT-TIP-*, TC-E2E-TIP-* | v1 |
| FR-170 | Tìm lệnh & hướng dẫn | US-095 | TC-UNIT-TIP-*, TC-E2E-TIP-* | v1 |
| FR-171 | Bảng phím tắt | US-097 | TC-UNIT-TIP-*, TC-E2E-TIP-* | MVP |
| FR-172 | Tour giới thiệu | US-098 | TC-E2E-ONB-* | MVP |
| FR-173 | Chọn trình độ | US-019, US-098 | TC-E2E-ONB-* | MVP |
| FR-174 | Ảnh mẫu tích hợp | US-099 | TC-E2E-ONB-* | MVP |
| FR-175 | Checklist khởi đầu | US-099 | TC-E2E-ONB-* | v1 |
| FR-176 | Chọn GPU/backend | US-100 | TC-INT-SET-*, TC-E2E-SET-* | MVP |
| FR-177 | Quản lý cache | US-101 | TC-INT-SET-*, TC-E2E-SET-* | MVP |
| FR-178 | Chất lượng preview | US-100, US-106 | TC-INT-SET-*, TC-E2E-SET-* | MVP |
| FR-179 | Tùy chỉnh phím tắt | US-102 | TC-INT-SET-*, TC-E2E-SET-* | v1 |
| FR-180 | Giao diện | US-101 | TC-INT-SET-*, TC-E2E-SET-* | MVP |
| FR-181 | Đường dẫn & sidecar | US-101 | TC-INT-SET-*, TC-E2E-SET-* | MVP |
| FR-182 | Hiệu chuẩn màn hình | US-045 | TC-INT-SET-*, TC-E2E-SET-* | v1 |
| FR-183 | Dùng thử | US-108 | TC-INT-LIC-*, TC-E2E-LIC-* | MVP |
| FR-184 | Kích hoạt license | US-109 | TC-INT-LIC-*, TC-E2E-LIC-* | MVP |
| FR-185 | Kích hoạt offline | US-110 | TC-INT-LIC-*, TC-E2E-LIC-* | MVP |
| FR-186 | Quản lý thiết bị | US-110 | TC-INT-LIC-*, TC-E2E-LIC-* | MVP |
| FR-187 | Chống giả mạo nhẹ | US-109 | TC-UNIT-LIC-*, TC-INT-LIC-*, TC-E2E-LIC-* | MVP |
| FR-188 | Kiểm tra cập nhật | US-111 | TC-INT-UPD-*, TC-E2E-UPD-* | MVP |
| FR-189 | Tải & cài cập nhật | US-112 | TC-INT-UPD-*, TC-E2E-UPD-* | v1 |
| FR-190 | Rollback phiên bản | US-112 | TC-INT-UPD-*, TC-E2E-UPD-* | v1 |
| FR-191 | Kênh stable/beta | US-112 | TC-INT-UPD-*, TC-E2E-UPD-* | v1 |
| FR-192 | Release notes tiếng Việt | US-112 | TC-INT-UPD-*, TC-E2E-UPD-* | v1 |
| FR-193 | Báo cáo crash (opt-in) | US-113 | TC-INT-TEL-*, TC-E2E-TEL-* | MVP |
| FR-194 | Telemetry opt-in | US-113 | TC-INT-TEL-*, TC-E2E-TEL-* | MVP |
| FR-195 | Gói chẩn đoán | US-114 | TC-INT-TEL-*, TC-E2E-TEL-* | MVP |
| FR-196 | Minh bạch dữ liệu | US-113 | TC-INT-TEL-*, TC-E2E-TEL-* | MVP |

## 2. RTM phi chức năng (NFR)
| NFR | Yêu cầu | Test | Liên quan FR (module) | Release |
|---|---|---|---|---|
| NFR-001 | Mở RAW 24MP đến preview đầu tiên | TC-PERF-NFR-* | imp,lib,dev,exp,skin,bat | MVP |
| NFR-002 | Mở RAW 61MP đến preview đầu tiên | TC-PERF-NFR-* | imp,lib,dev,exp,skin,bat | MVP |
| NFR-003 | Hiển thị JPEG nhúng | TC-PERF-NFR-* | imp,lib,dev,exp,skin,bat | MVP |
| NFR-004 | Độ trễ slider đến cập nhật preview | TC-PERF-NFR-* | imp,lib,dev,exp,skin,bat | MVP |
| NFR-005 | Zoom 1:1 và pan | TC-PERF-NFR-* | imp,lib,dev,exp,skin,bat | MVP |
| NFR-006 | Xuất 100 ảnh 24MP JPEG q90 2048px | TC-PERF-NFR-* | imp,lib,dev,exp,skin,bat | MVP |
| NFR-007 | Xuất 1 ảnh 61MP full-size TIFF 16-bit | TC-PERF-NFR-* | imp,lib,dev,exp,skin,bat | MVP/v1 |
| NFR-008 | Cuộn lưới 5.000 thumbnail | TC-PERF-NFR-* | imp,lib,dev,exp,skin,bat | MVP |
| NFR-009 | Khởi động ứng dụng đến cửa sổ tương tác | TC-PERF-NFR-* | imp,lib,dev,exp,skin,bat | MVP |
| NFR-010 | Mịn da high-pass trên ảnh 24MP | TC-PERF-NFR-* | imp,lib,dev,exp,skin,bat | MVP/v1 |
| NFR-011 | AI mask (subject/person parts) | TC-PERF-NFR-* | imp,lib,dev,exp,skin,bat | MVP/v1 |
| NFR-012 | Batch retouch 100 ảnh (profile mặc định) | TC-PERF-NFR-* | imp,lib,dev,exp,skin,bat | MVP/v1 |
| NFR-013 | Sync setting 200 ảnh | TC-PERF-NFR-* | imp,lib,dev,exp,skin,bat | MVP |
| NFR-014 | Chuyển ngôn ngữ | TC-PERF-NFR-* | imp,lib,dev,exp,skin,bat | MVP |
| NFR-015 | RAM khi rảnh sau khi mở app | TC-PERF-NFR-* | dev,lib,exp | MVP |
| NFR-016 | RAM khi chỉnh ảnh 24MP | TC-PERF-NFR-* | dev,lib,exp | MVP |
| NFR-017 | RAM khi chỉnh ảnh 61MP | TC-PERF-NFR-* | dev,lib,exp | MVP |
| NFR-018 | VRAM | TC-PERF-NFR-* | dev,lib,exp | MVP/v1 |
| NFR-019 | Không rò rỉ bộ nhớ | TC-PERF-NFR-* | dev,lib,exp | MVP |
| NFR-020 | Dung lượng cache mặc định | TC-INT-NFR-* | dev,lib,exp | MVP/v1 |
| NFR-021 | Kích thước cài đặt | TC-PERF-NFR-* | dev,lib,exp | MVP/v1 |
| NFR-022 | Hệ điều hành | TC-E2E-NFR-* | set,imp | MVP |
| NFR-023 | GPU tối thiểu | TC-E2E-NFR-* | set,imp | MVP |
| NFR-024 | RAM | TC-PERF-NFR-* | set,imp | MVP |
| NFR-025 | Phân cấp GPU | TC-PERF-NFR-* | set,imp | MVP |
| NFR-026 | Màn hình | TC-E2E-NFR-* | set,imp | MVP |
| NFR-027 | Hệ thống file | TC-INT-NFR-* | set,imp | MVP |
| NFR-028 | Cài đặt | TC-E2E-NFR-* | set,imp | MVP |
| NFR-029 | Không mất dữ liệu | TC-INT-NFR-* | hist,imp | MVP |
| NFR-030 | Autosave | TC-INT-NFR-* | hist,imp | MVP |
| NFR-031 | Crash-free sessions | TC-E2E-NFR-* | hist,imp | MVP |
| NFR-032 | File lỗi | TC-UNIT-NFR-* | hist,imp | MVP |
| NFR-033 | GPU lost/driver reset | TC-INT-NFR-* | hist,imp | MVP/v1 |
| NFR-034 | Kết quả xuất xác định | TC-GOLD-NFR-* | hist,imp | MVP |
| NFR-035 | Chính xác màu so với tham chiếu | TC-GOLD-NFR-* | dev,prf,pre,exp | MVP |
| NFR-036 | Độ khớp preset .xmp | TC-GOLD-NFR-* | dev,prf,pre,exp | MVP/v1 |
| NFR-037 | Độ chính xác LUT | TC-UNIT-NFR-* | dev,prf,pre,exp | MVP |
| NFR-038 | Độ sâu bit | TC-GOLD-NFR-* | dev,prf,pre,exp | MVP |
| NFR-039 | Độ giống cấu trúc | TC-GOLD-NFR-* | dev,prf,pre,exp | MVP |
| NFR-040 | Cô lập xử lý file | TC-UNIT-NFR-* | lic,upd,tel | MVP |
| NFR-041 | Ký số | TC-E2E-NFR-* | lic,upd,tel | MVP |
| NFR-042 | License | TC-INT-NFR-* | lic,upd,tel | MVP |
| NFR-043 | Phụ thuộc | TC-INT-NFR-* | lic,upd,tel | MVP |
| NFR-044 | Webview | TC-INT-NFR-* | lic,upd,tel | MVP |
| NFR-045 | Model AI | TC-INT-NFR-* | lic,upd,tel | MVP |
| NFR-046 | Offline-first | TC-E2E-NFR-* | tel,bat,set | MVP |
| NFR-047 | Opt-in telemetry | TC-E2E-NFR-* | tel,bat,set | MVP |
| NFR-048 | Không thu PII | TC-INT-NFR-* | tel,bat,set | MVP |
| NFR-049 | Nhận diện khuôn mặt cục bộ | TC-INT-NFR-* | tel,bat,set | MVP |
| NFR-050 | Tuân thủ | TC-INT-NFR-* | tel,bat,set | MVP |
| NFR-051 | Bàn phím | TC-E2E-NFR-* | set,tip | MVP |
| NFR-052 | Tương phản | TC-E2E-NFR-* | set,tip | MVP |
| NFR-053 | Cỡ chữ | TC-E2E-NFR-* | set,tip | MVP |
| NFR-054 | Đọc màn hình | TC-E2E-NFR-* | set,tip | MVP/v1 |
| NFR-055 | Dễ học | TC-E2E-NFR-* | tip,onb | MVP |
| NFR-056 | Phủ tooltip/hướng dẫn | TC-UNIT-NFR-* | tip,onb | MVP |
| NFR-057 | Độ phủ chuỗi | TC-UNIT-NFR-* | i18n | MVP |
| NFR-058 | Mở rộng văn bản | TC-E2E-NFR-* | i18n | MVP |
| NFR-059 | Dấu tiếng Việt | TC-E2E-NFR-* | i18n | MVP |
| NFR-060 | Chất lượng dịch | TC-E2E-NFR-* | i18n | MVP/v1 |
| NFR-061 | Độ phủ test | TC-UNIT-NFR-* | — | MVP |
| NFR-062 | Chất lượng code | TC-UNIT-NFR-* | — | MVP |
| NFR-063 | Tài liệu | TC-INT-NFR-* | — | MVP/v1 |
| NFR-064 | Kiến trúc module | TC-INT-NFR-* | — | MVP/v1 |
| NFR-065 | Nhật ký | TC-INT-NFR-* | tel,upd,hist | MVP |
| NFR-066 | Tương thích sidecar | TC-INT-NFR-* | tel,upd,hist | MVP |
| NFR-067 | Cập nhật an toàn | TC-E2E-NFR-* | tel,upd,hist | MVP/v1 |

## 3. RTM ngược: User Story → FR
| US | Epic | FR | Release |
|---|---|---|---|
| US-001 | EP-01 | FR-001, FR-008, FR-006, FR-009 | MVP |
| US-002 | EP-01 | FR-003, FR-011, FR-012 | MVP |
| US-003 | EP-01 | FR-004 | MVP |
| US-004 | EP-01 | FR-005 | v1 |
| US-005 | EP-01 | FR-002 | v1 |
| US-006 | EP-01 | FR-013, FR-015 | MVP |
| US-007 | EP-01 | FR-014 | MVP |
| US-008 | EP-01 | FR-016 | v1 |
| US-009 | EP-01 | FR-017 | v1 |
| US-010 | EP-01 | FR-018 | MVP |
| US-011 | EP-01 | FR-007 | MVP |
| US-012 | EP-01 | FR-010 | v1 |
| US-013 | EP-01 | FR-019, FR-020 | v1 |
| US-014 | EP-02 | FR-021 | MVP |
| US-015 | EP-02 | FR-022 | MVP |
| US-016 | EP-02 | FR-023 | MVP |
| US-017 | EP-02 | FR-024, FR-025 | MVP |
| US-018 | EP-02 | FR-026 | MVP |
| US-019 | EP-02 | FR-030, FR-173 | MVP |
| US-020 | EP-02 | FR-028 | MVP |
| US-021 | EP-02 | FR-027 | MVP |
| US-022 | EP-02 | FR-029 | MVP |
| US-023 | EP-02 | FR-031, FR-032 | MVP |
| US-024 | EP-02 | FR-054, FR-055, FR-056 | MVP |
| US-025 | EP-02 | FR-051, FR-050 | MVP |
| US-026 | EP-02 | FR-052 | v1 |
| US-027 | EP-02 | FR-057, FR-058, FR-033 | MVP |
| US-028 | EP-02 | FR-059 | v1 |
| US-029 | EP-02 | FR-045 | MVP |
| US-030 | EP-02 | FR-046 | v1 |
| US-031 | EP-02 | FR-029 | v1 |
| US-032 | EP-02 | FR-053 | v2 |
| US-033 | EP-02 | FR-060 | v2 |
| US-034 | EP-03 | FR-038, FR-039 | MVP |
| US-035 | EP-03 | FR-041, FR-088, FR-040 | v1 |
| US-036 | EP-03 | FR-034, FR-036, FR-037, FR-035 | MVP |
| US-037 | EP-03 | FR-042, FR-043, FR-044 | MVP |
| US-038 | EP-03 | FR-120 | MVP |
| US-039 | EP-03 | FR-119 | MVP |
| US-040 | EP-03 | FR-125 | MVP |
| US-041 | EP-03 | FR-126 | v1 |
| US-042 | EP-03 | FR-124, FR-118, FR-122 | MVP |
| US-043 | EP-03 | FR-123 | MVP |
| US-044 | EP-03 | FR-047, FR-048, FR-127 | MVP |
| US-045 | EP-03 | FR-049, FR-182 | v1 |
| US-046 | EP-03 | FR-121 | v1 |
| US-047 | EP-03 | FR-132, FR-128 | v1 |
| US-048 | EP-04 | FR-061, FR-072, FR-070 | MVP |
| US-049 | EP-04 | FR-062, FR-063, FR-069 | MVP |
| US-050 | EP-04 | FR-064, FR-068 | MVP |
| US-051 | EP-04 | FR-065 | v1 |
| US-052 | EP-04 | FR-066 | v1 |
| US-053 | EP-04 | FR-067, FR-078 | v1 |
| US-054 | EP-04 | FR-071 | v1 |
| US-055 | EP-05 | FR-079, FR-083 | MVP |
| US-056 | EP-05 | FR-080, FR-096 | v1 |
| US-057 | EP-05 | FR-081 | v1 |
| US-058 | EP-05 | FR-082 | v1 |
| US-059 | EP-05 | FR-083 | MVP |
| US-060 | EP-05 | FR-089, FR-090, FR-091, FR-092 | v1 |
| US-061 | EP-05 | FR-073, FR-074 | MVP |
| US-062 | EP-05 | FR-075, FR-076, FR-077 | v1 |
| US-063 | EP-05 | FR-084, FR-086, FR-087, FR-085 | v1 |
| US-064 | EP-05 | FR-093, FR-094, FR-095 | v1 |
| US-065 | EP-05 | FR-097, FR-098, FR-099, FR-100, FR-101 | v1 |
| US-066 | EP-05 | FR-129, FR-130, FR-131 | v1 |
| US-067 | EP-06 | FR-102, FR-104 | v1 |
| US-068 | EP-06 | FR-103 | v1 |
| US-069 | EP-06 | FR-105 | v1 |
| US-070 | EP-06 | FR-106, FR-107 | v2 |
| US-071 | EP-06 | FR-108, FR-109 | v2 |
| US-072 | EP-07 | FR-110 | MVP |
| US-073 | EP-07 | FR-111 | MVP |
| US-074 | EP-07 | FR-112, FR-113, FR-117 | v1 |
| US-075 | EP-07 | FR-115, FR-114 | v1 |
| US-076 | EP-07 | FR-116 | v2 |
| US-077 | EP-08 | FR-133, FR-134 | MVP |
| US-078 | EP-08 | FR-135, FR-136 | MVP |
| US-079 | EP-08 | FR-137 | v1 |
| US-080 | EP-08 | FR-138 | v1 |
| US-081 | EP-08 | FR-139 | MVP |
| US-082 | EP-09 | FR-140, FR-141, FR-144, FR-147 | MVP |
| US-083 | EP-09 | FR-143 | MVP |
| US-084 | EP-09 | FR-145 | MVP |
| US-085 | EP-09 | FR-148 | v1 |
| US-086 | EP-09 | FR-146 | MVP |
| US-087 | EP-09 | FR-142 | MVP |
| US-088 | EP-09 | FR-149 | v1 |
| US-089 | EP-10 | FR-156, FR-157, FR-162 | MVP |
| US-090 | EP-10 | FR-159, FR-161, FR-163 | MVP |
| US-091 | EP-10 | FR-163, FR-158 | MVP |
| US-092 | EP-10 | FR-158, FR-160 | v2 |
| US-093 | EP-11 | FR-164 | MVP |
| US-094 | EP-11 | FR-165 | MVP |
| US-095 | EP-11 | FR-166, FR-167, FR-170 | MVP |
| US-096 | EP-11 | FR-168, FR-169 | v1 |
| US-097 | EP-11 | FR-171 | MVP |
| US-098 | EP-11 | FR-172, FR-173 | MVP |
| US-099 | EP-11 | FR-174, FR-175 | MVP |
| US-100 | EP-12 | FR-176, FR-178 | MVP |
| US-101 | EP-12 | FR-177, FR-180, FR-181 | MVP |
| US-102 | EP-12 | FR-179 | v1 |
| US-103 | EP-12 | FR-150, FR-151, FR-155 | MVP |
| US-104 | EP-12 | FR-152 | MVP |
| US-105 | EP-12 | FR-153 | MVP |
| US-106 | EP-12 | FR-178 | MVP |
| US-107 | EP-12 | FR-154 | v2 |
| US-108 | EP-13 | FR-183 | MVP |
| US-109 | EP-13 | FR-184, FR-187 | MVP |
| US-110 | EP-13 | FR-185, FR-186 | MVP |
| US-111 | EP-13 | FR-188 | MVP |
| US-112 | EP-13 | FR-189, FR-190, FR-191, FR-192 | v1 |
| US-113 | EP-13 | FR-193, FR-194, FR-196 | MVP |
| US-114 | EP-13 | FR-195 | MVP |

## 4. Thống kê phủ
- FR: 196; có ≥1 US: 196 (100%).
- NFR: 67; mỗi NFR có ≥1 loại test.
- US: 114; mỗi US có ≥1 FR.


## 5. Ánh xạ FR/NFR → SPEC (đợt 6, ghi tạm)
Bảng RTM chưa có cột SPEC (DEC-009: `rtm-gen` sẽ sinh). Ánh xạ của các spec viết ở đợt 6, kèm TC mới (ID chi tiết nằm trong `specs/features/*/verification.md`):

| FR/NFR | SPEC | Test |
|---|---|---|
| FR-009, FR-139; NFR-004, NFR-044, NFR-062, NFR-065 | SPEC-F04 | TC-UNIT-IPC-001…007, TC-UNIT-UI-002/004, TC-INT-IPC-001…013 (TC-012 thuộc SPEC-P13), TC-PERF-IPC-001…003 |
| FR-013, FR-018, FR-152, FR-153, FR-181; NFR-013, NFR-019, NFR-027, NFR-029, NFR-030, NFR-066 (FR-150/151/155 cũng ở SPEC-P02) | SPEC-P13 | TC-UNIT-SIDE-001…016, TC-UNIT-SIDE-020…026 (đề xuất), TC-INT-IO-001/002/004/005/012/013/016, TC-INT-IPC-012, TC-UNIT-UI-004, TC-PERF-SIDE-001…003, TC-E2E-006/008 (chưa chạy), TC-INT-BAT (U08); chi tiết đạt/chưa đạt ở `specs/features/SPEC-P13-sidecar-history/verification.md` |
| FR-156…165; NFR-014, NFR-051, NFR-054, NFR-056, NFR-057, NFR-058, NFR-059 | SPEC-F05 | TC-UNIT-I18N-001…016, TC-UNIT-TIP-001, TC-UNIT-TIP-003…009, TC-INT-I18N-001, TC-E2E-I18N-001…002, TC-E2E-TIP-001…002, TC-PERF-I18N-001 |
| FR-031, FR-032, FR-119, FR-150, FR-151, FR-155, FR-178; NFR-004, NFR-005, NFR-016…019, NFR-066 | SPEC-P02 | TC-UNIT-PARAM-001…008, TC-UNIT-PIPE-001…003, TC-UNIT-PIPE-006…013, TC-UNIT-PIPE-020…024, TC-INT-IPC-002/003/006/007, TC-INT-PIPE-012/013/015/020…023, TC-PERF-PIPE-001…003 |
| FR-195; NFR-047, 048, 065 (phần cục bộ); FR-193 (phần tạo báo cáo cục bộ); NFR-015, NFR-031, NFR-050 (chưa đóng, xem verification §2, §8) | SPEC-F06 | TC-UNIT-LOG-001…011, TC-INT-LOG-001…006, TC-PERF-LOG-001…002 (002 chưa làm) |
| FR-133, 134, 135, 137 (hoãn v1.x, CHG-0065), 138, 139 | SPEC-U08 | TC-UNIT/INT/PERF/E2E-BAT-*, TC-E2E-005, TC-E2E-016/018/021 ([báo cáo kiểm chứng](../../specs/features/SPEC-U08-batch-sync-group-queue/verification.md)) |
| FR-147 | SPEC-U08 (cạnh P12) | TC-PERF-BAT-005, TC-E2E-005 ([báo cáo kiểm chứng](../../specs/features/SPEC-U08-batch-sync-group-queue/verification.md)) |
| FR-176, FR-178 | SPEC-U09 | TC-INT-SET-002…006, TC-E2E-SET-003, TC-PERF-SET-001…002 |
| FR-177, FR-181 | SPEC-U09 | TC-UNIT-SET-005, TC-INT-SET-007…009, TC-E2E-SET-004, TC-E2E-016/018/019 |
| FR-171, FR-179 | SPEC-U01, SPEC-U09 | TC-UNIT-SET-006…008, TC-E2E-SET-005…007, TC-E2E-013/021 |
| FR-180 | SPEC-U01, SPEC-U09 | TC-UNIT-SET-009, TC-E2E-SET-001…002, TC-E2E-014/019, TC-PERF-SET-003 |
| FR-136 | SPEC-U08 (DEC-150) | TC-UNIT-BAT-007, TC-INT-BAT-014/015, TC-PERF-BAT-006, TC-E2E-BAT-008 ([báo cáo kiểm chứng](../../specs/features/SPEC-U08-batch-sync-group-queue/verification.md)) |
| FR-106 | SPEC-R07 | TC-UNIT-BODY-003/008, TC-GOLD-BODY-001/003 |
| FR-107 | SPEC-R07 | TC-UNIT-BODY-003/009, TC-GOLD-BODY-001 |
| FR-108 | SPEC-R07 (ngoài phạm vi, v2) | — |
| FR-109 | SPEC-R07 / SPEC-R05 (`liquify_manual`) | TC-E2E-LIQ-003 |
| FR-116 | SPEC-L05 | TC-UNIT-LBL-001…005, TC-GOLD-LBL-001…005, TC-PERF-LBL-001 |
| FR-004 | SPEC-D01 (+ SPEC-U01) | TC-UNIT-PKG-001…003, TC-INT-PKG-001…003, TC-E2E-PKG-001…010, TC-PERF-PKG-001 |
| FR-188…192 | SPEC-D03 | TC-UNIT-UPD-004…008, TC-INT-UPD-012…015, TC-E2E-UPD-001…003 |
| NFR-021, 022, 027, 028 | SPEC-D01 | TC-*-PKG-* |
| NFR-041 | SPEC-D02, SPEC-D03 | TC-*-SIGN-*, TC-*-UPD-* |
| NFR-043 | SPEC-D02 (và SPEC-D07) | TC-*-SIGN-*, TC-*-SBOM-* |
| NFR-046, 047, 048, 067 | SPEC-D03 | TC-*-UPD-* |
| FR-183…187, NFR-042 | SPEC-D04 | TC-*-LIC-* |
| FR-193 (phần gửi), FR-194, FR-196; NFR-047, 048, 049, 050 | SPEC-D06 | TC-*-TEL-* |
| FR-184, 188, 193 (qua IMP-UPD-002) | SPEC-D05 | TC-INT-INFRA-* |
| NFR-043, 045 (qua Hiến chương 8.4, IMP-SEC-004) | SPEC-D07 | TC-*-SBOM-* |
| TC mới D02 | SPEC-D02 | TC-UNIT-SIGN-001…002, TC-INT-SIGN-001…007, TC-E2E-SIGN-001 |
| FR-045 | SPEC-P04 | TC-UNIT-COLOR-015…019, TC-GOLD-COLOR-001…003, TC-INT-COLOR-002, TC-PERF-COLOR-002 |
| FR-049 | SPEC-P04 | TC-UNIT-COLOR-004…009, TC-UNIT-COLOR-020, TC-UNIT-COLOR-021, TC-UNIT-COLOR-023, TC-GOLD-COLOR-004, TC-INT-COLOR-003, TC-PERF-COLOR-003 |
| FR-001, NFR-001/002, NFR-032 | SPEC-P01 / AC-P01-01…17 | [Ma trận AC và bằng chứng RAW](../../specs/features/SPEC-P01-raw-decode-metadata/verification.md) |
| FR-001 / IMP-RAW-009 | SPEC-P01 / REQ-P01-20 / AC-P01-16 | TC-INT-RAW-007, TC-INT-RAW-011 ([bảng LibRaw và giới hạn NEF](../09-user-guide/may-anh-ho-tro.md), [kết quả kiểm chứng](../../specs/features/SPEC-P01-raw-decode-metadata/verification.md)) |
| FR-002 (nguồn RGB/ICC) | SPEC-P04 (cạnh P01/P02) | TC-INT-PIPE-018, TC-GOLD-COLOR-005 |
| NFR-004, NFR-034, NFR-035, NFR-038, NFR-039, NFR-061 | SPEC-P04 | TC-UNIT-COLOR-004…025, TC-GOLD-COLOR-001…006, TC-INT-COLOR-001…003, TC-PERF-COLOR-001…003, TC-INT-PIPE-003, TC-INT-PIPE-016, TC-INT-PIPE-019 |
| FR-021 | SPEC-P05 | TC-UNIT-COLOR-001…003, TC-UNIT-WB-001, TC-GOLD-TONE-001, TC-INT-TONE-001, TC-PERF-TONE-002, TC-PERF-TONE-003 |
| FR-022 | SPEC-P05 | TC-UNIT-COLOR-013, TC-UNIT-TONE-001, TC-GOLD-TONE-002, TC-UNIT-CURVE-014, TC-UNIT-TONE-002 |
| FR-023 | SPEC-P05 | TC-UNIT-CURVE-014, TC-UNIT-COLOR-014, TC-UNIT-TONE-002, TC-GOLD-TONE-003, TC-INT-PIPE-009, TC-INT-TONE-002 |
| FR-024 | SPEC-P05 | TC-INT-PIPE-005, TC-GOLD-TONE-004, TC-PERF-TONE-001 |
| FR-025 | SPEC-P05 (toán/WGSL; lắp N11 ở SPEC-P07) | TC-UNIT-CURVE-012, TC-UNIT-CURVE-015, TC-GOLD-TONE-005 |
| FR-026 | SPEC-P05 (v0 thống kê) | TC-INT-TONE-003, TC-PERF-TONE-003 |
| FR-119 (phần P05, `lerp_mired`) | SPEC-P05 (cạnh P02/L01) | TC-UNIT-TONE-004 |
| NFR-004, NFR-016, NFR-018, NFR-025 | SPEC-P05 | TC-UNIT-TONE-001…005, TC-UNIT-WB-001, TC-GOLD-TONE-001…006, TC-INT-TONE-001…004, TC-PERF-TONE-001…003, TC-INT-PIPE-003, TC-INT-PIPE-005, TC-INT-PIPE-009, TC-INT-PIPE-019 |
| FR-164 | SPEC-U05 (cạnh F05) | TC-UNIT-HELP-001, TC-UNIT-HELP-003, TC-UNIT-HELP-004, TC-E2E-HELP-001, TC-E2E-HELP-002 |
| FR-165 | SPEC-U05 (cạnh F05) | TC-UNIT-HELP-005 |
| FR-167 | SPEC-U05 (cạnh F05, U06) | TC-UNIT-HELP-008…011, TC-E2E-HELP-005, TC-E2E-004 |
| FR-168 | SPEC-U05 | TC-UNIT-HELP-006, TC-UNIT-HELP-007, TC-E2E-HELP-003, TC-PERF-HELP-001 |
| FR-156 (phần tooltip) | SPEC-U05 (cạnh F05) | TC-UNIT-HELP-002, TC-E2E-HELP-004, TC-E2E-003 |
| NFR-046, NFR-051, NFR-052, NFR-054, NFR-056 (phần tooltip) | SPEC-U05 | TC-UNIT-HELP-001, TC-UNIT-HELP-006, TC-UNIT-HELP-007, TC-UNIT-HELP-012, TC-UNIT-HELP-013, TC-E2E-HELP-001, TC-E2E-HELP-003, TC-E2E-HELP-006, TC-E2E-021 |
| FR-034 | SPEC-P06 | TC-UNIT-CURVE-001…007, TC-UNIT-CRV-001…002, TC-UNIT-CRV-006…007, TC-INT-CRV-001, TC-GOLD-CRV-003, TC-PERF-CRV-001…002 |
| FR-035 | SPEC-P06 | TC-UNIT-CRV-003, TC-UNIT-CURVE-006, TC-GOLD-CRV-003 |
| FR-036 | SPEC-P06 (4 kênh RGB/R/G/B; Luma hoãn v1.x — Q-P06-01) | TC-UNIT-CURVE-007, TC-GOLD-CRV-002, TC-GOLD-CRV-003 |
| FR-037 | SPEC-P06 | TC-UNIT-CRV-004, TC-GOLD-CRV-001 |
| FR-119 (phần P06, `lerp_points`) | SPEC-P06 (cạnh P02/L01) | TC-UNIT-CRV-005 |
| NFR-004, NFR-034, NFR-038, NFR-039 | SPEC-P06 | TC-UNIT-CRV-001…007, TC-UNIT-CURVE-001…007, TC-INT-CRV-001, TC-INT-PIPE-004, TC-INT-PIPE-019, TC-GOLD-CRV-001…003, TC-PERF-CRV-001…002 |
| FR-166, FR-167, FR-170 (searchGuide API), FR-171 (`[[shortcuts]]`), FR-156, FR-157; NFR-044, 046, 051, 052, 054, 057, 058 | SPEC-U06 (CHG-0066) | TC-UNIT-GUIDE-001…010, TC-UNIT-UI-005, TC-E2E-GUIDE-001…008, TC-E2E-004, TC-E2E-016, TC-E2E-021, TC-PERF-GUIDE-001…002 |
| NFR-056 (phần guide) | SPEC-U06 · REQ-U06-19…21 · AC-U06-02, AC-U06-12 | TC-UNIT-GUIDE-002, TC-UNIT-GUIDE-008. [Bằng chứng S8](../../specs/features/SPEC-U06-user-guide-viewer/verification.md#3-nội-dung): đạt số bài, độ sâu và parity en/vi (14/14 tệp, 65/65 anchor). |
| FR-128, FR-156, FR-157, FR-172, FR-173, FR-174, FR-176; NFR-009, 023, 046, 047, 051, 052, 055, 058 | SPEC-U07 (CHG-0067) | TC-UNIT-ONB-001…011, TC-INT-ONB-001, TC-E2E-020, TC-E2E-ONB-001…008, TC-E2E-012, TC-E2E-014, TC-E2E-016, TC-E2E-021, TC-PERF-ONB-001…002 |
| FR-038 | SPEC-P07 | TC-UNIT-HSL-001…003, TC-UNIT-HSL-006, TC-UNIT-CURVE-008…011, TC-INT-HSL-001, TC-GOLD-HSL-001…002, TC-PERF-HSL-001 |
| FR-039 | SPEC-P07 | TC-UNIT-HSL-004, TC-INT-HSL-002 |
| FR-042 | SPEC-P07 | TC-UNIT-CG-001…002, TC-UNIT-CURVE-013, TC-UNIT-HSL-006, TC-GOLD-CG-001…002, TC-PERF-HSL-001 |
| FR-043 | SPEC-P07 | TC-UNIT-CG-002, TC-INT-HSL-001, TC-GOLD-CG-001…002 |
| FR-044 | SPEC-P07 | TC-UNIT-CG-001, TC-GOLD-CG-002 |
| FR-119 (phần P07, `lerp_hsl`/`lerp_grading`) | SPEC-P07 (cạnh P02/L01) | TC-UNIT-HSL-005 |
| NFR-004, NFR-034, NFR-038, NFR-039 | SPEC-P07 | TC-UNIT-HSL-001…006, TC-UNIT-CG-001…002, TC-INT-HSL-001…002, TC-INT-PIPE-004, TC-INT-PIPE-019, TC-GOLD-HSL-001…002, TC-GOLD-CG-001…002, TC-PERF-HSL-001 |
| FR-118, FR-119, FR-122…127; NFR-004, NFR-029, NFR-032, NFR-034, NFR-039, NFR-046, NFR-056, NFR-057 | SPEC-L01 | TC-UNIT-PRESET-001…006, TC-UNIT-PRESET-020…028, TC-INT-PRESET-001…007, TC-GOLD-PRESET-001…002, TC-E2E-PRESET-001…003, TC-PERF-PRESET-001…003 ([báo cáo kiểm chứng](../../specs/features/SPEC-L01-preset-engine/verification.md)) |
| FR-027 (vùng điều khiển và đọc điểm ảnh) | SPEC-U03 · REQ-U03-16, REQ-U03-17 · AC-U03-12 | TC-UNIT-DEVUI-012 đạt trên mock; TC-E2E-DEVUI-002 còn bỏ qua. [Bằng chứng SPEC-U03](../../specs/features/SPEC-U03-develop-panels-controls/verification.md#1-ma-trận-ac) |
| FR-032 (cuộn slider) | SPEC-U03 · REQ-U03-10 · AC-U03-08 | TC-UNIT-DEVUI-008 đạt trên jsdom; còn phản hồi beta. [Bằng chứng SPEC-U03](../../specs/features/SPEC-U03-develop-panels-controls/verification.md#1-ma-trận-ac) |
| FR-164, FR-165 (tooltip Develop); NFR-051, NFR-052, NFR-054 | SPEC-U03 · REQ-U03-28, REQ-U03-29 · AC-U03-19 | TC-UNIT-DEVUI-019, TC-E2E-003, TC-E2E-021 đạt ở phạm vi component và Chromium advanced vi/en với IPC giả lập. AC còn mở cho ba chế độ và kiểm chứng bàn phím trên Windows. [Bằng chứng SPEC-U03](../../specs/features/SPEC-U03-develop-panels-controls/verification.md#1-ma-trận-ac) |
| FR-027 (cảnh báo cháy/tối trên canvas), FR-028, FR-029, FR-070 (ghép overlay); NFR-004, NFR-005, NFR-026, NFR-033, NFR-051, NFR-052, NFR-054 | SPEC-U04 | TC-UNIT-VIEW-001…018, TC-INT-VIEW-001…003 (002 chưa có), TC-GOLD-VIEW-001 (CPU một phần), TC-E2E-VIEW-001…008, TC-E2E-011/012/013/021/022 (Chromium giả lập, chờ WebView2), TC-PERF-VIEW-001…004, TC-PERF-PYR-002 (chưa đạt Tier B/GPU); chi tiết đạt/chưa đạt ở [báo cáo kiểm chứng SPEC-U04](../../specs/features/SPEC-U04-before-after-zoom-overlay/verification.md#1-ma-trận-ac) |

## 6. Chi tiết AC — SPEC-M01
| AC | REQ | Test và trạng thái | Bằng chứng |
|---|---|---|---|
| AC-M01-01 | REQ-M01-01, REQ-M01-16 | TC-UNIT-MASK-001, TC-INT-MASK-001 — đạt cho schema/tham số và tính nguyên tử của lệnh IPC lỗi; chưa chứng minh luồng ảnh desktop | [verification SPEC-M01 §1](../../specs/features/SPEC-M01-mask-engine/verification.md#1-ma-trận-ac) |
| AC-M01-17 | REQ-M01-23, REQ-M01-08 | TC-E2E-MASK-002, TC-PERF-MASK-001 — một phần: thao tác UI kiểm bằng Vitest, i18n/guide đạt, CPU dirty raster + N14 @L2 7,40 ms; canvas desktop, E2E, FPS Tier B và Windows Ink còn thiếu | [verification SPEC-M01 §1–2](../../specs/features/SPEC-M01-mask-engine/verification.md#1-ma-trận-ac) |

### Ghi chú đồng bộ kiến trúc N14 (đợt tài liệu kế tiếp)
- Q1 / DEC-061 (CHG-0028): mô tả `combine` là kết hợp **bên trong** một mask giữa thành phần gốc và `components[]`; mỗi mask giữ một `adjust`. Không sửa `mask_envelope` đã Approved của P02; schema M01 là tinh chỉnh tương thích.
- Q4 (CHG-0028): thay mô tả brush atlas R8 nửa độ phân giải bằng dữ liệu nét vector rasterize theo level/tile ở R16Unorm. Đây là ghi chú đồng bộ, chưa sửa `02_IMAGE_PIPELINE.md` trong task này.

### Ghi chú đồng bộ tài liệu — SPEC-U04 (đợt tài liệu kế tiếp, CHG-0033 / DEC-100)
- `docs/07-engineering/05_API_CONTRACTS.md` §5: cập nhật `dev_compare_set` từ `{sessionId, mode:'off'|'before'|'split', splitAt?}` sang `{sessionId, mode:'off'|'prepare'|'show', base:'original'|'pre_retouch'}` (core chỉ render khung Trước, UI ghép chia đôi/thanh chia; Q-U04-01); bổ sung command `geom_view_map` (`{sessionId}` → `{oToV: [f32;9], crop:{x,y,w,h}, version}`, lỗi `E_NOT_FOUND`, `E_INVALID_STATE`); bổ sung trường cộng thêm `variant:'after'|'before'` và `roi?` vào event `dev://preview-frame` (CHG-0044).
- `docs/03-requirements/01_SRS_FUNCTIONAL.md` (FR-028): đổi mô tả `"Phím \ bật tắt"` thành giữ `\` xem nhanh ảnh gốc, `Y`/nút bật tắt chia đôi (Q-U04-05).
- `docs/05-ux/02_DESIGN_SYSTEM.md`: đổi token `--mask-overlay` từ `rgba(255,59,59,0.45)` (45 %) sang `rgba(255,59,59,0.50)` (50 % / `0.5·α`, khớp REQ-M01-21 và Q-U04-07).


> **DEC-009:** RTM sẽ do `rtm-gen` (SPEC-F00) sinh tự động, bổ sung cột SPEC và TC; CI fail nếu FR Must thiếu SPEC.
