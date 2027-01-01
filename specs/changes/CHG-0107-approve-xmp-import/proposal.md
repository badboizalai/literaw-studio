---
id: CHG-0107
title: "Duyệt SPEC-L02-xmp-import (đóng câu hỏi mở Q1..Q9, đồng bộ hợp đồng, Draft→Approved)"
spec: SPEC-L02-xmp-import
status: Approved
owner: Tech Lead
---
# CHG-0107 — Duyệt SPEC-L02-xmp-import (Gate S1/S2)

> Thực hiện theo ủy quyền duyệt của chủ dự án (tiền lệ `8dd2b61` / `CHG-0001`, `CHG-0051`, `CHG-0099`, `CHG-0100`). Phạm vi do chủ dự án chốt: hoàn thành v1 trước, không thêm tính năng; phần không cần cho v1 đánh dấu hoãn. `spec.md` và `plan.md` v0.2 chuyển `Approved`, `tasks.md` chuyển `Active` (mọi task `Todo`), `verification.md` giữ `Draft`. Không sửa spec `Approved` nào, không sửa `specs/README.md` hay `06_CONSISTENCY_DECISIONS.md` (đợt đồng bộ sau).

## 1. Quyết định đóng câu hỏi mở

| Câu hỏi | Quyết định | Căn cứ |
|---|---|---|
| **Q1** (`crs:ProcessVersion` PV2012) | Không lọc bằng ngưỡng số `ProcessVersion < 11.0` (PV2012 thực tế có `"6.7"`, `"10.0"`, `"11.0"`, `"15.4"`…); nhận diện họ PV cũ khi có trường không hậu tố `2012` (`Exposure`, `Contrast`, `Brightness`, `FillLight`, `HighlightRecovery`, `Clarity`, `ToneCurve`, `ToneCurveName`) mà thiếu trường `*2012` tương ứng; lưu nguyên văn `ProcessVersion` vào báo cáo và xác minh bằng REA-01. | Đề xuất của spec; tránh loại nhầm preset PV2012 có chuỗi `"6.7"`/`"10.0"`. |
| **Q2** (`Sharpness` 100/150 vs 1:1) | Ánh xạ **1:1** (`id`, kẹp `[0, 150]`, loại `approx`). | Khớp `SPEC-P02` `params.schema.json` (`/sharpen/amount`: `0..150`, `default: 40`). Đồng bộ `06_DATA_MODEL_FORMATS.md` §4 ở T-L02-10. |
| **Q3** (`TC-UNIT-PRESET-012` vs `GrainSize`/`LensProfileEnable`) | Giữ ánh xạ `GrainSize → effects.grain.size` và `LensProfileEnable → lens.enable` (`optics` opt-in); `TC-UNIT-PRESET-012` kiểm các trường thực sự `unsupported` (`CameraProfile`, `Look`/`Table_*`, `RedHue`, `LensManualDistortionAmount`, `MaskGroupBasedCorrections`). | Khớp `params.schema.json` và `literaw-preset::rules`. Đồng bộ `02_UNIT_TEST_PLAN.md` ở T-L02-10. |
| **Q4** (`Tint` LR vs `wb.tint`) | Dùng bảng `tint_table` nội suy tuyến tính từng đoạn đối xứng lẻ (`Transform::PiecewiseLinear`) dữ liệu hóa trong `xmp_map.toml`, kẹp `±150`, khởi tạo đồng nhất `[ƯỚC LƯỢNG]` và hiệu chỉnh bằng đo hộp đen REA-02 trên ColorChecker trong verification. | Khớp Q-P05-05 đã chốt của `SPEC-P05` (`Duv = −tint/3000`); cập nhật bằng dữ liệu không sửa mã. |
| **Q5** (Nhập mask cục bộ) | **Hoãn sau v1**; giữ các trường mask (`MaskGroupBasedCorrections`, `Gradient*`, `CircularGradient*`, `Paint*`) trong `unsupported` (`mask_later`). | Phạm vi v1 của chủ dự án. |
| **Q6** (Golden LR / BLK-005) | Giữ `REQ-L02-17` / `TC-GOLD-XMP-001` có điều kiện bắt buộc **Legal duyệt bằng văn bản (BLK-005)**; không commit bản render Lightroom vào repo; vắng duyệt thì test `skipped(license)` và không chặn phát hành v1 (cổng v1 là coverage ≥ 90 % trên XMP-SET tự tạo; nếu Legal không cho phép đối chiếu tự động thì dùng đánh giá thị giác nội bộ). | Hiến chương Điều 9, DEC-094, BLK-005. |
| **Q7** (`IMP-IO-009` ΔE ≤ 6 vs `NFR-036` ΔE ≤ 3) | Chọn **ΔE00 trung bình ≤ 3** theo `NFR-036` và `DEC-094` (trên preset có `unsupported = ∅`, có điều kiện BLK-005); số liệu theo nhóm slider dùng để chẩn đoán. | DEC-094 đã chốt; đồng bộ `IMP-IO-009` ở đợt sync tài liệu. |
| **Q8** (`ConvertToGrayscale` và `GrayMixer*`) | Không mở CHG thêm `look.bw`/trộn kênh B&W vào P02 trong v1; giữ `ConvertToGrayscale = True → saturation = −100` (`approx`, `grayscale_desat`) và giữ `GrayMixer*` trong `unsupported` (hoãn sau v1). | `params.schema.json` không có `look.bw`; phạm vi v1 không thêm tính năng. |
| **Q9** (`PostCropVignetteStyle` và `PostCropVignetteHighlightContrast`) | `PostCropVignetteHighlightContrast → effects.vignette.highlights` (`approx`, `id`, đã có trong P02 qua CHG-0097); `effects.vignette.style` không có ở v1 (`SPEC-L03` dùng tối góc kiểu exposure cố định, hoãn kiểu Paint Overlay theo CHG-0096), nên `PostCropVignetteStyle` không ghi path đích và đi vào `approximated` với ghi chú `vignette_style_fixed`. | Khớp `SPEC-L03` Approved, CHG-0096, CHG-0097 và `params.schema.json`. |

## 2. Đồng bộ với mã đã merge và spec Approved

- **Vị trí mã & bài kiểm thử:** chuyển từ `crates/literaw-io/src/preset/xmp/` sang **`crates/literaw-preset/src/xmp/`** (khớp CHG-0051 và đồ thị crate `tools/check-crate-graph.sh` vì `literaw-io` không phụ thuộc `literaw-core`); lệnh IPC đặt ở `crates/literaw-app/src/preset/xmp_commands.rs` (không có `src-tauri/`); golden ở `crates/literaw-testkit/tests/xmp_golden.rs` (không có `crates/literaw-golden`); E2E ở `ui/e2e/preset/`.
- **Tương thích `PresetFile` / `Provenance` / `WbOverlay` (SPEC-L01):** `Provenance` có `#[serde(deny_unknown_fields)]` và chỉ nhận `source: ImportXmp` cùng các trường có sẵn — chuyển `xmp_file_name`, `xmp_copyright`, `xmp_uuid`, `xmp_unknown`, `xmp_accuracy`, `xmp_unsupported_count` sang `PresetFile.extra`. Mọi lá số nguyên của `DevelopParams` phải xuất JSON integer để vượt `load_preset`. `WbOverlay::Relative` yêu cầu đủ cả `temp_mired_delta` và `tint_delta` (trường thiếu điền `0`, không đặt đồng thời với WB tuyệt đối). `PresetFile.groups` không được rỗng: tệp có `crs:*` nhưng 0 path map hợp lệ trả đầy đủ `ImportReport` với trạng thái `no_mapped_settings` và không ghi tệp rỗng. `crs:Group` chuẩn hóa theo `PresetLibrary::validate_folder`. `crs:Description` cắt ≤ 80 ký tự dạng `PresetName::Text`.
- **Chuẩn hóa curve & parametric splits (SPEC-P06 §7, SPEC-P02):** `points255` theo đúng `SPEC-P06` §7 (chia 255, làm tròn `1e-4`, trùng `x` sau làm tròn giữ điểm sau thay vì lấy trung bình, `> 16` điểm lấy mẫu lại 16 điểm đều theo REQ-P06-11). `Parametric*Split` điền phần thiếu từ mặc định P02 `[0.25, 0.5, 0.75]` và kẹp theo `prefixItems`.
- **IPC & Job (SPEC-L01, SPEC-F04):** không đổi chữ ký `preset_import_file` hay `preset_export` của SPEC-L01; thêm lệnh cộng thêm `preset_import_xmp`, `preset_import_xmp_batch`, `preset_import_xmp_batch_result` (chỉ tăng minor `apiVersion`, `camelCase`, không `u64`/`Result` trong struct specta). `job://done.summary` chỉ mang `BatchImportDoneSummary` gọn ≤ 16 KB (REQ-F04-08); báo cáo từng tệp lấy qua `preset_import_xmp_batch_result`. Dùng `DuplicatePolicy::Ask/Replace/KeepBoth/Skip` theo mẫu xác nhận của `preset_import_pack`. `JobKind::PresetImportXmp` (`"preset.import_xmp"`) cần một CHG cộng thêm nhỏ vào `SPEC-F04` (`REQ-F04-21`) trước T-L02-05.
- **i18n & Guide (SPEC-F05):** `locale.schema.json` chỉ cho phép `preset.*` chứa tool-leaf 4 trường độ sâu 3 và `common.*` độ sâu ≤ 4 đoạn — chuyển toàn bộ chuỗi đơn báo cáo/nhóm/ghi chú/lỗi sang `common.xmp_import.{report,field,note,error}.*`, thêm tool-leaf `preset.import.badge_xmp` (dùng lại `preset.import.xmp` có sẵn), cập nhật mục guide có sẵn `09-preset-va-ngu-canh#nhap-xmp-lut` ở cả `vi` và `en`. Tải `ImportReportDialog` bằng `import()` động để giữ ngân sách initial shell JS.
- **Kiểu dữ liệu `Transform`:** thêm biến thể `Transform::PiecewiseLinear { points }` để `tint_table` thực sự dữ liệu hóa trong `xmp_map.toml`; bỏ cờ `requires_target` vì mọi `target` v1 đều đã có mặt trong `params.schema.json` (hoặc là WB tương đối L01).

## 3. Phần hoãn sau v1

- **FR-121 / REQ-L02-22 / AC-L02-11 / T-L02-09 (Xuất `.xmp`, cờ `xmp-export`):** ưu tiên Could (`C`), không cần để hoàn thành v1 (v1 cần nhập `.xmp` `FR-120` Must/MVP); giữ nguyên ID yêu cầu, AC và task để truy vết, mở lại qua CHG sau v1.
- Nhập mask cục bộ (Q5), trộn kênh B&W `GrayMixer*` (Q8), kiểu tối góc Paint Overlay (Q9).

## 4. Rủi ro còn mở cho triển khai và kiểm chứng

1. **BLK-005 (Legal):** chưa có xác nhận bằng văn bản về dùng bản xuất Lightroom tự render làm golden `TC-GOLD-XMP-001`; nếu không được duyệt, NFR-036 chuyển sang đánh giá thị giác nội bộ và không chặn v1.
2. **Hiệu chỉnh REA-02:** các hệ số `tint_table` (đồng nhất), `IncrementalTemperature` (`−3·v`) và `GrainFrequency` (`100 − v`) đang ở mức `[ƯỚC LƯỢNG]`, cần đo hộp đen trước khi chốt verification để giảm sai lệch so với LR (RISK-006).
3. **CHG phụ thuộc `SPEC-F04`:** T-L02-05 bị chặn cho tới khi CHG cộng thêm `JobKind::PresetImportXmp` vào `SPEC-F04` (`REQ-F04-21`) được duyệt.
4. **Đợt đồng bộ tài liệu sau:** `specs/README.md`, `06_CONSISTENCY_DECISIONS.md`, `06_DATA_MODEL_FORMATS.md` §4, `02_UNIT_TEST_PLAN.md` (`TC-UNIT-PRESET-012`) và `04_IMPLEMENTATION_PLAN.md` (`IMP-IO-009`).
