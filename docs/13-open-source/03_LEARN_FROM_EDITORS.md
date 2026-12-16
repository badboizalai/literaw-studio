# 03 — Học từ các trình chỉnh RAW mã nguồn mở (LEARN-only)
- **Mục đích**: Chỉ ra module/thuật toán đáng học ở từng trình chỉnh OSS, kèm đường dẫn tài liệu/mã nguồn, để Imaging Scientist và Tech Lead tự cài đặt lại **từ paper/ý tưởng** (clean-room).
- **Phạm vi**: darktable, RawTherapee, ART, vkdt, RapidRAW, Filmulator, digiKam, PhotoFlow, spektrafilm.
- **Chủ sở hữu**: Imaging/Color Scientist. **Trạng thái**: Draft, 2026-12-16.
- **Liên kết**: `01_OSS_CATALOG.md` §2, `../11-legal/04_IP_CLEAN_ROOM_POLICY.md`.

## 0. Quy tắc clean-room (bắt buộc)
| Dự án | License (✔ = đã đọc file) | Được phép |
|---|---|---|
| darktable | GPL-3.0 ✔ | Đọc tài liệu người dùng, paper được trích dẫn; **không copy mã, shader (.cl), preset, LUT, giá trị hằng số số học dài** |
| RawTherapee, ART | GPL-3.0 ✔ / ? | như trên |
| RapidRAW | **AGPL-3.0** ✔ | Chỉ ý tưởng kiến trúc ở mức khái niệm; **kiến trúc gần như trùng stack của ta (Rust+Tauri+wgpu) → rủi ro "tương tự bề mặt"**: người cài đặt không được mở mã RapidRAW trong lúc viết phần tương ứng; ghi nhật ký nguồn tham khảo |
| Filmulator, PhotoFlow | GPL-3.0 ✔ | LEARN |
| vkdt | BSD-2-Clause ✔² (thứ cấp; một số lib kèm theo LGPL) | LEARN; chỉ copy mã khi Legal đã đọc LICENSE gốc và loại phần LGPL |
| spektrafilm | GPL-3.0 (mã) ✔², CC-BY-SA 4.0 (hồ sơ phim) ✔², LUT custom ✔² | LEARN mô hình vật lý; không dùng mã/LUT/hồ sơ |
Quy trình: (1) người **đọc** ghi "spec ý tưởng" bằng lời + paper gốc; (2) người **cài đặt** khác chỉ nhìn spec + paper; (3) so sánh output bằng golden image, không so mã.

## 1. darktable (GPL-3.0) — LEARN
Mã module nằm ở `src/iop/*.c` ✔ (đã xác nhận tồn tại: `filmicrgb.c`, `sigmoid.c`, `agx.c`, `colorbalancergb.c`, `diffuse.c`, `bilat.c`, `exposure.c`) — repo https://github.com/darktable-org/darktable. Tài liệu người dùng: https://docs.darktable.org/usermanual/ (host không truy cập được trong phiên rà soát → đường dẫn module theo mẫu `.../module-reference/processing-modules/<tên>/`; riêng `spektrafilm` đã xuất hiện ở kết quả tìm kiếm: https://docs.darktable.org/usermanual/development/en/module-reference/processing-modules/spektrafilm/).

| Chủ đề | Module / tệp | Học gì | Áp dụng cho LiteRAW |
|---|---|---|---|
| Scene-referred pipeline | khái niệm "scene-referred workflow" | Làm việc trong không gian tuyến tính; display transform ở cuối | Khớp quyết định pipeline float linear |
| Tone mapping | `filmicrgb.c` (filmic RGB), `sigmoid.c`, `agx.c` | Ba cách nén dải động: spline có "latitude" (filmic), sigmoid mượt 2 tham số (contrast, skew), AgX (kiểu Troy Sobotka: log + sigmoid + inset/outset để tránh bão hòa gắt) | Cài đặt 1 tone mapper chính (sigmoid hoặc AgX) + "look" dễ hiểu 1 nút cho tầng One-click; tài liệu paper: AgX (Sobotka) **?** cần link chính thức |
| Điều chỉnh màu | `colorbalancergb.c` (color balance rgb) | Tách 4-way (shadows/mid/highlights/global) trong không gian JzAzBz/Ych; "chroma/ saturation/ vibrance/ brilliance" tách bạch | Cơ sở cho bộ "Màu da Á" (hue-skin protect); tham chiếu paper JzAzBz (Safdar 2017) |
| Chi tiết cục bộ | `bilat.c` (local contrast) + `diffuse.c` (diffuse or sharpen) | Local laplacian/bilateral grid; khuếch tán dựa PDE làm sharpen/deblur/dehaze | Paper "Fast Local Laplacian Filters", "Bilateral Guided Upsampling" |
| Exposure/black | `exposure.c` | Quản lý black level & compensation | Đối chiếu số khi so golden |
| Denoise | module `denoise (profiled)`, `astrophoto denoise`, và pipeline AI (repo https://github.com/darktable-org/darktable-ai, GPL-3 ✔) | Khối chuẩn hóa nhiễu dựa profile noise (Poisson-Gauss, VST Anscombe); AI denoise tiling 768×768 baked-size | Chỉ học *cách ghép tile* và manifest model; **không copy script/weights** |
| Demosaic | `demosaic.c` (RCD, PPG, VNG, Markesteijn X-Trans) | Thuật toán RCD (Ratio Corrected Demosaicing) — bài báo công khai | Ta dùng LibRaw cho v1; học RCD cho phiên bản GPU |
| Màu | `channelmixerrgb.c` (CAT16 white balance), `colorin`, input profile, "Spektrafilm" (module mới) | CAT16 adaptation trong RGB thay vì Bradford; mô hình phổ phim | Tham chiếu CAT16 (Li 2017) + chuẩn CIECAM16 |
| Masking | Parametric & drawn masks, "guided filter feathering" | Mask kết hợp tham số + hình học, feather bằng guided filter | Thiết kế mask engine |
| Hiệu năng | OpenCL tiling + mipmap cache `src/common/` | Tile pipeline & cache theo thumbnail pyramid | Tham chiếu ADR-005 |
| Tài liệu dev | Mã nguồn (đọc, không copy) | Cách ghi `history` stack + `xmp` sidecar | Khớp ADR-007 (sidecar) |

## 2. RawTherapee (GPL-3.0) & ART — LEARN
Repo https://github.com/RawTherapee/RawTherapee ; đã xác nhận tồn tại các tệp trong `rtengine/`: `dcp.cc`, `amaze_demosaic_RT.cc`, `ipwavelet.cc` (✔ HTTP 200). Tài liệu người dùng: RawPedia https://rawpedia.rawtherapee.com/ (đã xuất hiện: https://rawpedia.rawtherapee.com/Film_Simulation). ART: https://artraweditor.github.io/ và https://artraweditor.github.io/SpectralFilmSimHowto ✔² (hướng dẫn spectral film sim).

| Chủ đề | Học gì | Ghi chú |
|---|---|---|
| AMaZE demosaic (`amaze_demosaic_RT.cc`, GPL-3) | Giải thuật chuẩn chất lượng cao cho Bayer; nghiên cứu mô tả thuật toán (Emil Martinec) | Học ý tưởng; LibRaw có demosaic pack GPL3 → **cấm** |
| Capture Sharpening (RL deconvolution trước demosaic/ở dải tuyến tính) | Richardson-Lucy trên luminance, tiền xử lý trước khi tone-mapping để tránh halo | Tên tệp chính xác trong `rtengine/` chưa xác minh (`capturesharp.cc` 404); RapidRAW changelog 2026-11-28 cũng nói "RawTherapee-style Capture Sharpening" ✔ |
| Wavelet "Local Adjustments / Contrast by detail levels" (`ipwavelet.cc`) | Phân rã wavelet à trous + chỉnh theo mức chi tiết (retouch da: giảm mức mịn nhỏ) | Cơ sở cho frequency separation; tự cài đặt à-trous từ paper |
| DCP (`dcp.cc`) | Đọc cấu trúc `DCP` (HueSatMap, ForwardMatrix) | Chỉ để hiểu định dạng; DCP Adobe cấm dùng |
| Film Simulation | HaldCLUT 3D → cách nội suy LUT (trilinear/tetrahedral) | **Không dùng bộ HaldCLUT** (license chưa xác minh) |
| Dual-illuminant, white balance spot | Cách nội suy ma trận theo CCT | ✔ |

## 3. vkdt (BSD-2 ✔², thứ cấp) — LEARN kiến trúc
Repo https://github.com/hanatos/vkdt ; đã xác nhận tệp `src/pipe/graph.h` tồn tại ✔ (HTTP 200). Tài liệu: bài giảng tác giả Johannes Hanika, thread "vkdt dev diary" ở https://discuss.pixls.us/t/vkdt-dev-diary-pt2/28540 ✔² (kết quả tìm kiếm).
| Chủ đề | Học gì | Áp dụng |
|---|---|---|
| **Node graph trên GPU** (`pipe/graph.h`) | Pipeline mô tả là DAG gồm *module* → *node* → *compute shader*; nhiều module gộp thành một lần dispatch; cấp phát ảnh trung gian dùng chung (aliasing buffer) | Mô hình `node cache` trong ADR-005: key = hash(tham số + hash upstream) |
| Hiệu năng | Hiển thị trực tiếp bằng Vulkan swapchain, tránh readback CPU | So sánh với phương án `PreviewSink` (ADR-005, IMP-UI-002) |
| Cấu hình module bằng file mô tả (`.cfg`/`.connectors`) | Mô-đun hóa khai báo thay vì hard-code | Cân nhắc DSL JSON cho node (`schemars`) |
| Giấy phép | BSD-2 nhưng nhiều thư viện đi kèm khác (rawspeed LGPLv2, ffmpeg LGPLv2) | Phải kiểm tra từng thư mục khi tái dùng |

## 4. RapidRAW (AGPL-3.0 ✔) — LEARN-only, cực kỳ thận trọng
Repo https://github.com/CyberTimon/RapidRAW ; stack: Rust + Tauri + wgpu + giao diện web (badge README ✔); đã xác nhận có shader tại `src-tauri/src/shaders/shader.wgsl` ✔ (HTTP 200) — **chỉ biết tên, không được đọc nội dung khi cài đặt phần tương ứng**. README ghi "Published the technical reference that explains the full processing pipeline" (2026-10-25 ✔) → tài liệu công khai mô tả pipeline (đọc ở mức khái niệm).
| Điểm đáng để ý (qua changelog README ✔) | Bài học |
|---|---|
| Chuyển pipeline sang không gian Rec.2020; dual-illuminant RAW matrices; gamut compression (2026-10-24, 2026-11-17) | Xác nhận hướng "working space rộng + gamut compression" của ta |
| AgX là port của darktable AgX (2026-11-17) | Cho thấy cách các OSS chia sẻ ý tưởng; **cũng cho thấy rủi ro** license chéo — với ta: tự cài đặt từ spec/paper |
| AI mask (face/text), sky/foreground, depth maps, denoise cache, background AI job queue với DirectML (2026-10-21/22) | Xác nhận tính khả thi stack AI+DirectML; thiết kế job queue của ta độc lập |
| "Lens correction Lensfun-exact", Capture Sharpening kiểu RT, RapidRes SR | Hướng tính năng cạnh tranh; ta khác biệt ở **retouch chân dung châu Á, i18n VN, guide/tooltip** |
| Preview/GPU renderer, cached GPU pipelines | Cùng bài toán ADR-005 — kiểm chứng bằng benchmark riêng |
Cảnh báo: RapidRAW là sản phẩm cạnh tranh trực tiếp & AGPL → không nhận đóng góp/ mã từ đây, không sao chép UI/preset/ngôn ngữ thiết kế.

## 5. Các dự án khác
| Dự án | Học gì | License |
|---|---|---|
| **Filmulator** (https://github.com/CarVac/filmulator-gui) | Mô phỏng phát triển phim (khuếch tán hóa chất, độ nhạy từng lớp) cho tone mapping tự nhiên | GPL-3 ✔ |
| **PhotoFlow** (https://github.com/aferrero2707/PhotoFlow) | Kiến trúc layer-based non-destructive trên libvips; "tone mapping + RAW mixer" | GPL-3 ✔ |
| **digiKam** (https://github.com/digiKam/digikam) | Quản lý thư viện/ tag/ face recognition, DB schema (SQLite/MySQL) | GPL ? |
| **spektrafilm** (https://github.com/andreavolpato/spektrafilm) | Mô hình phổ: phim âm bản → in giấy; hồ sơ phim → LUT. Đã tích hợp darktable và ART | GPL-3 ✔²; hồ sơ CC-BY-SA 4.0 ✔²; LUT license custom ✔² |
| **Spectral Film LUT** (Jan Lohse) https://janlohse.github.io/spectral_film_lut/ | Pipeline phổ → LUT cho video | ? |
| **Siril** | Stacking/denoise thiên văn | Bỏ qua |

## 6. Bảng học thuật nên đọc (không license) — nguồn để cài đặt clean-room
| Chủ đề | Tài liệu gợi ý (tên bài/khái niệm — cần tra link chính thức khi viết spec) |
|---|---|
| Demosaic | RCD (Luis Sanz Rodríguez); Malvar-He-Cutler; X-Trans: Markesteijn |
| Tone mapping | Hable "Filmic tonemapping"; Sobotka AgX; Reinhard 2002; ACES RRT/ODT (Academy) |
| Màu | CAT16 / CIECAM16 (CIE 248:2022), JzAzBz (Safdar et al. 2017), Oklab (Ottosson 2020), ΔE2000 (Sharma 2005) |
| Làm mịn da | Frequency separation, Guided filter (He et al. 2010), Bilateral grid (Chen et al. 2007), Local Laplacian |
| Sharpen | Richardson-Lucy; Unsharp mask với luminance masking |
| Denoise | Foi 2008 (noise model Poisson-Gauss), VST+BM3D (Dabov 2007), NAFNet (Chen 2022) |
| GPU | WGSL spec (W3C), "Parallel prefix sum" histogram, tiled bilateral |
Các tiêu đề trên nêu theo hiểu biết chung; **người viết spec phải tra URL chính thức (arXiv/DOI) và ghi vào tài liệu clean-room** — phiên rà soát này không xác minh được URL của từng bài.

## 7. Đề xuất hành động
1. Lập "Spec ý tưởng" mỗi module (AgX/sigmoid, color balance, frequency separation, capture sharpening, node cache) — người đọc ≠ người cài đặt.
2. Xây `reference-renders/`: ảnh RAW từ raw.pixls.us (CC0 `data-unique`) → so với darktable/RT bằng **NVIDIA FLIP (BSD-3 ✔)**, không sao chép tham số.
3. Mỗi PR có mục "Nguồn tham khảo" liệt kê paper/tài liệu; cấm dán link mã GPL/AGPL trong comment.
