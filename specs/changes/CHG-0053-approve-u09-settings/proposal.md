---
id: CHG-0053
title: Duyệt SPEC-U09-settings-gpu-cache-shortcuts (đóng câu hỏi mở, đồng bộ hợp đồng, Draft→Approved)
spec: SPEC-U09-settings-gpu-cache-shortcuts
status: Approved
owner: Tech Lead
---
# CHG-0053 — Duyệt SPEC-U09-settings-gpu-cache-shortcuts (Gate S1/S2)

> Thực hiện theo ủy quyền duyệt của chủ dự án (tiền lệ `8dd2b61` / `CHG-0001`, `CHG-0033`). Đóng bốn câu hỏi còn mở (Q-U09-02, -04, -06, -08); Q-U09-01, -03, -05, -07 đã đóng ở CHG-009. `spec.md`, `plan.md` lên v0.2 `Approved`, `tasks.md` `Active`. Phạm vi: hoàn tất v1, không thêm tính năng. Không sửa spec `Approved` nào, không sửa `specs/README.md` hay `06_CONSISTENCY_DECISIONS.md` (đợt sync sau).

## 1. Quyết định đóng câu hỏi mở

| Câu hỏi | Quyết định | Căn cứ |
|---|---|---|
| **Q-U09-02** (backend) | DX12 mặc định và là backend duy nhất chịu ngân sách §5. Vulkan chỉ hiện ở chế độ `advanced`, nhãn "thử nghiệm". WARP là một dòng adapter. | DEC-112; FR-176 yêu cầu Vulkan. F02 chỉ đo DX12, **chưa có số đo Vulkan trên Windows** ⇒ T-U09-13 đo; không đạt thì mở CHG ẩn Vulkan. |
| **Q-U09-04** (phím tắt) | Phím dành riêng theo `reserved.ts` của U01. Nhãn UI trung tính "Kiểu trình RAW phổ biến" / "Common RAW editor style"; `lightroom` chỉ là id nội bộ. Ghi đè của người dùng thắng; hành động mới trùng phím không nhận phím và có ghi chú. | DEC-113, Hiến chương 9.3, REQ-U01-28. Chọn phương án thận trọng vì **chưa có ý kiến Legal**. |
| **Q-U09-06** (thư mục log) | Không cho đổi ở 1.0: `paths.logs_dir` chỉ đọc, `paths_move` không có `logs`. | Q-F06-08 của SPEC-F06 (Approved) thắng đề xuất cũ của U09. |
| **Q-U09-08** (nền vùng ảnh) | Giữ 3 mức `dark`/`gray18`/`light`. | Khớp schema v2 ở 06_DATA_MODEL §7. |

**Hoãn sau 1.0:** đổi thư mục log; thanh trượt độ sáng nền; di chuyển `luts/` và `export-presets/`; phím "xuất như lần trước" (chưa có hành động).

## 2. Đồng bộ với mã đã merge và spec Approved

- **Bộ phím `lightroom`:** nhiều `actionId` không có trong `shortcuts.default.json` của U01 nên không có tác dụng (vd `batch.sync`, `export.open_dialog`, `library.flag_none`). Hợp đồng v0.2 chỉ còn 4 hành động có phím khác mặc định: `shell.module_library`, `shell.module_edit`, `batch.autosync.toggle`, `file.export`. **Sửa kèm mã:** `LIGHTROOM_PRESET` trong `ui/src/lib/shell/registry/shortcuts.ts`, vì `shortcutOverrides.test.ts` so khớp nó với hợp đồng.
- **Id adapter:** `<vendor>:<device>:<n>` thay cho dạng chứa LUID, vì LUID đổi sau mỗi lần khởi động Windows.
- **Khôi phục GPU:** `gpu.pending_switch` thêm `failed_starts` và được giữ tới khi một lần khởi động sau đó chạy đủ 60 s; hai lần khởi động hỏng thì về `auto`/DX12. Độc lập với safe mode F06 (ngưỡng khác). Bỏ `job://paused{reason:'gpu_switch'}` vì F04 không có lý do này.
- **IPC:** DTO mới camelCase; dung lượng tính bằng MiB `u32` vì cấm số 64-bit (DEC-162); `AdapterInfo` đổi thành `GpuAdapter`; lỗi dùng `E_INVALID_ARG{path}` và `E_INVALID_STATE`; `gpu.*` và các thư mục chỉ đổi qua `gpu_select`/`paths_move`.
- **Schema:** thêm khối `sidecar.history_persist` (REQ-P13-20) và `privacy.air_gapped` (REQ-M02-09). Tệp có `schema_version` mới hơn thì chạy default, không ghi đè.
- **`paths_move`:** đích phải rỗng; `index.db` được checkpoint, đóng và băm toàn bộ; chỉ xóa đúng các tệp đã chép.
- **Vị trí mã:** command ở `crates/literaw-app/src/ipc/` (không có `src/commands/`).
- **i18n:** tách nhãn lựa chọn khỏi tool-leaf; ba chuỗi chưa dùng `common.settings.{theme,gpu,cache}` được thay ở T-U09-04/-14/-15; hai anchor guide mới do T-U09-12 thêm.
- **`tasks.md`:** 16 task `Todo`, đủ Depends (id có thật), Files, Routing, Test trước. Thêm T-U09-14 (chọn GPU, mục AI), T-U09-15 (bộ nhớ đệm và lưu trữ), T-U09-16 (nối cài đặt vào chỗ đang dùng hằng số).

## 3. Rủi ro còn lại

1. **Đổi GPU nóng chưa được đo:** ≤ 5 s và độ ổn định trên máy 2 GPU là mục tiêu. T-U09-07 chờ T-P11-14; không đạt thì mở CHG chuyển sang "áp dụng khi khởi động lại".
2. **`ai.adapter`:** `ai_list_adapters` của M02 (Approved, đã merge) trả `luidHash`, không ổn định qua lần khởi động Windows. Cần CHG cho M02 trước khi đăng ký mục AI ở T-U09-14.
3. **Self-test GPU:** `app_gpu_selftest` thuộc SPEC-U07 còn `Draft`. Chỉ T-U09-13 chờ U07; phần UI này ẩn cho tới khi có.
4. **Đợt sync tài liệu:** 06_DATA_MODEL §7 (`sidecar`, `failed_starts`, dạng id adapter), 05_API_CONTRACTS §3, ghi chú `actionId` lệch trong `verification.md` của U01, `06_CONSISTENCY_DECISIONS.md`, `specs/README.md`.
