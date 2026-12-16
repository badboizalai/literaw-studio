# Bề mặt FFI LibRaw cho SPEC-P01 (mở rộng allowlist SPEC-F01)

Status: Draft · Owner: Tech Lead · Liên quan: SPEC-F01 `contracts/raw-sys-build.md` (allowlist tối thiểu), ADR-004, ADR-011 (đề xuất).

## 1. Hàm C API cần dùng
| Hàm | F01 có? | Dùng cho | Ghi chú an toàn |
|---|---|---|---|
| `libraw_init(flags)` | ✔ | tạo handle | NULL → `Oom` |
| `libraw_open_buffer(lr, buf, size)` | ✔ | mở từ mmap/heap | buffer phải sống tới `recycle` |
| `libraw_unpack(lr)` | ✔ | mosaic | chỉ sau kiểm giới hạn |
| `libraw_recycle(lr)` / `libraw_close(lr)` | ✔ | RAII | Drop luôn gọi `close` |
| `libraw_version()` / `libraw_versionNumber()` / `libraw_capabilities()` | ✔ | báo cáo, bảng máy ảnh | |
| `libraw_strerror(code)` | ✔ | log debug | không đưa lên UI |
| `libraw_unpack_thumb(lr)` | **thêm** | preview nhúng (mặc định) | ADR-004 chưa nêu → Q-P01-02 |
| `libraw_unpack_thumb_ex(lr, idx)` | **thêm** (LibRaw ≥ 0.21) | chọn preview theo `thumbs_list` | nếu bản ghim < 0.21 → chỉ `unpack_thumb` |
| `libraw_set_progress_handler(lr, cb, data)` | **thêm** | hủy/timeout | cb `extern "C"` bọc `catch_unwind`, trả 1 để hủy |
| `libraw_set_memerror_handler(lr, cb, data)` | **thêm** | phát hiện OOM | không panic trong cb |
| `libraw_set_dataerror_handler(lr, cb, data)` | **thêm** | cờ `partial` | đếm atomic |
| `libraw_COLOR(lr, row, col)` | **thêm** | chuẩn hóa CFA | chỉ trên lưới 6×6 |
| `libraw_adjust_sizes_info_only(lr)` | **thêm (tùy chọn)** | kích thước sau flip cho meta-only | không gọi khi decode |
| `libraw_get_raw_width/height`, `libraw_get_iwidth/iheight` | **thêm (tùy chọn)** | tiện ích | có thể đọc struct trực tiếp |

**Không dùng (cấm trong đường chính, chỉ test golden P03):** `libraw_dcraw_process`, `libraw_dcraw_make_mem_image`, `libraw_raw2image`, `libraw_dcraw_ppm_tiff_writer`, `libraw_open_file`/`open_wfile` (dự phòng, xem plan §2.7). Kiểm bằng test grep `tools/ci/forbid-libraw-process.sh` trên `crates/literaw-raw/src`.

## 2. Struct đọc trực tiếp (`libraw_data_t`)
`sizes` (raw_width/height, width/height, top/left_margin, raw_pitch, flip), `idata` (make, model, normalized_make/model, filters, xtrans, colors, dng_version), `color` (black, cblack[LIBRAW_CBLACK_SIZE], maximum, linear_max[4], cam_mul[4], pre_mul[4], cam_xyz[4][3], rgb_cam, dng_color[2], dng_levels, baseline_exposure), `other` (iso_speed, shutter, aperture, focal_len, timestamp, artist, desc, parsed_gps), `lens` (Lens, LensMake, MinFocal, MaxFocal, MaxAp4MinFocal, FocalLengthIn35mmFormat, makernotes.*), `makernotes.fuji` (DynamicRange, FilmMode — tùy phiên bản), `rawdata` (raw_image, raw_alloc, color3/4_image, float_image), `thumbnail`, `thumbs_list` (≥ 0.21), `rawparams` (max_raw_memory_mb, options).

bindgen: allowlist type `libraw_.*` đã có (F01); thêm `allowlist_function("libraw_(unpack_thumb(_ex)?|set_(progress|memerror|dataerror)_handler|COLOR|adjust_sizes_info_only|get_.*)")`, `allowlist_var("LIBRAW_.*")`. Cập nhật `LIBRAW_REGEN_BINDINGS` snapshot.

## 3. Quy ước an toàn FFI
1. Mọi `unsafe` nằm trong `crates/literaw-raw/src/handle.rs` + `cfa.rs`; mỗi khối có comment `// SAFETY:`; `#![deny(unsafe_op_in_unsafe_fn)]`.
2. Không bao giờ để panic Rust đi qua callback C: `extern "C" fn cb(...) -> c_int { std::panic::catch_unwind(|| ...).unwrap_or(1) }`.
3. Con trỏ `raw_image` chỉ đọc trong phạm vi `&LibRawHandle`; kiểm `raw_pitch >= raw_width*2`, `top_margin+height <= raw_height`, `left_margin+width <= raw_width` trước khi tạo slice (bảo vệ dữ liệu hỏng).
4. Chuỗi C (`make`, `model`, `artist`…) đọc bằng `CStr::from_bytes_until_nul` trên mảng cố định (không `CStr::from_ptr` vô hạn); giải mã UTF-8 lossy, cắt độ dài theo schema.
5. Mỗi handle chỉ dùng trên 1 luồng (`!Sync`); không chia sẻ handle giữa decode song song (TC-INT-RAW-015).
6. Biến môi trường/`LIBRAW_*` từ F01 không đổi; OpenMP tắt (F01) — song song hóa ở tầng Rust.
