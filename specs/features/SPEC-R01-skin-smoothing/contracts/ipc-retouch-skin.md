# IPC retouch da — SPEC-R01 (v1)

| Mục | Nội dung |
|---|---|
| Nguồn | `docs/07-engineering/05_API_CONTRACTS.md` §`ret_*`; Tauri/Specta và `IpcError` theo SPEC-F04, DEC-011/012/154 |
| Triển khai | T-R01-10 bổ sung các lệnh dưới đây. `ret_analyze_faces` và `require_faces` của M03 đã có; dùng lại kết quả phân tích của phiên. |
| Kiểu | IPC camelCase theo F04, JSON lớp lưu theo P02/P13 và `skin_smooth.schema.json`; dùng kiểu sinh qua gen-contracts. |

## 1. `ret_apply_auto`

- Vào `{sessionId, level:"light"|"natural"|"studio", faceIds?, contextId?}`. `faceIds` vắng thì dùng các mặt đủ điều kiện trong phiên. `contextId` nếu có chỉ chọn profile để lấy mặc định phần trăm, không đổi profile hay level người dùng gửi. Nếu vắng, dùng profile của phiên khi phân giải được; profile thiếu/đã gỡ dùng mặc định level. API tông da thuộc R03, ngoài phần da R01 của lệnh.
- Ánh xạ level 1/2/3 theo spec §6.1; mức 0 dùng `ret_layer_delete` với id lớp `skin_smooth` tự động trong vùng chọn. Mỗi mặt đủ điều kiện upsert theo cặp type/faceId, đặt `auto:true`; giữ nguyên lớp thủ công. Ghi toàn bộ thay đổi thành một bước History. Thứ tự chung theo `skin-common.md` §6; R02/R03 sở hữu lớp tương ứng khi triển khai.
- Ra `{layerIds: string[], paramsVersion, metrics: SkinMetrics[], skipped: [{faceId, reason}]}`, reason ∈ `ai_low_confidence`, `face_too_small`, `no_face`. Nếu bỏ qua toàn bộ các mặt đã phân tích, trả danh sách lý do và giữ nguyên phiên bản. Tính số đo ở nền; `metrics` chỉ chứa số đo đã sẵn sàng của phiên bản trả về.
- Dùng `require_faces`: `E_NOT_FOUND` phiên không tồn tại, `E_INVALID_STATE` chưa phân tích hoặc mask tương ứng chưa sẵn sàng, `E_NO_FACE` FaceSet rỗng; `E_MODEL_REQUIRED` chỉ khi phân tích không thể chạy vì thiếu model bắt buộc. Reduced/Basic có plane da hợp lệ dùng được. Id mặt không thuộc kết quả hiện tại trong danh sách thì bỏ qua với `no_face`.

## 2. `ret_layer_upsert` và `ret_layer_delete`

- Upsert vào `{sessionId, layer:{id?, type, params, faceRef?, ai?, maskRef?, opacity?, enabled?}}`. R01 sở hữu `skin_smooth` và `dnb_manual`. Khi lưu, `faceRef` → `face_ref`, `maskRef` → `mask.ref`; `ai` nằm cùng cấp `face_ref`. Payload tham số dùng các tên đã định nghĩa trong schema lớp.
- Ra `{layerId, paramsVersion, metrics: SkinMetrics[], scaleFallback: boolean}`. Khi lớp mới thiếu id, sinh id theo phong bì P02. Từ chối ngoài khoảng, kiểu sai hoặc mask không hợp lệ bằng `E_INVALID_ARG{path, …}` với đường dẫn JSON Pointer. Giữ nguyên History và phiên bản nếu validate lỗi. Lớp thủ công với plane tin cậy thấp báo info; khi plane thiếu, người dùng có thể chọn mask cọ. Lớp đã lưu mà mask không còn khả dụng cho kết quả identity.
- Delete vào `{sessionId, layerIds: string[]}`, ra `{paramsVersion}`. UI mức 0 gửi danh sách lớp `auto:true` trong lựa chọn; cập nhật trong một bước History P13. Sắp xếp lại lớp da hoãn sau v1.
- Hành động “Khôi phục kết cấu {pct}” (R06) dùng cùng đường cập nhật nội bộ: tăng `texture` lên tối đa 100 cho mọi lớp `skin_smooth` của mặt, commit nguyên tử một bước History. Không cần gọi lặp IPC để gom các lớp.

## 3. `ret_get_metrics`

- Vào `{sessionId}`, ra `{trs: number|null, faces: SkinMetrics[]}`. `trs` lấy từ mặt chính (lớn nhất) khi có số đo. Sau đổi tham số, tính nền với debounce 150 ms; nếu phiên bản hiện tại chưa có số đo, trả `trs:null`, `faces:[]`. UI có thể đọc lại; preview không đợi số đo. Trường `plastic`, `liquifyPct`, `skinDeltaE`, `level` trong API tổng thể thuộc các spec R0x tiêu thụ.
- Vắng phiên trả `E_NOT_FOUND`. Số đo đã biết không chứa NaN/Inf; `trsReliable` cho biết có thể dùng TRS để kiểm gate hay không.

## 4. `ret_set_overlay`

- Vào `{sessionId, overlay:"none"|"dnb_observe"}`, ra `void`; dành cho grayscale D&B ở viewer. Bật/tắt qua control có focus bằng Space hoặc Enter. Bỏ trạng thái khi đóng phiên; tham số, `paramsVersion`, History và export giữ nguyên.

## 5. Lỗi và quyền riêng tư

- Dùng key đã có trong vi/en: `common.error.invalid_arg`, `common.error.not_found`, `common.error.invalid_state`, `common.error.model_required`, `common.error.no_face`. Skip và fallback là kết quả/info cục bộ, tra key spec §6.2.
- `SkinMetrics` chỉ ở bộ nhớ phiên và IPC cục bộ. Hợp đồng này không đưa landmark, ảnh, hay thống kê màu da vào log/telemetry.
