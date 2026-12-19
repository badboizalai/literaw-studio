---
id: CHG-0021
title: Duyệt SPEC-P12-export-encoders (đóng câu hỏi mở Q-P12-01..11, đồng bộ hợp đồng, Draft→Approved)
spec: SPEC-P12-export-encoders
status: Approved
owner: Tech Lead
---
# CHG-0021 — Duyệt SPEC-P12-export-encoders (Gate S1/S2)

> Thực hiện theo ủy quyền duyệt của chủ dự án (tiền lệ `8dd2b61` / `CHG-0001`). Toàn bộ câu hỏi mở `Q-P12-01`…`Q-P12-11` trong `specs/features/SPEC-P12-export-encoders/spec.md` được đóng, đối chiếu chéo với mã nguồn đã merge (`crates/`), các spec đã `Approved` (`SPEC-F04`, `SPEC-F05`, `SPEC-P01`…`SPEC-P04`, `SPEC-P13`) và `06_CONSISTENCY_DECISIONS` (DEC-046…051, DEC-110, DEC-132, DEC-154, DEC-162); sau đó chuyển `SPEC-P12` sang `Approved` (`spec.md` v0.3, `plan.md` v0.3 `Approved`, `tasks.md` `Active`). Không sửa spec đã `Approved` nào, không sửa `specs/README.md` hay `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md` (để đợt đồng bộ sau).

## 1. Quyết định đóng câu hỏi mở (Q-P12-01…11)

| Câu hỏi | Quyết định | Căn cứ & tác động |
|---|---|---|
| **Q-P12-01** (HEIF ở 1.0) | **Không có HEIF ở 1.0**; AVIF (`ravif`) là Should sau flag `export-avif`, tắt mặc định. | DEC-047; x265 GPL bị cấm (Hiến chương 9), kvazaar rủi ro bằng sáng chế HEVC, extension Windows trả phí. |
| **Q-P12-02** (WebP) | **Hoãn v1.x**; thêm libwebp vào BOM §16 khi đó. | DEC-047; libwebp chưa có trong BOM. Tooltip bỏ nhắc WebP (Q-P12-06). |
| **Q-P12-03** (AVIF với AdobeRGB/Rec.2020) | **AVIF 1.0 chỉ cho `srgb`/`displayP3`** (nclx/CICP, thêm ICC nếu `ravif` hỗ trợ); `validate` từ chối AVIF + `adobeRgb`/`rec2020` bằng `E_INVALID_ARG{path:"/colorSpace", reason:"avif_color_space"}`. | Phương án thận trọng (không có DEC); tránh tệp AVIF sai màu khi không nhúng được ICC. Áp vào REQ-P12-07, AC-P12-01, AC-P12-06, `export_types.rs`, schema `$comment`, `metadata-mapping.md`, T-P12-02/13. Mở rộng cần CHG sau spike T-P12-01. |
| **Q-P12-04** (Vị trí resize) | **Resize trong resample tuyến tính N17** (một lần Lanczos-3), N19 chỉ sharpen. | DEC-046. Image Scientist duyệt lại ở T-P12-16; `02_IMAGE_PIPELINE` §3 đồng bộ đợt sau. |
| **Q-P12-05** (Token tên tệp) | **BR-018 (+ `{rating}`) là bộ chuẩn**; bí danh `{name}` ≡ `{original}`, `{seq:N}` ≡ `{seq:0…0}` (N số 0); token tự do hoãn v1.x. | DEC-048; khớp tooltip `export.file.naming` (`{name}_{seq:3}`, đã escape ICU theo DEC-163). Áp vào REQ-P12-15, `filename-template.md`, T-P12-04. |
| **Q-P12-06** (Nội dung tooltip sai phạm vi) | **Giữ key, sửa nội dung vi+en ở T-P12-14**: bỏ WebP (`export.file.{format,quality}`), bỏ ProPhoto (`export.color.space`). | DEC-101 (`locales/*.json` là nguồn tooltip), DEC-153 (không có đích ProPhoto). Không cần CHG vì key không đổi. |
| **Q-P12-07** (libjpeg-turbo hai lần) | **Một bản libjpeg-turbo 3.x ghim dùng chung** cho LibRaw và `turbojpeg`; không link tĩnh bản thứ hai; fallback `jpeg-encoder` chỉ khi DLL lỗi. | DEC-051 (installer D01 đóng gói `libraw.dll`, `libz.dll`, `jpeg62.dll`). Spike T-P12-01 xác minh MSVC/NASM + ABI. |
| **Q-P12-08** (Event tạm dừng/xung đột) | **Dùng `job://paused{jobId, reason}` đã merge** (`JobPauseReason = user\|disk\|permission\|conflict`); chi tiết `{imageId, candidateName}` lấy qua command mới `exp_pending_prompt{jobId}`; **không** namespace `exp://`, **không** thêm `job://prompt`. | DEC-049 + mã F04 (`crates/literaw-app/src/ipc/jobs.rs`). `job://prompt` chưa có trong SPEC-F04 (Approved) và sẽ đưa tên tệp vào event, trái REQ-P12-28/NFR-048 → thay bằng command, không cần CHG cho F04. |
| **Q-P12-09** (Serial, CameraOwnerName) | **Bỏ ở mọi chính sách trừ `all`, kể cả mặc định `all_except_gps`.** | Q-P01-08 đã chốt ("xóa khi export mặc định (P12)"), Hiến chương 1.4, Luật BVDLCN. Legal kiểm lại ở T-P12-16. |
| **Q-P12-10** (Key `export.meta.copyright`) | **Giữ key làm control chính sách metadata ở 1.0**; không đổi key F05. Ô nhập chuỗi bản quyền (v1) sẽ tách key bằng CHG riêng. | Phương án thận trọng: key đã có trong `locales/{vi,en}.json` với nhãn "Metadata" và tooltip đúng nghĩa; SPEC-F05 đã Approved. |
| **Q-P12-11** (Ranh giới P12/U08) | **P12**: lõi job xuất, hộp thoại, encoder, metadata/ICC, tên tệp, ghi nguyên tử. **U08**: hàng đợi bền, pause/resume, tiếp tục sau crash, batch/sync. | DEC-050, DEC-110. `04_SPEC_MAP` đồng bộ đợt sau. |

## 2. Đồng bộ với mã đã merge & spec đã Approved

- **Đường dẫn mã:** không có crate `literaw-pipeline` trong cây đã merge → N19 chuyển sang `crates/literaw-core/src/nodes/output_sharpen.rs` + `crates/literaw-gpu/shaders/output/sharpen.wgsl` (cùng mẫu P09 `nodes/sharpen.rs`, `shaders/detail/`); `RowSink`/`TileExporter` tham chiếu theo tên hợp đồng SPEC-P11 (crate do P11 chốt khi Approved). Command `exp_*` đặt trong `crates/literaw-app/src/ipc/commands.rs` (DEC-162) thay cho `crates/literaw-app/src/commands/exp.rs`.
- **Mã lỗi & message key (DEC-154):** §6 thay `common.error.{disk_full,write_permission,export_failed,raw_decode}` (key cũ/không tồn tại) bằng `common.error.{export_disk,permission,invalid_arg,preset_invalid,cancelled,decode_corrupt,decode_unsupported_camera,oom,gpu_device_lost,unknown}` — đều có trong `error-codes.json` (F04) và `locales/vi.json`. REQ-P12-01 ghi rõ wire `E_INVALID_ARG` với `params:{path, reason}`.
- **Event job:** payload `job://progress|done|failed|cancelled|paused` và `JobKind::{ExportSingle,ExportBatch}` (`"export.single"`/`"export.batch"`) khớp `crates/literaw-app/src/ipc/jobs.rs`.
- **Phím tắt:** `Ctrl+Shift+E` → **`Ctrl+E`** (action `file.export`, toolKey `export.action.start` trong SPEC-U01 `shortcuts.default.json`; khớp `01_UX_PRINCIPLES_IA` và sổ tay người dùng vi/en).
- **Màu đích:** `ColorSpace::AdobeRgb` ánh xạ `TargetKind::AdobeRgbCompatible` của SPEC-P04; ICC lấy qua `icc_bytes_for` (T-P04-09).
- **`paramsSnapshot`:** ghi rõ là `DevelopParams` `params/2` của SPEC-P02 (`contracts/params.schema.json`).
- **Preset người dùng:** `%APPDATA%/LiteRAW/export-presets/` lấy qua `AppPaths`, không bị xóa khi gỡ cài (DEC-132).
- **`tasks.md`:**
  - Thay mọi `Depends` dạng `SPEC-xxx` bằng ID task có thật: T-P12-01 → `T-F01-03, T-F01-04`; T-P12-02 → `+T-F04-02, T-F04-04`; T-P12-05 → `T-P01-10, T-P01-12`; T-P12-10 → `T-P11-11, T-P11-13, T-P04-10`; T-P12-14 → `T-P12-04, T-P12-06, T-P12-08, T-U01-04, T-U01-08, T-F05-12`.
  - Bổ sung phụ thuộc thiếu: T-P12-06 `+T-F04-04`; T-P12-07 `+T-P13-05`; T-P12-08 `+T-P12-02, T-P04-09`; T-P12-09 `+T-P04-09`; T-P12-11 `+T-P12-07, T-F04-06, T-P11-13, T-P13-02`; T-P12-13 `+T-P12-01`; T-P12-15 `+T-P11-16`; T-P12-16 `+T-P12-CHG8-01`. Cập nhật dòng "Đồ thị" khớp `Depends`.
  - Bổ sung mục "Test trước" cho spike T-P12-01 (kịch bản đo) và review T-P12-16 (ma trận AC + TC-INT-EXP-005/TC-GOLD-EXP-004); T-P12-CHG8-01 thêm TC-INT-EXP-011. T-P12-16 đổi `model=human` → `model=opus · agent=reviewer` (Legal/Image Scientist ký tay).
  - Sửa `spike/p12-encoders/**` → `spikes/p12-encoders/**` (thư mục spike thật của repo); `Files` thêm `crates/literaw-app/src/ipc/commands.rs` cho T-P12-12/14 và `crates/literaw-app/tests/export_estimate.rs` (TC-INT-EXP-009).
  - Front matter `tasks.md` → `status: Active` (speclint chỉ cho `Draft|Active|Done`); toàn bộ 17 task giữ `Trạng thái: Todo`.

## 3. Rủi ro còn lại & hạng mục theo dõi

1. **Không thêm `job://prompt` (lệch một phần chữ DEC-049):** xung đột/hết đĩa dùng `job://paused` + `exp_pending_prompt`; UI phải gọi command sau khi nhận event. Nếu UX cần đẩy dữ liệu qua event → CHG cộng thêm vào SPEC-F04.
2. **DLL libjpeg-turbo dùng chung (DEC-051):** chưa xác minh crate `turbojpeg` liên kết được với cùng bản ghim mà LibRaw route B dùng; spike T-P12-01 có thể buộc mở CHG.
3. **AVIF giới hạn sRGB/P3:** người dùng in ấn không xuất được AVIF AdobeRGB ở 1.0 (chấp nhận được vì AVIF là Should, tắt mặc định).
4. **Phụ thuộc SPEC-P11 còn Draft:** vị trí crate của `RowSink`/`TileExporter` và các task T-P11-11/13/16 có thể đổi khi P11 Approved; T-P12-10/11/15 phải theo bản P11 đã duyệt.
5. **Đồng bộ tài liệu:** `02_IMAGE_PIPELINE` §3, `04_SPEC_MAP`, `05_API_CONTRACTS` §10 (command mới) và DEC cho Q-P12-03/Q-P12-10 thuộc đợt đồng bộ sau.
