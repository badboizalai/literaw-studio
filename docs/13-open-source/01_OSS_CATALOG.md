# 01 — Danh mục Open Source (OSS Catalog) cho LiteRAW Studio
- **Mục đích**: Kiểm kê dự án mã nguồn mở theo năng lực, kèm license đã xác minh, mức độ hoạt động, và quyết định sử dụng.
- **Phạm vi**: 15 nhóm năng lực (RAW → ops → spec-driven). Sản phẩm thương mại, mã đóng, bán đứt (xem `PROJECT_BRIEF.md`).
- **Chủ sở hữu**: Tech Lead + Legal (tư vấn). **Trạng thái**: Draft. **Ngày rà soát**: 2026-12-16.
- **Liên kết**: `02_AI_MODEL_LICENSE_MATRIX.md`, `03_LEARN_FROM_EDITORS.md`, `../11-legal/01_THIRD_PARTY_LICENSES.md`, `../01-pm/05_RISK_BLOCKER_REGISTER.md` (BLK-008).

## 0. Phương pháp & độ tin cậy dữ liệu (đọc trước)
Môi trường rà soát **không truy cập được GitHub GraphQL/REST API, Hugging Face, developers.google.com, docs.darktable.org**. Vì vậy:
- **License** xác minh bằng: (a) file LICENSE/COPYING/COPYRIGHT tải từ `raw.githubusercontent.com`; (b) trường `license` của **crates.io** và **npm registry**; (c) README/issue chính thức của upstream; (d) web search (ghi "thứ cấp").
- **Hoạt động gần nhất**: chỉ có **ngày cập nhật bản phát hành trên crates.io/npm** (cột "Cập nhật"). Với repo không phải crate: ghi `n/v` (chưa xác minh) — **không có số sao (stars)**, không bịa.
- Ký hiệu cột Cách dùng: **USE** (link/phụ thuộc), **LEARN** (chỉ đọc ý tưởng/paper, không copy mã), **REF-DATA** (dữ liệu tham chiếu), **AVOID** (kèm lý do). Ký hiệu **✔** = đã xác minh từ nguồn chính (file license/registry); **✔²** = xác minh qua nguồn thứ cấp; **?** = unverified.
- Mọi license là cơ sở để Legal xác nhận; **không phải tư vấn pháp lý**.

## 1. RAW decode & metadata
| Dự án | Repo / nguồn | License | Ngôn ngữ | Cập nhật | Cách dùng | Ghi chú (Windows/MSVC, crate) |
|---|---|---|---|---|---|---|
| **LibRaw** | https://github.com/LibRaw/LibRaw | LGPL-2.1 **hoặc** CDDL-1.0 (tùy chọn) ✔ (file COPYRIGHT, © 2008-2026) | C++ | n/v (COPYRIGHT ghi 2026 → còn hoạt động) | **USE** (DLL động) | Build MSVC có sẵn (nmake/CMake). Crate Rust: `libraw-rs` 0.0.4 (MIT/Apache, cập nhật 2021 — bỏ), `libraw-sys` 0.1.1 (2015 — bỏ) → **tự viết `libraw-sys` bằng bindgen** (ADR-004). Chọn CDDL hoặc LGPL; không dùng demosaic pack GPL. |
| **rawler** (dnglab) | https://github.com/dnglab/dnglab | LGPL-2.1 ✔ (crate `rawler` 0.8.0, 2026-08-30) | Rust | 2026-08 | **USE hạn chế** (dự phòng/dev-test) | LGPL + link tĩnh Rust = khó tuân thủ → chỉ tách DLL hoặc dùng cho test/so sánh (khớp ADR-004). Dnglab LICENSE có thêm GPL/LGPL nhắc đến → kiểm tra từng crate trước khi dùng. |
| rawloader | crates.io `rawloader` | LGPL-2.1 ✔ (0.37.2, 2026-08-15) | Rust | 2026-08 | AVOID (cùng vấn đề LGPL tĩnh) | Nhánh tiền thân của rawler. |
| **rawspeed** | https://github.com/darktable-org/rawspeed (repo gốc `rawspeed/rawspeed` không tải được) | LGPL-2 ✔² (README vkdt ghi "rawspeed: LGPLv2") | C++ | n/v | **LEARN** / có thể **USE** DLL động | Giải mã mạnh nhất dự án mở, danh sách camera lớn; cân nhắc làm fallback thứ hai dạng DLL. Không có Rust crate chính thức. |
| rawpy | https://github.com/letmaik/rawpy | MIT ✔ (LICENSE) — bọc LibRaw (LGPL/CDDL) | Python/Cython | n/v | **REF-TOOL** (script test, golden image) | Chỉ dùng trong tooling Python, không phát hành. |
| **exiv2** | https://github.com/Exiv2/exiv2 | **GPL-2.0+** ✔ (LICENSE.txt, README ghi GPLv2) | C++ | n/v | **AVOID** (GPL) | Cấm link vào bản phát hành. |
| rexiv2 | crates.io `rexiv2` | GPL-3.0+ ✔ | Rust | 2023-01 | **AVOID** | Bọc exiv2 (GPL). |
| **kamadak-exif** | https://github.com/kamadak/exif-rs | BSD-2-Clause ✔ (crate 0.6.2, 2026-11-05; 21M tải) | Rust | 2026-11 | **USE** (đọc EXIF) | Chỉ đọc; thuần Rust. |
| **little_exif** | https://github.com/TechnikTobi/little_exif (crate `little_exif`) | MIT OR Apache-2.0 ✔ (0.6.23, 2026-01-13) | Rust | 2026-01 | **USE** (ghi EXIF khi export) | Repo URL suy từ tên crate — **?** xác nhận lại; dùng crates.io làm nguồn. |
| Adobe DNG SDK | https://helpx.adobe.com/camera-raw/digital-negative.html | Giấy phép SDK riêng của Adobe (permissive-ish, có điều khoản) **?** (chưa tải được) | C++ | n/v | **REF** (đặc tả DNG), AVOID mã nếu chưa đọc license | Dùng đặc tả DNG 1.7 để ghi DNG linear; không nhúng SDK khi chưa có xác nhận Legal. |
| `dng` crate | crates.io `dng` | **AGPL-3.0** ✔ (1.6.0) | Rust | 2026-07 | **AVOID** | AGPL. |
| Màu/tiện ích | `quick-xml` (xem §11) | — | — | — | — | Parse XMP preset. |

## 2. Trình chỉnh RAW đầy đủ (chỉ để học — chi tiết ở `03_LEARN_FROM_EDITORS.md`)
| Dự án | Repo | License | Ngôn ngữ | Hoạt động | Cách dùng | Ghi chú |
|---|---|---|---|---|---|---|
| darktable | https://github.com/darktable-org/darktable | **GPL-3.0** ✔ (LICENSE) | C | rất sôi động (module `agx`, `sigmoid`, `spektrafilm` xác nhận trong docs/mã) | **LEARN** | Cấm copy mã/shader/preset/LUT. |
| RawTherapee | https://github.com/RawTherapee/RawTherapee | **GPL-3.0** ✔ (LICENSE; nhắc cả AGPL trong văn bản) | C++ | n/v | **LEARN** | Có AMaZE demosaic (GPL3). |
| ART | https://github.com/agriggio/ART (hoặc bitbucket) | GPL-3.0 **?** (fork RawTherapee; LICENSE không tải được) | C++ | n/v | **LEARN** | Tài liệu ART về spectral film sim: https://artraweditor.github.io/SpectralFilmSimHowto |
| vkdt | https://github.com/hanatos/vkdt | **BSD-2-Clause** ✔² (LinuxLinks; README nói một số lib kèm theo license khác, vd rawspeed LGPL2, ffmpeg LGPL2) | C + GLSL/Vulkan | n/v | **LEARN** (kiến trúc graph); mã BSD-2 có thể dùng nếu Legal xác nhận trực tiếp từ LICENSE | Chưa tải được file LICENSE → **?** cần xác minh trước khi copy bất kỳ dòng nào. |
| **RapidRAW** | https://github.com/CyberTimon/RapidRAW | **AGPL-3.0** ✔ (LICENSE + badge README) | Rust + Tauri + wgpu + React | rất sôi động (changelog tới 2026-12-06) | **LEARN-only** (theo IP clean-room) | Công nghệ gần như trùng stack → rủi ro "tương tự bề mặt"; clean-room bắt buộc. |
| digiKam | https://github.com/digiKam/digikam | GPL-2.0+ **?** (README không tải được) | C++/Qt | n/v | **LEARN** (DAM/catalog) | — |
| Filmulator | https://github.com/CarVac/filmulator-gui | **GPL-3.0** ✔ (LICENSE) | C++/Qt | n/v | **LEARN** (mô hình phát phim) | — |
| PhotoFlow | https://github.com/aferrero2707/PhotoFlow | GPL-3.0 ✔ (LICENSE; có nhắc LGPL cho phần thư viện) | C++ | ít hoạt động? n/v | **LEARN** | Pipeline dựa trên libvips. |
| Siril | https://siril.org | GPL-3.0 **?** | C | n/v | Bỏ qua (thiên văn) | Chỉ tham khảo stacking/denoise nếu cần. |

## 3. Quản lý màu & khoa học màu
| Dự án | Repo | License | Lang | Cập nhật | Cách dùng | Ghi chú |
|---|---|---|---|---|---|---|
| **LittleCMS2** | https://github.com/mm2/Little-CMS | **MIT** ✔ (LICENSE) | C | n/v | **USE** (qua crate) | — |
| **`lcms2` crate** | https://github.com/kornelski/rust-lcms2 (crate `lcms2` 6.3.0) | MIT ✔ (crates.io) | Rust | 2026-11-18 (9M tải) | **USE** | `lcms2-sys` 4.2.0 MIT, build được với MSVC (vendored). Repo URL **?**. |
| **moxcms** | https://github.com/awxkee/moxcms | BSD-3-Clause OR Apache-2.0 ✔ (crates.io) | Rust | 2026-12-11 (171M tải) | **USE** (ứng viên chính, thuần Rust, nhanh; fallback lcms2) | Cần golden test đối chiếu với lcms2 (ΔE). |
| OpenColorIO | https://github.com/AcademySoftwareFoundation/OpenColorIO | **BSD-3-Clause** ✔ (LICENSE) | C++ | n/v | **REF/optional** | Crate `ocio-rs` 0.5.0 BSD-3 (2026-11-30). Quá nặng cho app nhẹ; dùng để học config ACES & kiểm chứng. |
| palette | https://github.com/Ogeon/palette | MIT OR Apache-2.0 ✔ | Rust | 2026-08-02 | **USE** (kiểu màu, CPU) | GPU dùng WGSL tự viết. |
| colour-science | https://github.com/colour-science/colour | **BSD-3-Clause** ✔ (LICENSE) | Python | n/v | **USE (tooling)** | Sinh golden data (CCT, CAT02, ΔE2000), không phát hành. |
| dcamprof / dcpTool | https://github.com/Beep6581/dcamprof (?), dcpTool | **?** (chưa xác minh; dcamprof là của Anders Torger, license khác nhau) | C++ | n/v | **LEARN/REF-TOOL** | Dùng để tự tạo profile màu từ target (clean-room), không nhúng. |
| ACES | https://github.com/ampas/aces-core (?) | Academy Software License (BSD-3-Clause-Clear tương đương) **?** | CTL/CLF | n/v | **REF** | Đọc đặc tả; không cần runtime. |
| Adobe DCP | — | Giấy phép riêng Adobe | — | — | **AVOID** | Theo `01_THIRD_PARTY_LICENSES.md` §3. |

## 4. Lens correction
| Dự án | Repo | License | Lang | Cập nhật | Cách dùng | Ghi chú |
|---|---|---|---|---|---|---|
| **lensfun (library)** | https://github.com/lensfun/lensfun | **LGPL-3.0** ✔ (README: "libraries ... LGPL v3"); COPYING gồm cả GPL/LGPL/AGPL text | C/C++ | n/v | **USE** (DLL động) hoặc tự parse DB | MSVC build được qua CMake. Có thể tự cài đặt model `ptlens/poly3/poly5` trong Rust (công thức công khai) để tránh LGPL-3. |
| **lensfun DB (XML)** | cùng repo, `data/db/` | **CC-BY-SA 3.0** ✔² (2 nguồn: Debian copyright/gói bên thứ ba) | XML | n/v | **REF-DATA** (kèm file riêng) | Ghi công; không trộn vào mã; sửa DB phải chia sẻ cùng license. |
| `lensfun` crate | crates.io `lensfun` | LGPL-3.0-or-later ✔ (0.7.0, 2026-04-19; 9k tải, ít dùng) | Rust | 2026-04 | **USE thận trọng** | Bọc lensfun; link động. Chưa kiểm tra chất lượng binding trên Windows. |
| Lensfun + RapidRAW | RapidRAW "Lensfun-exact" | AGPL | — | — | **LEARN-only** | Chỉ học cách mapping. |

## 5. Image I/O & xử lý
| Dự án | Repo | License | Lang | Cập nhật | Cách dùng | Ghi chú |
|---|---|---|---|---|---|---|
| **image-rs / `image`** | https://github.com/image-rs/image | MIT OR Apache-2.0 ✔ (0.25.10, 2026-03-10) | Rust | 2026-03 | **USE** (PNG/TIFF/WebP/..) | Chọn feature tối thiểu. |
| zune-image | https://github.com/etemesi254/zune-image | MIT OR Apache-2.0 OR Zlib ✔ (0.5.0, 2026-01-24) | Rust | 2026-01 | **USE tùy chọn** (JPEG decode nhanh) | Repo URL ?; bảo trì chậm. |
| libvips | https://github.com/libvips/libvips | **LGPL-2.1+** ✔ (LICENSE) | C | n/v | **AVOID** cho lõi (nặng, C-GObject); LEARN pipeline demand-driven | Crate `libvips` 2.3.0 MIT (bọc). |
| **libheif** | https://github.com/strukturag/libheif | **LGPL-3.0+** ✔² (COPYING gồm LGPL/GPL/MIT; thông lệ upstream là LGPL-3) | C++ | n/v | **USE tùy chọn** (DLL động) | `libheif-rs` 3.0.0 / `libheif-sys` 5.3.2 (MIT, 2026-11-20). **HEVC patent + x265 GPL**: tắt encoder x265; chỉ decode qua libde265 / Windows HEVC Extension. |
| libjxl | https://github.com/libjxl/libjxl | **BSD-3-Clause** ✔ | C++ | n/v | **USE tùy chọn** (JXL encode) | Có jpegli (BSD-3). |
| **jxl-oxide** | https://github.com/tirr-c/jxl-oxide (?) | MIT OR Apache-2.0 ✔ (crates.io 0.12.6, 2026-05-29) | Rust | 2026-05 | **USE** (giải mã JXL) | Chỉ decoder. |
| **turbojpeg** (libjpeg-turbo) | crates.io `turbojpeg` 1.6.0 | Unlicense OR MIT ✔ (2026-12-13); libjpeg-turbo BSD/IJG/Zlib | Rust+C | 2026-12 | **USE** (JPEG encode/decode) | `turbojpeg-sys` 1.2.0; build C bằng CMake, cần NASM trên MSVC. |
| mozjpeg | https://github.com/mozilla/mozjpeg | IJG + BSD + zlib ✔ (LICENSE.md); crate `mozjpeg` 0.10.13 "IJG" (2025-02) | C | 2025 | **USE tùy chọn** (export nén tối ưu) | — |
| ravif | crates.io `ravif` | BSD-3-Clause ✔ (0.13.0, 2026-01-19) | Rust | 2026-01 | **USE tùy chọn** (AVIF encode) | Dùng `rav1e` (BSD-2) bên trong. |
| **fast_image_resize** | https://github.com/Cykooz/fast_image_resize | MIT OR Apache-2.0 ✔ (6.2.0, 2026-11-20) | Rust | 2026-11 | **USE** (resize CPU SIMD) | — |
| kornia-rs | https://github.com/kornia/kornia-rs | Apache-2.0 ✔ (LICENSE trên GitHub; crates.io hiển thị cũ "non-standard", 0.1.5, 2024-07) | Rust | crates.io 2024 | LEARN/REF | Không nên phụ thuộc. |
| OpenCV | https://github.com/opencv/opencv | **Apache-2.0** ✔ | C++ | n/v | **AVOID** cho lõi (nặng ~) ; có thể dùng cho prototype | `opencv` crate 0.102.0 MIT (2026-11-08); build MSVC nặng. |
| imageproc | https://github.com/image-rs/imageproc | MIT ✔ (0.27.0, 2026-06-02) | Rust | 2026-06 | **USE (tiện ích CPU/test)** | — |
| G'MIC | https://github.com/GreycLab/gmic | **CeCILL v2.1** ✔ (COPYING; copyleft kiểu GPL) | C++ | n/v | **LEARN-only / AVOID** | CeCILL tương thích GPL → lây. |

## 6. GPU compute
| Dự án | Repo | License | Cập nhật | Cách dùng | Ghi chú |
|---|---|---|---|---|---|
| **wgpu** | https://github.com/gfx-rs/wgpu | MIT OR Apache-2.0 ✔ (31.0.1, 2026-12-05; LICENSE.MIT/.APACHE tồn tại) | 2026-12 | **USE** | DX12/Vulkan; ghim phiên bản vì breaking change nhanh. |
| **naga** | cùng repo wgpu | MIT OR Apache-2.0 ✔ (31.0.1) | 2026-12 | **USE** | Dịch WGSL → HLSL/SPIR-V; dùng để validate shader trong CI. |
| rust-gpu | https://github.com/Rust-GPU/rust-gpu | MIT OR Apache-2.0 ✔² (LICENSE-MIT) | n/v | **REF** | Nightly-pinned, không phù hợp v1.0. |
| vulkano | https://github.com/vulkano-rs/vulkano | MIT OR Apache-2.0 ✔ (0.35.2, 2025-08-16) | 2025-08 | AVOID | Chỉ Vulkan; mất DX12. |
| Halide | https://github.com/halide/Halide | MIT ✔ (LICENSE.txt, kèm Apache/BSD cho phần phụ) | n/v | **LEARN** (schedule) | Quá nặng cho app. |
| OpenCL | khronos | — | — | AVOID | Hỗ trợ kém trên Windows consumer. |
| Shader tham khảo | darktable/vkdt/RapidRAW | GPL/BSD-2?/AGPL | — | LEARN-only | Tự viết WGSL từ paper (xem `03`). |

## 7. AI runtime
| Dự án | Repo | License | Cập nhật | Cách dùng | Ghi chú |
|---|---|---|---|---|---|
| **ort** (pykeio) | https://github.com/pykeio/ort | MIT OR Apache-2.0 ✔ (2.0.0-rc.15, 2026-10-19; 31M tải) | 2026-10 | **USE** | Vẫn RC — ghim chính xác; feature `directml`, `load-dynamic` (ship `onnxruntime.dll`+`DirectML.dll`). |
| **ONNX Runtime** | https://github.com/microsoft/onnxruntime | **MIT** ✔ | n/v | **USE** (DLL) | Bản Microsoft.ML.OnnxRuntime.DirectML. |
| **DirectML** | https://github.com/microsoft/DirectML | MIT ✔ (repo mẫu); **redistributable** theo điều khoản Microsoft **?** | n/v | **USE** | Cần Legal đọc EULA tái phân phối. DirectML ở chế độ bảo trì (Microsoft khuyến nghị WinML) — **?** cần theo dõi, giữ CPU/WinML fallback. |
| candle | https://github.com/huggingface/candle | MIT OR Apache-2.0 ✔ (0.11.1, 2026-10-31) | 2026-10 | REF/fallback | Không có DirectML. |
| burn | https://github.com/tracel-ai/burn | MIT OR Apache-2.0 ✔ (0.23.0-pre.3) | 2026-11 | REF | Backend wgpu, ONNX import. Theo dõi. |
| tract | https://github.com/sonos/tract | MIT OR Apache-2.0 ✔ (0.23.11, 2026-11-27) | 2026-11 | **USE (fallback CPU thuần Rust)** | Không cần DLL; tốt cho model nhỏ (landmarks). |
| WinML | Windows App SDK | Microsoft EULA **?** | — | REF | Phương án thay DirectML (ADR-006 cần cập nhật). |

## 8. Model AI (tóm tắt — chi tiết ở `02_AI_MODEL_LICENSE_MATRIX.md`)
| Nhóm | Ứng viên chính | Verdict tóm tắt |
|---|---|---|
| Face detection | MediaPipe BlazeFace/Face Detector (Apache) ; YuNet (code BSD-3 ✔, opencv_zoo MIT ✔) | Dùng MediaPipe; YuNet dự phòng (dataset WIDER **?**) |
| Face detection NC | InsightFace SCRFD | **RED** (README: model NC) |
| Landmarks | MediaPipe Face Landmarker | USE (Apache theo Google; model card **?**) |
| Face/skin/hair seg | MediaPipe Selfie Multiclass (6 lớp) | **USE có điều kiện** (xem BLK-008) |
| Face parsing 19 lớp | BiSeNet/SegFormer train CelebAMask-HQ | **RED** (dataset NC) |
| Matting | MODNet (Apache ✔), U²-Net (Apache ✔), BiRefNet (MIT ✔ nhưng dataset hỗn hợp), RVM (GPL ✔ AVOID), RMBG (NC **?**) | Xem ma trận |
| SAM | SAM/SAM2/MobileSAM/EfficientSAM (Apache ✔) | USE (MobileSAM/SAM2-tiny) |
| Inpaint | LaMa (Apache ✔), MI-GAN (MIT ✔) | USE có điều kiện dataset Places |
| Denoise | NAFNet (MIT ✔, SIDD MIT ✔²), SCUNet/Restormer (dataset **?**) | NAFNet-SIDD ưu tiên |
| SR | Real-ESRGAN (BSD-3 ✔) | USE có điều kiện dataset |
| Depth | Depth Anything V2-**Small** Apache ✔ (Base/Large/Giant CC-BY-NC ✔) | Optional |

## 9. Film emulation / Looks
| Dự án | Repo | License | Cách dùng | Ghi chú |
|---|---|---|---|---|
| spektrafilm | https://github.com/andreavolpato/spektrafilm | Mã **GPL-3.0** ✔² (qua wrapper ComfyUI); hồ sơ phim CC-BY-SA 4.0 ✔²; **LUT xuất ra: license tùy biến** (có SPEKTRAFILM_LICENSE.txt) ✔² | **LEARN** (mô hình phổ), AVOID mã & LUT | Đã nằm trong darktable (module `spektrafilm`). Cần đọc LICENSE gốc **?**. |
| Spectral Film LUT (Jan Lohse) | https://janlohse.github.io/spectral_film_lut/ | **?** | LEARN | — |
| Filmulator | xem §2 | GPL-3 ✔ | LEARN | — |
| RawTherapee Film Simulation HaldCLUTs | RawPedia "Film Simulation" | **?** (RawPedia không nêu license; bộ gốc là của Pat David, một số thư mục thấy CC-BY-SA 4.0 ✔² cho repo "HaldCLUT Presets" riêng) | **AVOID** cho đến khi xác minh | CC-BY-SA lây "Adapted Material" — không dùng trong preset bán. |
| darktable LUT 3D | docs darktable | GPL (module) ; LUT người dùng đóng góp **?** | LEARN | — |
| Bộ LUT mở permissive | — | — | **Tự tạo** (bởi Trend Curator, license sở hữu) hoặc CC0 đã xác minh | Không tìm thấy bộ LUT permissive nào đã xác minh trong phiên này. |
| G'MIC color presets | gmic.eu | CeCILL / CC-BY-SA 2.0 **?** | AVOID | — |

## 10. UI & app
| Dự án | Nguồn | License | Cập nhật | Cách dùng | Ghi chú |
|---|---|---|---|---|---|
| **Tauri v2** (CLI npm 2.13.1; `@tauri-apps/api` 2.13.0) | https://github.com/tauri-apps/tauri | Apache-2.0 OR MIT ✔ (npm) | 2026-12 | **USE** | **Lưu ý**: crates.io `tauri` hiện tại là **3.0.0-alpha.7**; các plugin cũng đã lên 3.0 alpha → **ghim `tauri = "2"`** và plugin `^2`. |
| Plugins: updater, fs, dialog, store, log, single-instance, deep-link | https://github.com/tauri-apps/plugins-workspace | Apache-2.0 OR MIT ✔ (crates.io) | 2026-10…11 | **USE** | Bản 3.0.0-alpha trên crates.io; dùng bản 2.x. |
| **tauri-specta / specta** | https://github.com/specta-rs/tauri-specta | MIT ✔ (`tauri-specta =2.0.0-rc.30`, `specta =2.0.0-rc.29`, `specta-typescript =0.0.16`) | 2026-12 | **USE** | Typed IPC; ghim chính xác `=` (spike T-F04-01, CHG-010). |
| **Svelte 5** | https://github.com/sveltejs/svelte | MIT ✔ (5.61.1) | 2026 | **USE** | — |
| SvelteKit (static adapter) | sveltejs/kit | MIT ✔ (3.5.3) | 2026 | USE hoặc Vite thuần | Tauri thường dùng Vite SPA — chọn theo ADR-003. |
| Vite | vitejs/vite | MIT ✔ (8.4.4) | 2026 | **USE** | — |
| bits-ui | https://github.com/huntabyte/bits-ui | MIT ✔ (2.24.1) | 2026 | **USE** (headless: dialog, tooltip, popover) | — |
| melt-ui | `@melt-ui/svelte` | MIT ✔ (0.86.6) | n/v | REF | Đã chuyển sang bits-ui/Melt Next; ưu tiên bits-ui. |
| floating-ui | `@floating-ui/dom` | MIT ✔ (1.8.0) | 2026 | **USE** (tooltip vị trí) | bits-ui đã dùng sẵn. |
| TanStack Virtual | `@tanstack/svelte-virtual` | MIT ✔ (3.14.1) | 2026 | **USE** (lưới thumbnail) | — |
| **i18n**: Paraglide JS + `@inlang/plugin-icu1` | `@inlang/paraglide-js`, `@inlang/plugin-icu1` | MIT ✔ (3.5.1 / 1.3.12) | 2026 | **USE** | Type-safe, ICU qua `plugin-icu1` + flatten build-time; cài npm pin phiên bản, cấm CDN và cấm `plugin-i18next` (ADR-008, spike T-F05-01, CHG-010). |
| i18next | `i18next` | MIT ✔ (27.2.13) | 2026 | Fallback | — |
| typesafe-i18n | `typesafe-i18n` | MIT ✔ (5.27.1) | n/v | REF | — |
| Fluent | `fluent`/`fluent-bundle` (Rust 0.17/0.16, Apache-2.0 OR MIT ✔, 2025-05) ; `@fluent/bundle` 0.19.1 Apache-2.0 ✔ | — | 2025 | **USE nếu cần số nhiều/giống ngữ pháp phức tạp** | Hữu ích cho thêm tiếng Trung. |
| markdown-it | `markdown-it` | MIT ✔ (15.1.0) | 2026 | **USE** (sổ hướng dẫn) | + sanitize (DOMPurify) |
| mdsvex | `mdsvex` | MIT ✔ (1.2.0) | n/v | OPT | Guide biên dịch lúc build. |
| minisearch | `minisearch` | MIT ✔ (7.2.0) | 2026 | **USE** (tìm kiếm guide/tool) | Hỗ trợ bỏ dấu tiếng Việt qua `processTerm`. |
| flexsearch | `flexsearch` | Apache-2.0 ✔ (0.8.212) | 2026 | Fallback | — |
| Icons | `@lucide/svelte` | ISC ✔ (1.93.0) | 2026 | **USE** | — |
| Fonts | Be Vietnam Pro / Inter qua `@fontsource/*` | OFL-1.1 ✔ (5.3.x) | 2026 | **USE** (nhúng file, không CDN) | Kèm OFL; Be Vietnam Pro có đủ dấu tiếng Việt. |
| Histogram/curve component | — | — | — | **Tự viết** (canvas/WebGL) | Không tìm được component OSS đã xác minh phù hợp; học d3-shape (ISC) **?**. |

## 11. Lưu trữ & schema
| Dự án | License | Cập nhật | Cách dùng |
|---|---|---|---|
| `rusqlite` 0.44.0 | MIT ✔ (2026-12-10) | 2026-12 | **USE** (cache/index; SQLite public domain) |
| `sqlx` 0.9.1 | MIT OR Apache-2.0 ✔ | 2026-11 | Dự phòng (async) |
| `redb` 5.0.1 | MIT OR Apache-2.0 ✔ | 2026-12 | Tùy chọn (KV thuần Rust cho thumbnail) |
| `serde` 1.0.230 | MIT OR Apache-2.0 ✔ | 2026-12 | **USE** |
| `schemars` 1.2.3 | MIT ✔ | 2026-10 | **USE** (JSON Schema sidecar) |
| `jsonschema` 0.66.1 | MIT ✔ | 2026-12 | **USE** (validate sidecar `.literaw.json`) |
| `quick-xml` 0.42.0 | MIT ✔ | 2026-08 | **USE** (parse XMP) |

## 12. Testing & chất lượng
| Công cụ | License | Cập nhật | Dùng |
|---|---|---|---|
| cargo-nextest 0.9.154 | Apache-2.0 OR MIT ✔ | 2026-12 | USE |
| insta 1.49.0 | Apache-2.0 ✔ | 2026-10 | USE |
| proptest 1.12.0 | MIT OR Apache-2.0 ✔ | 2026-10 | USE |
| criterion 0.8.2 | Apache-2.0 OR MIT ✔ | 2026-02 | USE |
| divan 0.1.21 | MIT OR Apache-2.0 ✔ | 2025-04 | OPT |
| cargo-fuzz 0.13.2 | MIT OR Apache-2.0 ✔ | 2026-06 | USE (parser sidecar/XMP/cube) |
| cargo-llvm-cov 0.9.4 | Apache-2.0 OR MIT ✔ | 2026-12 | USE |
| cargo-deny 0.22.3 | MIT OR Apache-2.0 ✔ | 2026-12 | USE (bắt buộc CI) |
| cargo-audit 0.23.0 | Apache-2.0 OR MIT ✔ | 2026-11 | USE |
| cargo-mutants 27.1.0 | MIT ✔ | 2026-06 | USE (module lõi) |
| Vitest 5.1.2 / @testing-library/svelte 5.4.2 | MIT ✔ | 2026 | USE |
| Playwright 1.66.0 | Apache-2.0 ✔ | 2026 | USE (E2E trên WebView2 qua CDP) |
| tauri-driver + WebdriverIO (`@wdio/cli` 10.2.0 MIT ✔) | Apache/MIT | 2026 | USE (E2E thật trên .exe) |
| axe-core 4.14.1 | **MPL-2.0** ✔ | 2026 | USE (a11y, dev-only, không phát hành) |
| **NVIDIA FLIP** (https://github.com/NVlabs/flip) | **BSD-3-Clause** ✔ (LICENSE) | n/v | **USE** (so ảnh cảm nhận) |
| `image-compare` 0.5.0 | MIT ✔ | 2025-08 | USE (SSIM/hybrid trong Rust) |
| **dssim** (kornelski) | **AGPL-3.0** ✔ | 2026-08 | **AVOID link** (chỉ chạy như công cụ CLI ngoài ở CI nếu muốn; không nhúng). |
| pixelmatch (npm 8.0.0) | ISC ✔ | 2026 | OPT (so UI screenshot) |
| `flip` crate 0.1.0 | MIT (2017, không liên quan NVIDIA) | — | AVOID |
| **raw.pixls.us** | **CC0 1.0** cho >85% mẫu (thư mục `data-unique/` "masterset" chỉ public domain ✔²); một số mẫu cũ CC-BY-NC-SA 4.0 ✔² | — | **REF-DATA**: chỉ dùng masterset/`data-unique`; lưu `LICENSE`-tag từng file |

## 13. Observability & ops
| Công cụ | License | Cập nhật | Dùng |
|---|---|---|---|
| tracing 0.1.45 / tracing-subscriber 0.3.24 | MIT ✔ | 2026-12 | USE |
| tracy (wolfpld) | BSD-3-Clause ✔ (LICENSE) | n/v | USE (dev profiling; build feature-gated) |
| puffin 0.20.0 | MIT OR Apache-2.0 ✔ | 2026-03 | OPT (profiler nhúng) |
| sentry-rust 0.49.6 | MIT ✔ | 2026-11 | USE (opt-in crash) |
| minidumper 0.11.0 + crash-handler 0.8.1 (EmbarkStudios) | MIT OR Apache-2.0 ✔ | 2026-07/09 | **USE** (minidump cục bộ, gửi khi đồng ý) |
| PostHog | MIT (phần lớn) + thành phần license riêng ✔ (LICENSE ghi "Portions ... licensed as follows") ; `posthog-js` (Apache-2.0 AND MIT) ✔ | 2026 | OPT (self-host, telemetry opt-in); đọc kỹ thư mục `ee/` **?** |

## 14. Đóng gói & phát hành
| Công cụ | License | Cập nhật | Dùng |
|---|---|---|---|
| NSIS | zlib/libpng-style **?** (chưa tải) | n/v | USE (ADR-009) |
| cargo-xwin 0.25.0 | MIT ✔ | 2026-12 | USE (cross-compile dev; MSVC SDK có điều khoản Microsoft) |
| cargo-dist 0.34.0 | MIT OR Apache-2.0 ✔ | 2026-11 | REF (ưu tiên Tauri bundler) |
| cargo-about 0.9.3 | MIT OR Apache-2.0 ✔ | 2026-10 | **USE** (sinh THIRD_PARTY_NOTICES) |
| minisign 0.11.0 (crate) | MIT ✔ | 2026-12 | USE (ký bản cập nhật Tauri updater) |
| ed25519-dalek 3.0.0 | BSD-3-Clause ✔ | 2026-07 | USE (license key) |
| Azure Trusted Signing | dịch vụ Microsoft (không OSS) | — | USE (dịch vụ; GitHub Action của Azure **?** license) |
| git-cliff 2.14.2 | MIT OR Apache-2.0 ✔ | 2026-09 | USE (changelog) |
| release-please 17.12.1 | Apache-2.0 ✔ | 2026 | OPT |
| commitlint 21.3.0 | MIT ✔ | 2026 | OPT |
| Terraform providers (cloudflare, sentry) | MPL-2.0 (HashiCorp) / theo từng provider **?** | — | USE cho IaC; OpenTofu (MPL-2.0) thay thế nếu muốn tránh BUSL của Terraform CLI **?** (cần xác minh) |

## 15. Spec-driven / Agentic dev
| Công cụ | Repo | License | Ghi chú |
|---|---|---|---|
| GitHub spec-kit | https://github.com/github/spec-kit | MIT ✔ (LICENSE: © GitHub) | Dùng làm khung `/specify /plan /tasks` |
| OpenSpec | https://github.com/Fission-AI/OpenSpec | MIT ✔ | Delta-spec, hợp brownfield |
| BMAD-METHOD | https://github.com/bmad-code-org/BMAD-METHOD | MIT ✔ | Bộ agent vai trò |
| Kiro | kiro.dev (AWS) | Phần mềm đóng, không OSS **?** | Chỉ tham khảo |
| cucumber-rs | crates.io `cucumber` 0.23.0 | MIT OR Apache-2.0 ✔ (2026-04) | BDD acceptance |
| EARS | Phương pháp viết yêu cầu (không phải phần mềm) | n/a | Dùng làm mẫu câu |

---
## 16. Bill of Materials đề xuất v1.0
| # | Năng lực | Thành phần chọn | License | Nghĩa vụ chính | Fallback |
|---|---|---|---|---|---|
| 1 | RAW decode | LibRaw (DLL động, chọn CDDL-1.0 hoặc LGPL-2.1) | CDDL/LGPL ✔ | Kèm license + notice; cung cấp nguồn LibRaw/offer; không build tĩnh; không demosaic pack GPL | rawler (tách DLL) hoặc rawspeed DLL |
| 2 | EXIF đọc/ghi | kamadak-exif + little_exif | BSD-2 / MIT-Apache ✔ | Notice | Tự parse TIFF/IFD tối thiểu |
| 3 | Màu | moxcms (+ lcms2 đối chiếu) ; palette | BSD-3/Apache ; MIT ✔ | Notice | lcms2 (MIT) |
| 4 | Lens | Tự parse DB lensfun + công thức; hoặc lensfun DLL động | LGPL-3.0 (lib) + CC-BY-SA-3.0 (DB) ✔/✔² | Tách DB riêng, ghi công; LGPL-3 installation info | Bỏ qua hiệu chỉnh tự động, dùng profile thủ công |
| 5 | Image IO | image, turbojpeg, fast_image_resize, jxl-oxide (+ ravif/libheif tùy chọn) | MIT/Apache/BSD ✔ ; libheif LGPL-3 ✔² | Notice; HEIF: DLL động, HEVC giải mã nhờ OS | zune-image |
| 6 | GPU | wgpu + naga, WGSL tự viết | MIT/Apache ✔ | Notice | CPU path (rayon) |
| 7 | AI runtime | ort + ONNX Runtime + DirectML | MIT ✔ | Notice; kiểm tra EULA tái phân phối DirectML | tract (CPU) |
| 8 | Face/skin | MediaPipe Face Landmarker + Selfie Multiclass (chuyển ONNX từ TFLite chính thức) | Apache-2.0 (theo Google) | Kèm LICENSE + NOTICE + attribution (maintainer #6404 xác nhận cho Selfie Segmenter; #6425 chưa trả lời riêng Multiclass) | Skin mask cổ điển (YCbCr + guided filter) |
| 9 | Subject mask | MobileSAM / SAM2-tiny; U²-Net/MODNet (sau kiểm dataset) | Apache ✔ | Notice; ghi `models.lock.json` | Mask thủ công/brush |
| 10 | Inpaint | LaMa big-lama hoặc MI-GAN (sau Legal duyệt dataset Places) | Apache ✔ / MIT ✔ | như trên | Clone/heal cổ điển (PatchMatch tự viết) |
| 11 | Denoise AI | NAFNet-SIDD (tự convert ONNX từ repo MIT; **không** copy script GPL của darktable-ai) | MIT ✔ ; SIDD MIT ✔² | Notice | Denoise cổ điển (NLM/BM3D tự viết) |
| 12 | UI | Tauri 2 (2.13.1) + tauri-specta `=2.0.0-rc.30` / specta `=2.0.0-rc.29` / specta-typescript `=0.0.16` + Svelte 5 + Vite + bits-ui + floating-ui + TanStack Virtual + Lucide (CHG-010) + `tauri-plugin-dialog` 2.x (hộp chọn thư mục/tệp, T-U02-04) | MIT/Apache/ISC ✔ | Notice; ghim `=` cho bộ specta | — |
| 13 | i18n | Paraglide JS 3.5.1 + `@inlang/plugin-icu1` 1.3.12 (vi/en; npm-pinned, không CDN, cấm `plugin-i18next`; CHG-010) | MIT ✔ | Notice | i18next |
| 14 | Guide/search | markdown-it + DOMPurify + minisearch | MIT ✔ | Notice | flexsearch |
| 15 | Font | Be Vietnam Pro + Inter | OFL-1.1 ✔ | Kèm OFL, không bán riêng | Noto Sans |
| 16 | Storage | rusqlite, serde, serde_json, schemars, jsonschema, quick-xml, blake3, memmap2, trash (v5, MIT — xóa tệp ảnh/preset qua Thùng rác, DEC-053), notify, tokio-util, rayon, ryu (kiểm tra license từng crate; thêm `cargo deny`) (DEC-018, Q-P01-02, Q-P01-03) | MIT/Apache ✔ | Notice | redb |
| 17 | Test | nextest, insta, proptest, criterion, cargo-fuzz, llvm-cov, mutants; Vitest, Playwright, tauri-driver; ESLint, eslint-plugin-svelte, typescript-eslint; NVIDIA FLIP; image-compare | MIT/Apache/BSD ✔ | Dev-only | — |
| 18 | Test data | raw.pixls.us `data-unique` (CC0) | CC0 ✔² | Lưu nguồn | Tự chụp |
| 19 | Quan sát | tracing, tracing-subscriber, tracing-tracy (dev), minidumper+crash-handler, sentry (opt-in), tracy (dev) | MIT/Apache/BSD ✔ | Notice; opt-in | Log file cục bộ |
| 20 | Đóng gói | Tauri bundler + NSIS + minisign + cargo-about + git-cliff + zip ; Azure Trusted Signing | MIT/Apache ✔ | THIRD_PARTY_NOTICES tự sinh | cargo-dist |
| 21 | Quy trình | spec-kit / OpenSpec (chọn 1) + cucumber-rs | MIT ✔ | — | BMAD |
| 22 | Build/CI phụ trợ (dev/CI-only, không ship) | bindgen, vcpkg, CMake wrapper (build LibRaw); qoi (chỉ dev/test) | MIT/Apache/BSD ✔ | Không vào installer; `cargo deny` chặn nếu lọt vào dependency runtime | — |
| 23 | Preview sink Windows (ADR-012 mục 6, CHG-0024) | webview2-com 0.39.1 + windows 0.62.2 (đường SharedBuffer, `cfg(windows)`, COM/`unsafe` có `// SAFETY:`) | MIT ✔ ; MIT OR Apache-2.0 ✔ | Notice; `cargo deny check` khi thêm vào `Cargo.toml` | C3 (`Channel` thô, ADR-012 mục 2) |
| 24 | License key (ADR-010, Q-D04-03) | ed25519-dalek 3.0.0 + base64 0.23 | BSD-3 ✔ ; MIT OR Apache-2.0 ✔ | Notice; `cargo deny check` đạt (T-D04-02) | — |

### Điểm cần Legal/Tech Lead xử lý (rút ra từ rà soát)
1. **Tauri crates.io hiện ở 3.0 alpha** (2026-12) — dự án phải ghim 2.x.
2. **DirectML**: xác minh điều khoản tái phân phối + lộ trình (DirectML ở chế độ bảo trì) — thêm tract/CPU và đánh giá WinML (cập nhật ADR-006).
3. **lensfun LGPL-3.0**: ưu tiên tự cài đặt model biến dạng và chỉ đọc DB CC-BY-SA tách file.
4. **Model**: không model nào được vào `models.lock.json` nếu chưa điền 3 license (code, weights, dataset) — xem `02`.
5. Không dùng các nguồn AGPL/GPL (exiv2, rexiv2, dng, dssim, G'MIC, RapidRAW, darktable…) ngoài LEARN.
6. Đặt tên không-gian màu: dùng "AdobeRGB-compatible (1998)", không dùng thương hiệu "Adobe RGB" làm tên sản phẩm.
7. Dữ liệu phổ ColorChecker (X-Rite/BabelColor): xác minh quyền dùng/tái phân phối trước khi đưa vào `testdata/`; ưu tiên số liệu công bố tự do.
8. Bằng sáng chế: rà soát guided filter, dark channel (haze), local Laplacian (LLF) — LLF đặt sau feature flag cho đến khi Legal duyệt.
9. SPEC-D07: kiểm tra license npm (license-checker) song song `cargo deny`/`cargo-about`.

### 16.1 Bổ sung license gate cho SPEC-M02 (T-M02-02, 2026-12-22)
Nguồn: crates.io API (trường `license` của phiên bản), PyPI JSON, LICENSE trên GitHub. `cargo deny check licenses` chạy với `deny.toml` hiện có trên project probe (`ort`, `reqwest`/rustls, `sha2`, `ed25519-dalek`, `zstd`, `wiremock`) → **licenses ok**, không cần đổi allow-list.

| Thành phần | Phiên bản đã kiểm | License | Nguồn | Kết quả |
|---|---|---|---|---|
| reqwest (rustls) | 0.13.5 | MIT OR Apache-2.0 ✔ | github.com/seanmonstar/reqwest | Dùng |
| rustls / aws-lc-rs (kéo theo bởi reqwest) | 0.23.49 / 1.20.0 | Apache/ISC/MIT-0 ✔ (cargo-deny pass) | github.com/rustls | Dùng; Notice |
| sha2 | 0.11.3 | MIT OR Apache-2.0 ✔ | github.com/RustCrypto/hashes | Dùng |
| ed25519-dalek | 3.0.0 (stable) | BSD-3-Clause ✔ | github.com/dalek-cryptography | Dùng (BOM, ADR-010); pin phiên bản ở T-M02-04 |
| zstd (+ zstd-sys) | 0.14.5 | BSD-3-Clause ✔ (zstd-sys: BSD-2) | github.com/gyscos/zstd-rs | Dùng; Notice |
| ort (+ ort-sys) | =2.0.0-rc.15 (chỉ có bản RC) | MIT OR Apache-2.0 ✔ | github.com/pykeio/ort | Dùng (ADR-013); ONNX Runtime 1.24.x là MIT ✔ |
| DirectML (runtime Windows) | — | Điều khoản Microsoft (không phải OSS) ⚠ | — | **Chờ Legal** (mục 2 "Điểm cần xử lý") trước khi tái phân phối |
| wiremock (dev) | 0.6.5 | MIT/Apache-2.0 ✔ | github.com/LukeMathWalker/wiremock-rs | Dev-only |
| windows | 0.62.2 (đã trong Cargo.lock) | MIT OR Apache-2.0 ✔ | github.com/microsoft/windows-rs | Dùng |
| minisign-verify | — | Không dùng (Q11) | — | Loại |
| tf2onnx | 1.17.0 | Apache-2.0 ✔ (LICENSE repo; metadata PyPI trống) | github.com/onnx/tensorflow-onnx | Dev/tool, không ship |
| onnx | 1.24.0 | Apache-2.0 ✔ (LICENSE repo) | github.com/onnx/onnx | Dev/tool, không ship |
| onnx-simplifier (onnxsim) | 0.9.0 | Apache-2.0 ✔ (LICENSE repo; metadata PyPI trống) | github.com/daquexian/onnx-simplifier | Dev/tool, không ship |
| onnxconverter-common | 1.16.0 | MIT ✔ | github.com/microsoft/onnxconverter-common | Dev/tool |
| onnxruntime (Python) | 1.24.4 (khớp ORT ADR-013) | MIT ✔ | onnxruntime.ai / PyPI | Dev/tool |
| ai-edge-litert | 2.5.0 | Apache-2.0 ✔ (classifier PyPI) | developers.google.com/edge/litert | Dev/tool, không ship |

Đề xuất cập nhật BOM (DEC-027, chờ Tech Lead + Legal duyệt): thêm dòng 24 "AI license gate/tooling" với các crate runtime ở trên (MIT/Apache/BSD ✔) và các công cụ Python ở trạng thái dev-only. Không có thành phần GPL/LGPL/AGPL/CC-BY-NC mới.
