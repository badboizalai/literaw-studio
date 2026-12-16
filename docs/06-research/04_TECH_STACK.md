# 04 — Tech stack đề xuất (tối ưu RAM/CPU/GPU, build .exe từ WSL)

## Khuyến nghị: Rust core + wgpu (GPU) + Tauri v2 UI
Bằng chứng khả thi: **RapidRAW** (open-source, Rust + Tauri + React + wgpu/WGSL, code base ~30MB, AGPL-3.0) đã làm được: mask, curve, LUT, HDR, denoise, lens correction, batch, film emulation; từ 4/2026 có renderer wgpu trực tiếp bỏ qua overhead webview. → **Tham khảo kiến trúc, KHÔNG copy code** (AGPL buộc mở toàn bộ mã nếu phân phối).

| Lớp | Lựa chọn | Lý do | Phương án B |
|---|---|---|---|
| RAW decode | **LibRaw** (C++, LGPL/CDDL) qua FFI | Hỗ trợ camera rộng nhất; 0.22 thêm Fuji X-T50, GFX100S II, X-H2/X-H2S… | `rawler` (Rust, từ dnglab, đang phát triển tích cực). rawspeed đang chậm lại |
| Demosaic | AMaZE/RCD (Bayer), Markesteijn 3-pass (X-Trans) trên GPU | X-Trans chậm trên CPU → đưa lên GPU | X-veon (NN) |
| Pipeline xử lý | **wgpu + WGSL compute shader**, float16/32 linear scene-referred | Chạy DX12/Vulkan trên Windows, 1 code base | OpenCL (darktable), Halide |
| Màu | Ma trận camera (DCP/Adobe DNG matrix), làm việc ở ProPhoto/ACEScg linear → tone map → sRGB/Display P3 | Chuẩn như LR | OpenColorIO |
| Lens | **lensfun** DB | Miễn phí, hàng nghìn ống kính | |
| AI | **ONNX Runtime + DirectML** (Windows, mọi GPU) | Không phụ thuộc CUDA | `ort` crate; fallback CPU |
| Ảnh khác | JPEG (turbojpeg), TIFF, PNG, HEIF/AVIF (libheif), WebP | | libvips cho batch export |
| Metadata | exiv2 / `kamadak-exif` | | |
| UI | **Tauri v2** + Svelte/React (nhẹ hơn Electron nhiều) | Bundle nhỏ; dùng WebView2 có sẵn trên Win | Native: egui/Slint (nhẹ nhất, kém đẹp hơn) |
| Lưu edit | Sidecar JSON + cache thumbnail SQLite | Không catalog nặng | Đọc/ghi .xmp LR |

## Chiến lược hiệu năng
1. **Preview pyramid**: chỉnh trên ảnh downscale vừa màn hình (≈2–4MP), chỉ render full-res khi zoom 100%/export.
2. **Tile-based** cho export (giữ RAM thấp với ảnh 61–102MP).
3. Cache kết quả theo từng node pipeline (decode → demosaic → … ) chỉ tính lại node phía sau khi kéo slider.
4. Dùng embedded JPEG của RAW để duyệt/cull tức thì.
5. Model AI chạy lazy (chỉ khi bật), cache mask theo ảnh.
6. Mục tiêu benchmark so với Lightroom Classic trên cùng máy: RAM idle, thời gian mở ảnh, FPS slider, thời gian export 100 ảnh.

## Build .exe từ WSL Ubuntu
Tauri v2 hỗ trợ cross-compile Windows từ Linux **chỉ với NSIS installer** (MSI/WiX cần Windows):
```bash
rustup target add x86_64-pc-windows-msvc
```
```bash
cargo install --locked cargo-xwin
```
```bash
sudo apt install nsis lld llvm clang
```
```bash
npm run tauri build -- --runner cargo-xwin --target x86_64-pc-windows-msvc
```
Lưu ý: LibRaw/C++ deps phải build cho target MSVC (dùng `cc` crate + clang-cl qua xwin) — đây là rủi ro lớn nhất; phương án an toàn: **CI GitHub Actions windows-latest** build bản release, WSL dùng cho dev/test. Ký code (code signing) chưa hỗ trợ khi cross-compile. ONNX Runtime DirectML: tải DLL prebuilt cho Windows và đóng gói kèm.

## Nguồn
- https://github.com/CyberTimon/RapidRAW/releases ; https://taoofmac.com/space/apps/rapidraw
- https://www.libraw.org/node/2859 ; https://discuss.pixls.us/t/for-fuji-cameras-users/60257
- https://v2.tauri.app/distribute/windows-installer/ ; https://docs.rs/crate/cargo-xwin/latest/source/README.md
- https://docs.darktable.org/usermanual/5.8/en/special-topics/ai/overview/
