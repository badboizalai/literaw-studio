# IPC retouch da — SPEC-R01 (phần dùng chung cho R02/R03)

| Mục | Nội dung |
|---|---|
| Nguồn | `docs/07-engineering/05_API_CONTRACTS.md` §`ret_*` (tauri-specta, DEC-012); lỗi `common.error.<code>` (DEC-011); tác vụ dài dùng `job://*` (DEC-030) |
| Trạng thái | Draft. Command mới đánh dấu (đề xuất) — cần cập nhật 05_API_CONTRACTS khi spec Approved |

## 1. `ret_apply_auto` (đã có — R01 định nghĩa phần da)
- Vào: `{sessionId, level:'light'|'natural'|'studio', skinTone?:'cool'|'warm'|'cream'|'honey'|'keep', faceIds?: string[], contextId?: string}`.
- Ánh xạ: `light` = level 1, `natural` = level 2, `studio` = level 3 (spec R01 §6.1). Level 0 = gọi `ret_layer_delete` cho lớp da tự động (UI "Không").
- Hành vi: mỗi mặt đủ điều kiện (không `low_confidence`, `face_w` ≥ 64 px) → upsert lớp theo thứ tự `skin-common.md` §6: R02 (`blemish`, `wrinkle`, `dark_circle` theo mặc định level của R02), R03 (`skin_redness`, `skin_even` theo level; `skin_tone` **chỉ** khi `skinTone` ≠ `keep`), R01 (`skin_smooth`). Lớp tự động có `auto:true`; gọi lại thay thế lớp `auto:true`, không đụng lớp người dùng tạo.
- Ra: `{layerIds[], paramsVersion, metrics: SkinMetrics[], skipped:[{faceId, reason:'ai_low_confidence'|'face_too_small'|'no_face'}]}`.
- Lỗi: `E_MODEL_REQUIRED` (chưa có model mask — M02), `E_NO_FACE`.

## 2. `ret_layer_upsert` (đã có)
- `layer.type` ∈ {`skin_smooth`, `dnb_manual`} (R01), {`blemish`, `wrinkle`, `dark_circle`} (R02), {`skin_even`, `skin_redness`, `skin_tone`} (R03). `params` theo schema từng spec; sai kiểu/ngoài khoảng → `E_INVALID_ARG` (không ghi gì).
- Ra: `{layerId, paramsVersion, metrics: SkinMetrics[] (mặt bị ảnh hưởng)}`; số đo tính lại debounce 150 ms, phần preview không chờ số đo.
- "Khôi phục kết cấu {pct}" (R06): gọi `ret_layer_upsert` với `texture = min(100, texture + pct)` cho mọi lớp `skin_smooth` của mặt — một bước lịch sử (gom bằng `historyGroup`).

## 3. `ret_get_metrics` (đã có — mở rộng)
- Ra cũ `{trs, plastic, liquifyPct, skinDeltaE, level}` giữ tương thích (giá trị = mặt chính); thêm `faces: SkinMetrics[]` (`skin_types.rs`). `plastic` và `level` do R06 tính.

## 4. `ret_set_overlay` (đề xuất)
- Vào `{sessionId, overlay:'none'|'dnb_observe'|'blemish_proposals'}`; chỉ đổi hiển thị viewer, không đổi tham số/`paramsVersion`. `blemish_proposals` do R02 dùng.

## 5. Quyền riêng tư
- Không trả/ghi log toạ độ landmark, thống kê màu da; `SkinMetrics` là tỉ số/độ lệch tổng hợp, chỉ ở bộ nhớ phiên + phản hồi IPC cục bộ.
