---
id: CHG-008
title: Hàng loạt & hàng đợi (U08) — `exp_start{paramsSnapshot}`, `meta.last_batch_id`, command/event batch-queue-face, `queue.json`, `faces.db`
spec: SPEC-U08
status: Review            # Draft|Review|Approved|Merged|Rejected
owner: Tech Lead (A/R) · Core Rust (R) · Frontend/UX Engineer (C) · UX Lead (C) · AI/Retouch Engineer (C) · Legal (C)
---
# CHG-008 — Thay đổi spec/tài liệu nền do SPEC-U08

> Nguồn quyết định: DEC-105 (nhóm chép/dán), DEC-106 (đồng bộ retouch/liquify, hoàn tác lô), DEC-107 (tự đồng bộ), DEC-108 (nhóm theo người, dữ liệu sinh trắc), DEC-109 (BCubed F1), DEC-110 (hàng đợi bền). Liên quan DEC-030, DEC-049, DEC-050, DEC-085. Câu hỏi gốc: Q-U08-02, Q-U08-04, Q-U08-07, Q-U08-09 (các Q còn lại là quyết định sản phẩm, không cần CHG — xem "Q-U08 không cần CHG"). Spec đích: SPEC-P12, SPEC-P13, SPEC-U01, SPEC-U02, SPEC-M02, SPEC-F04. Tài liệu đích: `docs/07-engineering/05_API_CONTRACTS.md` §2, §10, §15; `docs/04-architecture/06_DATA_MODEL_FORMATS.md` §1, §6; `docs/05-ux/01_UX_PRINCIPLES_IA.md` §6. Gói kèm: CHG-009 (U09, sở hữu `settings.json`; khối `batch` ở đây).

## Vì sao
- `05_API_CONTRACTS` §10 chỉ có `batch_apply_params`/`batch_auto_group` thô, `exp_queue_list` trả `{jobs:[…]}` không có vị trí/ưu tiên/bản chụp, và không có sắp xếp lại/thử lại/bỏ job sau crash. U08 cần hàng đợi bền (DEC-110) và hoàn tác lô (DEC-106).
- P12 REQ-P12-02 chụp `paramsVersion` trong bộ nhớ — mất khi crash. Tiếp tục job sau crash phải xuất theo tham số **lúc xếp hàng** dù sidecar đã sửa (AC-U08-17) ⇒ cần `exp_start` nhận `paramsSnapshot`.
- Hoàn tác lô (REQ-U08-06) cần biết ảnh nào đã chỉnh tiếp sau lô ⇒ sidecar cần `meta.last_batch_id`.
- Dữ liệu sinh trắc (embedding, ảnh cắt) và `queue.json` chưa có chỗ trong `06_DATA_MODEL`; phải ghi rõ **không phải cache** (DEC-114) và **không vào sidecar** (DEC-108, NFR-049).

## Ảnh hưởng

### A. SPEC-P12 (version 0.1 → 0.2; Q-U08-07, DEC-110)
- **REQ-P12-02:** `exp_start` nhận thêm `paramsSnapshot?: Record<ImageId, ParamsJson>`; vắng ⇒ hành vi cũ (chụp `paramsVersion`). Có ⇒ dùng bản chụp, bỏ qua sidecar/session hiện tại.
- **§ Lõi job:** `kind` thêm vào tập job do U08 điều phối (`batch.sync`, `batch.autosync`, `batch.face_group`) — P12 chỉ phát `export.single|export.batch`; mục "Giao diện hàng đợi … thuộc U08" (dòng 19) giữ nguyên.
- **Hợp đồng dừng/tiếp tục:** lõi xuất SHALL hủy ảnh dở + xóa `.literaw-tmp` ≤ 2 s khi pause (REQ-P12-03 giữ nguyên) và xuất lại ảnh dở từ đầu khi resume.
- **IPC:** `exp_pause`/`exp_resume`/`exp_queue_list` do U08 sở hữu giao diện; P12 chỉ cung cấp điểm dừng. Không đổi `ExportSettings`.

### B. SPEC-P13 (sidecar; Q-U08-02, DEC-106)
- **`contracts/sidecar.schema.json` `meta`:** thêm `last_batch_id?: string` (ULID/UUID, tuỳ chọn). Không đổi `schema_version` (trường tuỳ chọn, loader cũ giữ nguyên theo REQ-P13-04).
- **History entry:** thêm `batch_id?: string` tuỳ chọn (cùng giá trị `meta.last_batch_id` lúc ghi) và `label_key = common.history.paste_settings`. *Cần Tech Lead xác nhận có cần ở entry hay chỉ ở `meta`* — đề xuất cả hai để hoàn tác lô không phải quét History.
- **`SidecarStore`:** thêm `apply_batch_patch(patch, batch_id)` — ghi params + `meta.last_batch_id` + 1 entry History trong **một** lần ghi nguyên tử (REQ-P13-09); không đi qua `update_meta` (không tạo History).
- **Không** thêm embedding/nhãn nhóm người vào sidecar (REQ-U08-14/15).

### C. `docs/07-engineering/05_API_CONTRACTS.md` (Q-U08-07)
- **§10 Export & Batch:** thay `batch_apply_params`, `batch_auto_group` bằng bộ command trong `SPEC-U08/contracts/ipc-batch.md`:
  - chép/dán/đồng bộ: `batch_copy`, `batch_paste`, `batch_sync`, `batch_undo`, `batch_auto_sync_set`, `batch_auto_sync_get`;
  - nhóm người (sau cờ `batch-face-group`): `face_consent_get/set`, `face_group_run`, `face_group_list`, `face_group_edit`, `face_crop_get` (kênh nhị phân §13), `face_data_delete`;
  - hàng đợi: `exp_queue_list` (trả `JobQueueState`), `exp_pause`/`exp_resume` (khai báo `{jobId}`), `exp_queue_reorder`, `exp_queue_retry_failed`, `exp_queue_discard`; `exp_start` thêm `paramsSnapshot?`.
- **Events §10:** `job://progress.kind` ∈ `export.single|export.batch|batch.sync|batch.autosync|batch.face_group|scan|ai` (thay `export|batch`); thêm `job://paused{jobId, reason:'user'|'disk'|'permission'|'conflict'}` (DEC-049) và `job://queue-changed` (payload `JobQueueState`).
- **§2 mã lỗi:** thêm `E_CONSENT_REQUIRED` (`error.consent_required`), `E_INVALID_STATE` (`error.invalid_state`). (`E_TIMEOUT` thuộc CHG-009.) Key i18n theo quy ước `error.*` của bảng hiện có (spec U08 dùng tiền tố `common.error.*` — chuẩn hóa một kiểu).
- **§15:** tăng `apiVersion` minor; `batch_apply_params`/`batch_auto_group` chưa phát hành ⇒ xóa thẳng, không cần cầu nối.

### D. `docs/04-architecture/06_DATA_MODEL_FORMATS.md`
- **§1 (sidecar):** ghi `meta.last_batch_id`; ghi chú "không chứa embedding/nhãn nhóm người".
- **§6 (SQLite cache & index) hoặc mục mới §6.2–§6.3 "Kho cục bộ không phải cache":**
  - `%LOCALAPPDATA%\LiteRAW\queue\queue.json` — `JobQueue` bền, schema `SPEC-U08/contracts/queue.schema.json`, ghi nguyên tử, chỉ `imageId` + đường dẫn đích người dùng chọn + bản chụp tham số; **không** embedding/ảnh; không bị "Xóa cache".
  - `%LOCALAPPDATA%\LiteRAW\faces\faces.db` — SQLite, nội dung mã hóa DPAPI (phạm vi người dùng Windows); embedding, ảnh cắt, nhãn nhóm, đồng ý theo thư mục; không sidecar/preset/xuất/log/mạng; không bị dọn LRU, không tính vào giới hạn cache (DEC-114).
- **§7:** thêm khối `batch` (`copy_groups_last`, `face_group_enabled`, `queue_max_concurrent_exports = 1`) — nội dung §7 do CHG-009 viết lại; CHG này chỉ cung cấp khối.

### E. Spec khác
- **SPEC-F04:** khung job — thêm `kind` mới, trạng thái `queued/paused`, `job://paused`, `job://queue-changed`; throttle ≤ 10/s giữ.
- **SPEC-U01 / `shortcuts.default.json` + `01_UX §6` (Q-U08-09):** thêm `batch.copy` `Ctrl+Shift+C`, `batch.paste` `Ctrl+Shift+V`, `batch.sync` `Ctrl+Shift+S`, `batch.autosync.toggle` `Ctrl+Alt+Shift+S` (đề xuất; gộp quyết định với Q-U01-02); kiểm tra xung đột REQ-U01-10 (AC-U01-08). Thanh trạng thái `view.status.jobs` hiển thị số job.
- **SPEC-U02:** gỡ thư mục khỏi thư viện SHALL gọi `face_data_delete{folderId}` (REQ-U08-15); chọn nhiều/ảnh chủ (REQ-U08-11) dùng lưới U02.
- **SPEC-M02 (Q-U08-04, DEC-108):** thêm loại model `face_embed` trong registry, chỉ `ready` khi qua license gate; cờ `batch-face-group` tắt khi chưa có model đạt (RISK-004, Q-15). M03 vẫn không tính embedding (REQ-M03-11).
- **TC:** thêm vào `docs/08-qa` các TC đề xuất của `SPEC-U08/verification.md` (TC-UNIT-BAT-001…006, TC-INT-BAT-001…013, TC-PERF-BAT-001…005, TC-E2E-BAT-001…007); bổ sung TC-INT-EXP (P12) cho `paramsSnapshot` (tiếp tục sau crash, sidecar sửa sau khi xếp hàng ⇒ xuất theo bản chụp), TC-UNIT-SIDE (P13) cho `meta.last_batch_id` (round-trip, giữ trường lạ, loader cũ bỏ qua), TC-UNIT-PIPE không đổi.

## Delta yêu cầu
### ADDED
- REQ-P12-29 (đề xuất) (Event): WHEN `exp_start` có `paramsSnapshot`, hệ thống SHALL xuất mỗi ảnh theo tham số trong bản chụp (không đọc lại sidecar/session), từ chối `E_INVALID_ARG{path}` nếu thiếu khóa cho ảnh nào trong `imageIds`.
- REQ-P12-30 (đề xuất) (Event): WHEN nhận pause/cancel, lõi xuất SHALL ngừng nhận ảnh mới, hủy ảnh dở và xóa tệp tạm ≤ 2 s (mục tiêu hủy ≤ 200 ms theo REQ-F04-11).
- REQ-P13-41 (đề xuất) (Ubiquitous): `meta.last_batch_id?` SHALL được ghi cùng lần ghi nguyên tử với params và entry History của lô; SHALL không làm đổi `schema_version`; loader SHALL giữ nguyên khi không biết.
- REQ-P13-42 (đề xuất) (Event): WHEN hoàn tác lô `batchId`, `SidecarStore` SHALL khôi phục params trước lô cho ảnh có `meta.last_batch_id == batchId`; ảnh có `last_batch_id` khác (đã chỉnh/đồng bộ tiếp) SHALL giữ nguyên và được báo `edited_after_batch`.
- REQ-F04-xx (đề xuất): trạng thái job `queued|running|paused|done|failed|cancelled`, event `job://paused`, `job://queue-changed`.

### MODIFIED
- REQ-P12-02: thêm "và, nếu có, dùng `paramsSnapshot` thay cho `paramsVersion`".
- 05_API §10: `exp_queue_list` Return `{jobs:[{jobId,state,done,total,etaS,errors[]}]}` → `JobQueueState`; `job://progress.kind` mở rộng.
- 06_DATA_MODEL §1: `meta` thêm `last_batch_id`.

### REMOVED
- 05_API §10: `batch_apply_params`, `batch_auto_group`.

## Migration / tương thích
- Sidecar: trường tuỳ chọn, v1 giữ nguyên; app cũ mở sidecar mới ⇒ giữ trường lạ (REQ-P13-04); thiếu `last_batch_id` ⇒ không phải ảnh của lô nào (hoàn tác lô bỏ qua, báo).
- `exp_start`: `paramsSnapshot` tuỳ chọn ⇒ tương thích ngược.
- `queue.json`: có `schemaVersion` riêng; phiên bản mới hơn ⇒ không chạy, hỏi người dùng (REQ-U08-23); hỏng ⇒ đổi tên `.corrupt-<ts>`, hàng đợi rỗng, thông báo.
- IPC: chưa phát hành 1.0 ⇒ không cần deprecation; `apiVersion` minor (05_API §15).
- Không có dữ liệu sinh trắc cũ cần migrate; khi cờ `batch-face-group` tắt `faces.db` không được tạo.

## Rủi ro & phương án lui
- **Dữ liệu sinh trắc/pháp lý (Q-U08-04, Q-U08-05, RISK-004/013):** chưa có model qua license gate ⇒ phát hành 1.0 với cờ tắt; phần `face_*` giữ trong hợp đồng nhưng ẩn UI (REQ-U08-12). Lui: bỏ toàn bộ nhóm D `faces.db` và `face_*` khỏi CHG, chuyển v1.x; phần còn lại độc lập.
- **`paramsSnapshot` phình `queue.json`** (800 ảnh × params): chỉ params thưa (sparse, REQ-P13-03) — ước < 5 MB; nếu vượt, lưu tham chiếu `snapshot_ref` tới tệp cạnh `queue.json`.
- **Hoàn tác lô chỉ dựa `last_batch_id` một giá trị:** ảnh dính nhiều lô liên tiếp chỉ hoàn tác được lô cuối; chấp nhận (REQ-U08-06 đã nêu "đã chỉnh tiếp thì giữ nguyên").
- **Lui toàn CHG:** U08 vẫn chạy chép/dán không hoàn tác lô bằng History thường; hàng đợi không bền (mất khi crash) — không đạt AC-U08-17.

## Q-U08 không cần CHG (chỉ cần quyết định/duyệt)
Q-U08-01 (nhóm mặc định, UX + Trend Curator), Q-U08-03 (tuyệt đối vs tương đối, DEC-107), Q-U08-05 (căn cứ pháp lý, Legal + PM), Q-U08-06 (bộ FACE-GROUP-300 — thêm dòng vào `07_TEST_DATA_MANAGEMENT.md` khi duyệt), Q-U08-08 (1 job xuất đồng thời, DEC-110). Khối `batch` của `settings.json` thuộc CHG-009.

## Tasks
- T-P12-CHG8-01 — `paramsSnapshot` + pause/cancel ≤ 2 s, test tiếp tục sau crash (Sonnet, medium).
- T-P13-CHG8-01 — `meta.last_batch_id`, `apply_batch_patch`, schema + test round-trip/giữ trường lạ (Sonnet, medium).
- T-API-CHG8-01 — sửa 05_API §2/§10/§15, gen lại kiểu (tauri-specta) (Sonnet, low).
- T-DOC-CHG8-01 — 06_DATA_MODEL §1/§6, 01_UX §6, shortcuts U01 (Sonnet, low).
- Sau duyệt: SPEC-P12 → bump minor; SPEC-P13 → v0.x minor; SPEC-U08 gỡ Q-U08-02/-07/-09 và → Review.

## Duyệt
PM: ___  Tech Lead: ___  UX Lead: ___  Legal: ___
