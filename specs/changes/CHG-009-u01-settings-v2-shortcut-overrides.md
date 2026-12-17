---
id: CHG-009
title: `settings.json` schema v2 (U09 sở hữu tệp, `x-owner` theo khối, migrate v1→v2) + `ShortcutRegistry.applyOverrides` + command/cache/GPU mới
spec: SPEC-U09
status: Review            # Draft|Review|Approved|Merged|Rejected
owner: Tech Lead (A/R) · Frontend/UX Engineer (R) · UX Lead (C) · AI/Retouch Engineer (C) · PM (C) · Legal (C)
---
# CHG-009 — Cài đặt v2, ghi đè phím tắt, hợp đồng GPU/cache/đường dẫn

> Nguồn quyết định: DEC-111 (sở hữu `settings.json`, schema v2, migrate), DEC-112 (GPU/backend, `ai.adapter = follow_pipeline`), DEC-113 (`shortcuts.overrides`, phím dành riêng), DEC-114 (hai giới hạn cache, di chuyển dữ liệu); liên quan DEC-010 (tooltip 400 ms), DEC-019 (không gian làm việc cố định), DEC-042 (cache 2 GB), DEC-030 (`job://*`). Câu hỏi gốc: Q-U09-01, -03, -05, -06, -07 (+ Q-U09-02, -04, -08 là quyết định, xem cuối). Spec đích: SPEC-U01, SPEC-F05, SPEC-M02, SPEC-P11, SPEC-U02, SPEC-P04, SPEC-F06, SPEC-D01 (ghi chú). Tài liệu đích: `docs/04-architecture/06_DATA_MODEL_FORMATS.md` §7; `docs/07-engineering/05_API_CONTRACTS.md` §2, §3, §10; `docs/04-architecture/03_COLOR_SCIENCE.md` (tham chiếu `work_space`). Liên quan CHG-008 (khối `batch`).

## Vì sao
- `06_DATA_MODEL` §7 và các spec định nghĩa `settings.json` mâu thuẫn: tooltip 450 ms (06 §7) vs 400 ms (F05, DEC-010); `color.work_space` (06 §7, 03_COLOR_SCIENCE) vs cố định linear Rec.2020 (DEC-019); `paths.cache_max_gb` (06 §7) vs `cache.ai_max_mb` (M02) vs "một giới hạn" (U02 Q-U02-01, NFR-020); `performance.ai_provider` (M02) vs adapter AI theo pipeline (DEC-112).
- Không spec nào sở hữu tệp ⇒ trường mới thêm rải rác, không có nơi migrate/validate. U09 nhận sở hữu (DEC-111) với `x-owner` theo khối.
- Tùy chỉnh phím (FR-179) cần lớp ghi đè trên `shortcuts.default.json`; `ShortcutRegistry` U01 hiện chỉ đăng ký tĩnh.
- 05_API §3 thiếu command GPU/cache/đường dẫn, `app_clear_cache` đồng bộ (treo UI khi cache lớn).

## Ảnh hưởng

### A. `06_DATA_MODEL_FORMATS.md` §7 (Q-U09-01, DEC-111)
- Thay khối JSON mẫu bằng schema v2 (`SPEC-U09/contracts/settings.schema.json`; nguồn sự thật Rust `settings_types.rs` + `schemars`, DEC-012) với chủ sở hữu từng khối:

| Khối | `x-owner` | Ghi chú v2 |
|---|---|---|
| `locale` | F05 | |
| `theme`, `ui` | U01 | `ui.canvas_bg` do U09 thêm |
| `tooltip` | F05 | `enabled` → `mode: on\|shift\|off`; `delay_ms` mặc định 400 |
| `gpu` | U09 | mới: `adapter`, `backend` (dx12\|vulkan\|warp), `pending_switch` |
| `performance` | P11 | `preview_quality`, `threads`, `max_sessions`; **bỏ** `gpu_adapter`, `ai_provider` |
| `ai` | M02 | `provider`, `adapter` (mặc định `follow_pipeline`), `force_fp32` |
| `cache` | U09 | mới: `thumbs_max_gb` 1–50 (2), `ai_max_mb` 512–20480 (2048) |
| `paths` | U09 | `export_default`, `cache_dir`, `models_dir`, `presets_dir`, `logs_dir`, `sidecar_fallback`; **bỏ** `cache_max_gb` |
| `color` | P04 | **bỏ** `work_space` |
| `export`, `privacy`, `updates`, `logging`, `retouch`, `context`, `batch` | P12, D06, D03, F06, R06, L04, U08 | |
| `shortcuts` | U09 | `preset` (literaw\|lightroom), `overrides{actionId: keys[]}` |

- Quy tắc: trường lỗi/ngoài khoảng → default **riêng trường** + log `warn` path (không giá trị chứa đường dẫn); tệp hỏng → `.corrupt-<ts>` + default; ghi nguyên tử (tạm + fsync + rename); áp ngay, không nút Lưu; license vẫn ở `license.lic`.
- **Migration v1→v2 (REQ-U09-02):** bỏ `color.work_space`; `tooltip.enabled` true/false → `tooltip.mode` on/off; `paths.cache_max_gb` → `cache.thumbs_max_gb`; `performance.gpu_adapter` → `gpu.adapter`; `performance.ai_provider` → `ai.provider`; `tooltip.delay_ms` 450 → 400 chỉ khi bằng đúng giá trị mặc định cũ (người dùng chưa đổi); giữ `settings.v1.bak`; ghi v2 một lần; `LoadReport{migrated_from, reset_fields, corrupt_backup}`.

### B. `05_API_CONTRACTS.md` (Q-U09-07, DEC-111/112/114)
- **§3:** 
  - `settings_get` Return `Settings` → `{settings, report?: LoadReport}` (**breaking cho client viết theo 06 §7**; `report` chỉ lần đầu sau khởi động) — hoặc giữ `Settings` và thêm `settings_load_report`: *Tech Lead chọn* (đề xuất giữ `Settings` để không đổi chữ ký; U09 ipc-settings.md sửa theo).
  - `settings_set` lỗi `E_INVALID_ARG` kèm `pointer`; `settings://changed` payload `{paths[]}` (JSON Pointer).
  - Thêm `settings_reset{section}`, `gpu_list_adapters`, `gpu_select{adapterId, backend}` → `{jobId}` (`kind:'gpu.switch'`), `cache_stats` → `CacheStat[]`, `paths_move{dir, dest, mode}` → `{jobId}` (`kind:'paths.move'`).
  - `app_clear_cache{kind:'thumbs'|'ai'|'temp'|'all'}` → `{jobId}` (job `cache.clear`, summary `{freedBytes}`); thay Return `{freedBytes}` đồng bộ.
- **§10 events:** `job://*.kind` thêm `gpu.switch`, `cache.scan`, `cache.clear`, `paths.move` (cộng dồn kind của CHG-008). `dev://degraded{reason:'gpu_switch'}` (giá trị mới). Không tạo namespace `gpu://`.
- **§2:** thêm `E_TIMEOUT` (`error.timeout`) cho `gpu_select`; `E_GPU_UNAVAILABLE`/`E_GPU_DEVICE_LOST`/`E_EXPORT_DISK`/`E_PERMISSION` dùng lại.
- **§15:** `apiVersion` minor; `app_clear_cache` đổi kiểu trả về là thay đổi chữ ký ⇒ ghi vào bảng thay đổi hợp đồng.

### C. SPEC-U01 — `ShortcutRegistry.applyOverrides` (DEC-113)
- **`contracts/shell_types.ts`:** thêm `applyOverrides(preset: 'literaw'|'lightroom', overrides: Record<ActionId, KeyCode[]>): ApplyReport` và `listActions(): ShortcutAction[]`, `resetAction(actionId)`, `onChange(cb)`; `ShortcutAction.keys` = (nền: `shortcuts.default.json` ⊕ bộ preset) ⊕ ghi đè; `[]` = gỡ phím.
- **REQ-U01-10 (sửa):** kiểm tra xung đột SHALL chạy trên bảng **sau ghi đè**; `applyOverrides` SHALL từ chối cặp xung đột chưa giải quyết (trả `ApplyReport.conflicts`) và bỏ hành động không tồn tại.
- **REQ-U01-11 (mở rộng):** ghi phím SHALL bỏ qua sự kiện khi IME đang soạn (Telex/VNI).
- **Phím dành riêng** (U01 sở hữu danh sách; U09 dùng để từ chối): `Esc`, `F1`, `F6`, `Shift+F6`, `Alt+F4`, `Ctrl+Alt+Delete`, phím có `Win`, `Ctrl+,`, và tổ hợp chỉ có phím bổ trợ.
- **Hành động mới ở UI:** `settings.open` (`Ctrl+,`, 01_UX §6 — thêm), bảng tra `?`/`Ctrl+/` đọc bảng sau ghi đè (REQ-U09-20).
- **Phím mới xung đột với ghi đè người dùng (Q-U09-04):** hành động mới không được gán phím và có thông báo; ghi đè người dùng thắng.
- **`settings.ui` vẫn do U01 sở hữu** (`ui-state.schema.json`); REQ-U01-16 đọc `settings.theme`/`settings.ui.font_scale` giữ nguyên; U09 chỉ thêm `ui.canvas_bg`.

### D. Spec khác định nghĩa settings
- **SPEC-F05 (dòng 129, Q-F05-04):** `tooltip.enabled` → `tooltip.mode`; `delay_ms` mặc định 400; đóng Q-F05-04 khi Approved (06 §7 đã sửa ở mục A). REQ-F05-02/-22: `settings.locale` giữ nguyên.
- **SPEC-M02 (dòng 151, REQ-M02-20, -22; Q-U09-03):** `performance.ai_provider` → `ai.provider`; `performance.ai_adapter_luid?` → `ai.adapter` (`follow_pipeline` mặc định, hoặc id ổn định); `performance.ai_force_fp32` → `ai.force_fp32`; `cache.ai_max_mb` do U09 sở hữu (REQ-M02-20 giữ LRU 2 GB, đọc từ `cache.ai_max_mb`, khoảng 512–20480); chủ cache vẫn dọn LRU ≤ 90 %. REQ-M02-22 sửa tên trường. `privacy.air_gapped` thuộc D06.
- **SPEC-P11 (REQ-P11-12, -13):** `performance.{preview_quality, threads, max_sessions}` do P11 sở hữu theo khối, đổi nóng qua `settings://changed` (đã có); bỏ tham chiếu `performance.gpu_adapter`; `GpuContext` tái khởi tạo trên `gpu.switch` (REQ-U09-10) — P11 cung cấp, tái dùng đường device-lost.
- **SPEC-U02 (REQ-U02-09, Q-U02-01):** giới hạn cache thumbnail đọc `cache.thumbs_max_gb` (1–50, mặc định 2); đóng Q-U02-01 (khoảng 1–50 GB thỏa NFR-020 "≤ 5 GB, đặt được 1–50 GB" theo từng loại cache — **PM xác nhận** Q-U09-05); `lib_cache_info` giữ.
- **SPEC-P04 / `03_COLOR_SCIENCE.md` (dòng 24):** bỏ chữ "cấu hình ẩn `work_space`" khỏi Alternative Linear Rec.2020 hoặc ghi "không cấu hình ở 1.0 (DEC-019)".
- **SPEC-F06 (REQ-F06-01, Q-U09-06):** thư mục log đọc từ `paths.logs_dir` (mặc định `%LOCALAPPDATA%\LiteRAW\logs`); che đường dẫn (REQ-F06-03) và gói chẩn đoán dùng đường dẫn thực tế; **cần Tech Lead xác nhận** thay đổi nóng hay áp lần khởi động sau.
- **SPEC-D01 (REQ-D01-12):** gỡ cài đặt giữ `settings.json`; thêm `settings.v1.bak`, `settings.json.corrupt-*` vào nhóm "giữ" (ghi chú, không đổi hành vi); `%LOCALAPPDATA%\LiteRAW\{queue,faces}` theo CHG-008 do người dùng chọn xóa.
- **SPEC-U07 (REQ-U07-11):** kết quả self-test GPU hiển thị lại ở Cài đặt (đọc, không đổi).
- **TC:** thêm `docs/08-qa` TC-UNIT-SET-001…008, TC-INT-SET-001…009, TC-PERF-SET-001…003, TC-E2E-SET-001…007 (theo `SPEC-U09/verification.md`); TC-UNIT-PIPE không đổi; TC-UNIT-I18N cho `tooltip.mode`/400 ms; TC-UNIT-SHELL (U01) cho `applyOverrides` (kết hợp preset + ghi đè, xung đột, IME, phím dành riêng) và kiểm tra tĩnh AC-U01-08 chạy lại trên bảng sau ghi đè; TC-INT cho `settings.v1.bak` + kill-giữa-ghi 200 lần.

## Delta yêu cầu
### ADDED
- REQ-U01-28 (đề xuất) (Ubiquitous): `ShortcutRegistry.applyOverrides(preset, overrides)` SHALL tính bảng hiệu lực = nền (`shortcuts.default.json` ⊕ bộ preset) ⊕ ghi đè, từ chối ghi đè gây xung đột (phạm vi global↔module) hoặc dùng phím dành riêng, và phát `onChange` để bảng tra/menu cập nhật ngay.
- REQ-U01-29 (đề xuất) (State): WHILE IME đang soạn, bộ ghi phím SHALL không ghi nhận phím.
- REQ-F06-xx (đề xuất) (Ubiquitous): thư mục log SHALL lấy từ `settings.paths.logs_dir` khi có.
- REQ-M02-25 (đề xuất) (Ubiquitous): khi `ai.adapter = follow_pipeline`, `ProviderSelector` SHALL dùng adapter của pipeline và SHALL đổi theo khi `gpu.switch` hoàn tất.

### MODIFIED
- 06 §7: khối JSON v1 → v2 như bảng mục A.
- REQ-U01-10: kiểm tra xung đột trên bảng sau ghi đè.
- REQ-M02-20 / REQ-M02-22: tên trường `cache.ai_max_mb`, `ai.provider`.
- REQ-U02-09: nguồn giới hạn = `cache.thumbs_max_gb`.
- 05_API §3 `app_clear_cache`: đồng bộ → job; `kind` thêm `'temp'`.
- F05 mục dữ liệu: `tooltip.mode`, 400 ms.

### REMOVED
- `settings.color.work_space`, `settings.tooltip.enabled`, `settings.paths.cache_max_gb`, `settings.performance.gpu_adapter`, `settings.performance.ai_provider` (sau migrate).

## Migration / tương thích
- Người dùng v1: app đọc `schema_version = 1` ⇒ migrate trong bộ nhớ, ghi v2 một lần sau khi tạo `settings.v1.bak`; ghi nguyên tử nên kill giữa chừng luôn để lại v1 hoặc v2 hoàn chỉnh (AC-U09-01).
- Bản app cũ mở tệp v2 (hạ cấp): `schema_version` > hiện tại ⇒ dùng default, không ghi đè (tương tự REQ-P13-06) — ghi rõ ở D01/hướng dẫn gỡ lỗi; `.v1.bak` cho phép khôi phục tay.
- Trường lạ trong `settings.json`: giữ nguyên khi ghi (forward-compat), trừ khối có `additionalProperties:false` của U09 — chọn: **bỏ** và log `warn` (đề xuất).
- `shortcuts.overrides` tham chiếu `actionId` đã bị xóa ở bản sau: bỏ khi nạp, báo một lần.
- 1.0 chưa phát hành ⇒ thực tế chỉ ảnh hưởng bản dev/beta.

## Rủi ro & phương án lui
- **Hai chủ sở hữu một tệp:** U09 sở hữu tệp, từng khối có chủ — quy tắc: spec chủ đổi khối ⇒ sửa schema qua CHG, không trực tiếp ghi tệp ngoài `settings_set`. Kiểm bằng test schema (`x-owner` bắt buộc mọi khối).
- **`settings_get` đổi chữ ký (xem B):** chọn phương án giữ `Settings` để tránh phá FE đã viết; lui = U09 dùng `settings_load_report` riêng.
- **Hai giới hạn cache thay một (Q-U09-05):** nếu PM giữ một giới hạn tổng, quay về `cache.max_gb` (thumb + AI chia 50/50?) — ảnh hưởng REQ-U09-16, REQ-U02-09, REQ-M02-20; lui đơn giản: bỏ `cache.ai_max_mb` khỏi UI, giữ 2 GB cố định.
- **Backend Vulkan (Q-U09-02):** chưa có spike F02/ADR-005; lui: chỉ DX12 + WARP, bỏ `vulkan` khỏi enum `gpu.backend` (migration không bị ảnh hưởng).
- **`ai.adapter = follow_pipeline` (Q-U09-03):** nếu M02 không đồng ý, giữ `ai.provider` độc lập; U09 REQ-U09-13 thu hẹp.
- **Đổi thư mục log vs gói chẩn đoán (Q-U09-06):** xem F06; lui: khóa `paths.logs_dir` ở 1.0, chỉ đọc.

## Q-U09 không cần CHG (chỉ cần quyết định/duyệt)
Q-U09-02 (spike backend — Tech Lead), Q-U09-04 (đặt tên "Kiểu Lightroom" theo Hiến chương 9.3 — UX Lead + Legal; không đổi tài liệu nền trừ nhãn i18n), Q-U09-08 (độ sáng nền 3 mức hay thanh trượt — UX Lead; ảnh hưởng enum `ui.canvas_bg`). Khối `batch` và `meta.last_batch_id` thuộc CHG-008.

## Tasks
- T-U09-CHG9-01 — viết lại 06 §7 + migration v1→v2 + test fixture (Sonnet, medium).
- T-API-CHG9-01 — sửa 05_API §2/§3/§10/§15, gen lại kiểu (Sonnet, low).
- T-U01-CHG9-01 — `applyOverrides`, danh sách phím dành riêng, IME, test (Sonnet, medium).
- T-DOC-CHG9-01 — F05/M02/P11/U02/P04/F06/D01 sửa trường settings, đóng Q-F05-04/Q-U02-01 (Sonnet, low).
- Sau duyệt: SPEC-U01 → bump minor; SPEC-M02 → bump minor; SPEC-U09 gỡ Q-U09-01/-03/-05/-06/-07 và → Review.

## Duyệt
PM: ___  Tech Lead: ___  UX Lead: ___  AI/Retouch Engineer: ___
