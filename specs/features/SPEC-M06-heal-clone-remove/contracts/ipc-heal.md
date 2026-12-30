# IPC — SPEC-M06 Heal / Clone / Remove

Command đặt ở `crates/literaw-app/src/ipc/heal.rs`, đăng ký Tauri/tauri-specta theo F04 và sinh TS bằng `gen-contracts`. DTO dùng camelCase. Trường của `HealOp` trong sidecar theo serde và `heal.schema.json`. Các điểm V dùng pixel đầu ra theo P10 và luồng M01. `r` và `offset` tính theo cạnh dài của khung O chuẩn hóa được lưu, theo REQ-M06-01. `Roi` theo P02 (`{x,y,w,h}`, pixel S ở L0).

## 1. Command

| Command | Input | Output | History và xử lý |
|---|---|---|---|
| `heal_add` | `{sessionId, mode, viewPt, r, feather?, opacity?, sourceViewPt?, engine?}` | `{opId, source?, roi, state, paramsVersion}` | Tạo chấm và ghi một entry. Heal/Clone thiếu nguồn tay → chọn nguồn tự động. |
| `heal_stroke_begin` | `{sessionId, mode, r, feather?, opacity?, sourceViewPt?, engine?}` | `{strokeId}` | Nét tạm theo phiên, dùng bộ thu nét M01. |
| `heal_stroke_append` | `{strokeId, viewPts}` | `()` | `viewPts` là tuple `[x,y,pressure,tMs][]` như M01, ≤ 256 điểm/lần. Gộp ≤ 120 Hz, giản lược RDP 0,25 px L0. |
| `heal_stroke_end` | `{strokeId}` | `{opId, source?, roi, state, paramsVersion}` | Kiểm tra và ghi một entry dưới dạng một op `stroke`. |
| `heal_stroke_cancel` | `{strokeId}` | `()` | Bỏ nét tạm và hoàn nguyên preview tạm. |
| `heal_update` | `{sessionId, opId, patch:{viewPt?, r?, feather?, opacity?, enabled?, sourceViewPt?}, coalesceKey?}` | `{roi, state, paramsVersion}` | Gộp các cập nhật theo một cử chỉ (REQ-P13-18). `viewPt` đặt tâm spot hoặc điểm đầu của nét được tịnh tiến. |
| `heal_pick_again` | `{sessionId, opId}` | `{source, paramsVersion}` | Heal/Clone chọn ứng viên tốt nhất còn lại sau khi loại offset hiện tại. Một entry nếu nguồn đổi. |
| `heal_remove_op` | `{sessionId, opId}` | `{paramsVersion}` | Một entry. Hủy tác vụ cũ bị ảnh hưởng. |
| `heal_clear_all` | `{sessionId}` | `{removed, paramsVersion}` | Một entry khi có thay đổi. Hủy tác vụ cũ. |
| `heal_list` | `{sessionId}` | `{ops: HealOpView[], paramsVersion}` | `HealOpView` gồm op, đích/nguồn chiếu theo view hiện tại và trạng thái. |
| `heal_cancel` | `{sessionId, opId}` | `()` | Hủy tác vụ đang tính của op trong phiên. Giữ tham số/History đã commit và kết quả hợp lệ trước đó. Lần chỉnh mới hoặc export có thể tính lại. |

`mode` nhận `heal`, `clone`, `remove`. Chỉ Remove nhận `engine` (`auto` hoặc `classic`, mặc định `auto`). DTO phân tích giá trị trước khi tạo op để trả lỗi chuẩn cho engine ngoài tập. Lưu `engine: "classic"` sau phân giải. `sourceViewPt` chỉ cho Heal/Clone. Khi thiếu, chạy bộ chọn nguồn trước commit. Stroke `r` và profile dab dùng chung đơn vị với M01. Khi thiếu feather/opacity, dùng 50 và 1, tương ứng. Lưu các giá trị đã phân giải khi commit.

Ghi qua EditSession theo luồng chuyên dụng giống `mask_*`, với `ParamChange`, History, autosave và preview generation hiện có. Theo P02, `dev_set_params` từ UI không ghi `/heal/*`. Tạo op, thêm nét, bật/tắt và xóa dùng nhãn `common.history.retouch_apply`. No-op giữ nguyên phiên bản và History. Mỗi cử chỉ có khóa gộp riêng trong phạm vi op và cửa sổ 800 ms của P13.

## 2. Event

| Event | Payload | Khi |
|---|---|---|
| `dev://heal-state` | `{sessionId, opId, paramsVersion, gen, state, error?}` | Trạng thái `preview`, `computing`, `settled`, `failed` hoặc `cancelled` đổi. `error` là `IpcError` khi thất bại. `gen` lấy từ lượt tính của phiên để loại cập nhật cũ. |

Tác vụ vá có vòng đời của EditSession và dùng trạng thái trên để báo tiến độ theo bước (DEC-028). Các job dùng JobRegistry vẫn tuân DEC-030/F04 và tập `JobKind` đóng. Hủy khi chỉnh sửa làm kết quả cũ hết hiệu lực, undo/xóa op hoặc đóng phiên. Bỏ event và kết quả của lần tính đã bị thay thế, kể cả khi một op giữ nguyên id. Recompute vá khi export dùng snapshot hiện có và cơ chế hủy export P12.

## 3. Lỗi

Dùng `IpcError` F04 và `common.error.*`. `E_INVALID_ARG` dùng `params: {path, reason, max?}` như M01. Lý do ổn định gồm `radius_out_of_range`, `region_too_large` (bbox đích Remove > 25 % diện tích ảnh nguồn), `too_many_ops` (`max: 1000`), `source_outside_image`, `no_source`, `stroke_budget`, `mode_engine_mismatch`, `engine_unavailable`. Dùng `E_NOT_FOUND` cho phiên/op/nét không tồn tại, `E_INVALID_STATE` khi phiên chưa có bản đồ render, `E_CANCELLED` cho hủy đồng bộ và `E_OOM` cho thiếu bộ nhớ. Lỗi tham số giữ nguyên phiên bản, sidecar và History; không ghi tọa độ trong log.

## 4. Node, sidecar và phạm vi IPC

- N04R giữa N04N và N05, `NodeKind::Gpu` theo registry đã merge, đường CPU dùng chung executor P11. `CacheClass::High`; `/heal/*` → N04R, regex NodeId `^(N\d{2}[DNR]?|A\d{2})$`. `params.schema.json#/properties/heal` của P02 là phong bì duy nhất.
- P13 lưu gốc `/heal/ops` trong sidecar v3 và snapshot, với JSON Patch History trên `/heal/ops/<i>` hoặc `/heal/ops`. Section vắng tương đương rỗng; dùng migration P13 đã có.
- M06 dùng `heal_add` cho chấm Heal/Clone (tên `ret_heal_spot` trong tài liệu API cũ). `ret_blemish_apply` là lệnh R02 theo `ipc-blemish.md`, với `detectionId` và không có trường engine. Đồng bộ tài liệu API ở đợt sau.
- `heal_engine_status` và `heal_set_visualize` hoãn cùng AI Remove và Visualize Spots, tương ứng.
