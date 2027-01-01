# IPC ngữ cảnh v1 — SPEC-L04

Dùng tauri-specta, JSON IPC camelCase, `IpcError` F04; kiểu Rust/field lưu tệp theo `context_profile_types.rs`. `ImageId` và `sessionId` dùng chuỗi hiện có của U02 và `SessionRegistry`; `ContextId` được serialize thành chuỗi.

| Command | Tham số | Kết quả |
|---|---|---|
| `ctx_list` | — | `ContextSummary[]` theo `ui.order`; `recommendedPresetIds` đã phân giải theo thư viện hiện tại |
| `ctx_get` | `{imageId}` | `ContextId \| null` đã phân giải cho selector; null biểu thị `none` |
| `ctx_set_for_images` | `{imageIds, contextId: ContextId \| null}` | Kết quả theo ảnh `[{imageId, error: IpcError \| null}]`; mỗi ảnh ghi nguyên tử độc lập |
| `ctx_apply` | `{sessionId, opts: {withPreset, withRetouch}}` | `number \| null`: `HistoryEntrySummary.i` (u32 IPC) khi có thay đổi; null khi patch rỗng |

- Alias dùng ở biên đọc/nhận lựa chọn; chỉ ghi id chuẩn. Id không hợp lệ được trả `E_INVALID_ARG` cho toàn yêu cầu. Xóa lựa chọn bằng null; giữ id đã lưu nếu hồ sơ bị gỡ, trả null và log mã tĩnh. Với ảnh mới chưa có sidecar, `ctx_get` dùng quy tắc U07 ở REQ-L04-22.
- Xác minh ảnh đích còn tồn tại và có `SourceInfo` hợp lệ trước khi ghi. Phiên mở cập nhật `Autosave.doc.meta` cùng khóa session và qua `SidecarWriter`; ảnh đóng dùng `sidecar::update_meta` dưới đường điều phối ghi của P13, đồng bộ với phiên mở/đóng và ghi đang chờ. Không ghi bản sao cũ đè edit đang autosave; không đổi hash hay History khi chọn.
- `ctx_apply` dựng một patch từ cùng trạng thái phiên, kiểm trước khi commit một lần và dùng `dev://history-changed` hiện có. `label_key = common.history.context_apply`, `label_params = {context_id}`; dùng `coalesce_key` khác nhau cho mỗi lần áp để không gộp History. UI lấy lại `ctx_get` sau khi chọn hoặc đổi ảnh và `ctx_list` sau thay đổi thư viện preset. Không thêm event riêng.
- Lỗi dùng mã đã có: `E_INVALID_ARG` (id ngoài danh mục), `E_NOT_FOUND` (ảnh hoặc phiên không tồn tại), `E_INVALID_STATE` (không có ngữ cảnh áp dụng, chưa sẵn sàng dựng patch hoặc preset yêu cầu đã mất), `E_NO_FACE` (khi yêu cầu retouch mức > 0 cần mặt), và lỗi sidecar theo P13 (`E_SIDECAR_NEWER`, `E_SIDECAR_LOCKED`, `E_SIDECAR_WRITE`). Key lỗi là `common.error.<snake_case>` theo DEC-011/154.
