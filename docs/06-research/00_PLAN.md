# POC "LiteRAW Studio" — Kế hoạch tổng thể (Plan + Research roadmap)

> Mục tiêu: một app chỉnh ảnh **nhẹ** cho photographer (RAW Fujifilm/Sony/Canon/Nikon/…), gom đúng ~20% tính năng của Photoshop + Lightroom + Camera Raw mà photographer dùng ~80% thời gian. Thêm vào đó là bộ tool retouch kiểu Trung Quốc (DR5, 像素蛋糕/PixCake…) và preset theo trend Việt/Trung. Code trên WSL Ubuntu, xuất ra `.exe` cho Windows.

## 1. Cách tổ chức "như một team" (vai trò POC)
| Vai trò | Trách nhiệm | Output |
|---|---|---|
| Research Lead | Crawl/collect kiến thức, kiểm chứng nguồn | `01..05_*.md`, knowledge base |
| Color Scientist | Pipeline màu, profile camera, LUT, preset | color pipeline spec, preset JSON |
| Retouch Engineer | Tool làm mịn da, che khuyết điểm, liquify, D&B | module retouch + model AI |
| Core/Perf Engineer | RAW decode, GPU pipeline, cache, RAM | Rust core + benchmark |
| UX Designer | Giao diện "dễ dùng", one-click + slider | wireframe, flow |
| Trend Curator | Theo dõi TikTok/Douyin/小红书/IG/FB | trend log hằng tháng → preset mới |
| QA/Release | Test ảnh RAW mẫu, build .exe | test set, installer NSIS |

## 2. Các phase
| Phase | Thời lượng | Nội dung | Kết quả |
|---|---|---|---|
| P0 Research | 2–3 tuần | Tài liệu trong folder này + crawl có hệ thống (mục 3) | Danh sách tính năng MVP đã chốt |
| P1 Core RAW | 3–4 tuần | Decode RAW (LibRaw/rawler), demosaic, WB, exposure, tone, HSL, curve, xuất JPEG/TIFF | Mở và chỉnh được RAW của 4 hãng |
| P2 Local adjust | 3 tuần | Mask (brush, linear/radial, luminosity range, AI subject/sky/skin), heal/clone | Tương đương Lightroom masking cơ bản |
| P3 Retouch | 4 tuần | Làm mịn da (frequency separation + AI), heal tự động, D&B, liquify mặt/thân, làm trắng răng/mắt | Bộ "DR5/PixCake-lite" |
| P4 Look & Preset | 2 tuần | Engine preset + LUT 3D + film grain/halation/glow; 30–50 preset trend | Preset pack VN/CN/JP/KR/film |
| P5 Batch & Perf | 2 tuần | Sync settings, batch export, preview proxy, benchmark RAM/GPU | So sánh vs Lightroom |
| P6 Packaging | 1 tuần | Cross-compile `.exe` từ WSL (cargo-xwin + NSIS) | Installer Windows |

## 3. Kế hoạch crawl/collect kiến thức (P0 chi tiết)
**Nguồn ưu tiên (uy tín):** Adobe HelpX (Lightroom/Camera Raw "What's new", manual từng tool), darktable/RawTherapee manual, LibRaw docs, PIXLS.us forum, Fstoppers/PetaPixel/DPReview, Fuji X Weekly (recipes), Phlearn/Pratik Naik (retouch cao cấp), Greg Benz (luminosity mask).
**Nguồn trend (social):** 小红书 (Xiaohongshu), 抖音 Douyin, B站 Bilibili, 知乎 Zhihu, TikTok VN, Facebook group nhiếp ảnh VN, Instagram, Lemon8, Tinhte.vn.

**Pipeline crawl đề xuất (tuân thủ ToS, không dùng tài nguyên crack):**
1. Danh sách keyword đa ngôn ngữ (xem `05_TREND_COLOR.md` mục keyword) → search định kỳ.
2. Với web tĩnh: `httpx` + `trafilatura` để lấy text → lưu Markdown + metadata (url, ngày, ngôn ngữ, chủ đề).
3. Với social (TikTok/Douyin/小红书): **không scrape trái ToS**; dùng API chính thức/Creative Center (TikTok), xuất dữ liệu thủ công, hoặc ghi chép tay của Trend Curator. Video tutorial → lấy transcript (Whisper) → LLM trích thông số (Temp, Tint, HSL, curve…).
4. Chuẩn hoá: mỗi "recipe/tutorial" → JSON theo schema `preset_schema` (mục 6 file `05`), kèm nguồn.
5. Knowledge base: SQLite/DuckDB + vector index (tiếng Việt/Trung/Anh) để team tra cứu.
6. Kiểm chứng: mỗi preset phải được tái tạo trên ≥5 ảnh RAW test và so với ảnh mẫu (ΔE).

## 4. Tiêu chí MVP "dễ dùng"
- Mở RAW 24–61MP < 1.5s (preview), slider phản hồi ≤ 16–33ms trên GPU tầm trung.
- RAM khi rảnh < 400MB (Lightroom Classic thường dùng vài GB).
- 3 tầng UI: **One-click** (preset + Auto) → **Basic** (10 slider) → **Pro** (curve, HSL, mask, layer).
- Không cần catalog nặng: duyệt theo thư mục + sidecar `.json` (non-destructive).

## 5. Danh sách file research
- `01_LIGHTROOM_CAMERARAW_TOOLS.md` — tool/setting dùng nhiều nhất, ưu tiên MVP
- `02_PHOTOSHOP_RETOUCH_WORKFLOW.md` — quy trình retouch chuyên nghiệp, tool không thể thiếu
- `03_CHINESE_TOOLS.md` — plugin/app Trung Quốc (DR5, PixCake, 光影, ACR preset…) và cách tái hiện
- `04_TECH_STACK.md` — stack đề xuất + build .exe từ WSL
- `05_TREND_COLOR.md` — trend màu VN/CN/JP/KR, film recipe, công thức preset
- `06_FEATURE_MATRIX.md` — ma trận tính năng MVP / v1 / v2
