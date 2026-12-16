# PROJECT BRIEF — Nguồn sự thật chung (Single source of truth)
Mọi tài liệu PHẢI thống nhất với file này. Nếu cần đổi quyết định → tạo ADR mới trong docs/04-architecture/adr/.

## Sản phẩm
- Tên mã: **LiteRAW Studio** (tên thương mại TBD). Ứng dụng desktop Windows (.exe) chỉnh ảnh RAW + retouch chân dung, nhẹ, dành cho photographer Việt Nam & châu Á.
- Giá trị cốt lõi: (1) nhẹ (RAM idle < 400MB, mở RAW < 1.5s preview); (2) dễ dùng (3 tầng UI: One-click → Cơ bản → Chuyên sâu; tooltip chi tiết từng tool; sổ hướng dẫn tích hợp); (3) đẹp "chuẩn Á" (preset + retouch theo thẩm mỹ VN/CN/JP/KR, theo ngữ cảnh chụp); (4) mua đứt, offline-first.
- Ngôn ngữ UI: **Tiếng Việt mặc định**, chuyển sang **English** tức thì (không restart). Kiến trúc i18n cho phép thêm 中文 sau.
- Định dạng: RAW Fujifilm RAF (Bayer + X-Trans), Sony ARW, Canon CR2/CR3, Nikon NEF/NRW, Panasonic RW2, Olympus ORF, DNG; JPEG, TIFF, PNG, HEIF/HEIC, WebP.
- Đối tượng: photographer chân dung/cưới/kỷ yếu/studio (ảnh viện), freelancer, người chụp du lịch/đường phố, creator social.
- Không có server bắt buộc. Có dịch vụ phụ trợ TÙY CHỌN: auto-update, license activation, crash report/telemetry opt-in, preset marketplace (v2).

## Tech stack (đã chốt cho POC)
- Core: **Rust** (workspace crates). RAW decode: **LibRaw** (FFI, C++) chính, `rawler` dự phòng. Lens: lensfun. Metadata: exiv2/kamadak-exif.
- GPU: **wgpu** (DX12/Vulkan) + WGSL compute shaders, pipeline float linear scene-referred, preview pyramid, tile export, node cache.
- AI: **ONNX Runtime + DirectML** (crate `ort`), CPU fallback. Models: MediaPipe Face Landmarker + Selfie Multiclass (face/skin parsing, DEC-004),  LaMa inpaint, subject/sky segmentation, AI denoise. Chỉ dùng model có license cho phép thương mại.
- UI: **Tauri v2** + **Svelte 5 + TypeScript** + Vite; i18n bằng **Paraglide JS / i18next** với file `locales/vi.json`, `locales/en.json`; hiển thị preview qua trait `PreviewSink`: MVP dùng WebView2 SharedBuffer + custom protocol fallback; wgpu native surface chỉ thử ở Phase 5 nếu benchmark cần (xem ADR-005, spike IMP-UI-002).
- Lưu trữ: sidecar `.literaw.json` cạnh ảnh (non-destructive), SQLite cho thumbnail cache/index. Đọc/ghi preset `.xmp` Lightroom/ACR, LUT `.cube`.
- Dev trên **WSL Ubuntu 24.04**; build release `.exe` (NSIS installer) bằng **GitHub Actions windows-latest** (chính) và `cargo-xwin` cross-compile (phụ, cho dev).
- Test: `cargo test`, `insta` (snapshot), `proptest`, `criterion` (bench), golden-image test (ΔE2000 / SSIM), Vitest + Testing Library (UI), Playwright/WebDriver (tauri-driver) E2E.
- Hạ tầng tùy chọn (IaC **Terraform**): Cloudflare R2/S3 + CDN cho file update & model AI, Cloudflare Worker/Lambda cho license + update manifest, Sentry (crash), PostHog self-host hoặc tương đương (telemetry opt-in).

## Team (giả định POC 7 vai trò, có thể kiêm nhiệm)
PM, BA/Product, Tech Lead/Core (Rust, GPU), Imaging/Color Scientist, AI/Retouch Engineer, Frontend/UX Engineer, QA/Release Engineer. Trend Curator (bán thời gian).

## Timeline tổng (đề xuất)
- Phase 0 Discovery & Research: 3 tuần
- Phase 1 Core RAW pipeline: 4 tuần
- Phase 2 Local adjustments & masking: 3 tuần
- Phase 3 Retouch chân dung: 4 tuần
- Phase 4 Look, preset, trend pack: 2 tuần
- Phase 5 Batch, performance, i18n hoàn chỉnh, user guide: 3 tuần
- Phase 6 Beta (closed beta 30–50 photographer VN), hardening: 3 tuần
- Phase 7 Packaging & Release 1.0: 2 tuần
→ ~24 tuần (6 tháng), sprint 2 tuần.

## Quy ước tài liệu
- Viết bằng **tiếng Việt**, thuật ngữ kỹ thuật giữ tiếng Anh trong ngoặc khi cần. Markdown, có bảng, có ID truy vết (FR-xxx, NFR-xxx, US-xxx, RISK-xxx, BLK-xxx, ADR-xxx, TC-xxx).
- Mỗi tài liệu có header: Mục đích, Phạm vi, Chủ sở hữu (vai trò), Trạng thái (Draft), Liên kết liên quan.

## Cập nhật 2026-12-16 (v0.2) — chốt theo `13-open-source/01_OSS_CATALOG.md` §16 (BOM) và `14-spec-driven/*`
- **BOM v1.0 là nguồn sự thật về dependency.** Thêm dependency ngoài BOM phải qua license gate + cập nhật BOM.
- **Tauri ghim 2.x** (crates.io đã có 3.0 alpha — không dùng).
- Màu: **moxcms** (lcms2 để đối chiếu test). Lens: tự cài mô hình biến dạng, đọc DB lensfun (CC-BY-SA) tách file.
- AI: ort + ONNX Runtime + **DirectML (đang chế độ bảo trì)** → bắt buộc CPU fallback; đánh giá WinML trong spike F03 (cập nhật ADR-006).
- Face/skin (giải BLK-008, Track A cho 1.0): **MediaPipe Face Landmarker + Selfie Multiclass** (Apache-2.0, cần xác nhận văn bản cho Multiclass) + polygon landmark cho mắt/mày/môi + guided filter; fallback skin mask cổ điển. Track B (v1.1): dataset người Á tự gán nhãn có model release.
- Model chỉ được dùng khi `models.lock.json` ghi đủ 3 license: code, weights, dataset.
- GPL/AGPL (darktable, RapidRAW, exiv2, G'MIC…) chỉ **LEARN**, không link/copy.
- Quy trình: **Spec-Driven hybrid** (Spec Kit artefacts + OpenSpec change proposals + EARS + MADR), xem `specs/constitution.md` và `14-spec-driven/`.
- Pháp lý dữ liệu cá nhân: Luật 91/2025/QH15 + NĐ 356/2025 (BLK-011).
