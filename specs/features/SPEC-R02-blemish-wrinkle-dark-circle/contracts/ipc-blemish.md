# IPC khuyết điểm và quầng thâm — SPEC-R02 (v1)

| Mục | Nội dung |
|---|---|
| Nguồn | `docs/07-engineering/05_API_CONTRACTS.md` §`ret_*`; Tauri/Specta, job và `IpcError` theo SPEC-F04, DEC-011/012/154 |
| Triển khai | T-R02-07. Dùng `require_faces` của M03, `ret_layer_upsert`/`ret_layer_delete`/`ret_apply_auto`/`ret_get_metrics` của R01 (`ipc-retouch-skin.md`) |
| Kiểu | IPC camelCase, sinh qua gen-contracts từ `blemish_types.rs`; JSON lớp theo `blemish.schema.json` |

## 1. `ret_blemish_detect`

- Vào `{sessionId, sensitivity: 0..100, keepMoles: boolean, keepFreckles?: boolean, faceIds?: string[]}`. `keepFreckles` vắng = `true`; `faceIds` vắng = mọi mặt có landmark. `keepMoles = false` hay `keepFreckles = false` chỉ bỏ cờ `keepDefault`; `mole`, `scar`, `freckle_field` vẫn không được chọn sẵn (REQ-R02-12).
- Có kết quả trong phiên cho cùng khóa dò: trả thẳng payload. Chưa có: trả `{jobId}` (`JobKind` `ai`), payload nằm trong `job://done.summary`, hủy bằng `job_cancel` (cùng mẫu `ret_analyze_faces`).
- Payload `{detectionId, proposals: BlemishProposal[], skipped: [{faceId, reason}]}`; reason dùng tập của R01: `ai_low_confidence`, `face_too_small`, `no_face`. Tối đa 400 đề xuất mỗi mặt (`blemish-rules.md` §2). Dò không đổi tham số, History hay sidecar.
- `detectionId` gắn với phiên và khóa dò (đầu vào N15 trước lớp da, khóa mask, `sensitivity`, `impl_version`). Kết quả chỉ ở bộ nhớ phiên. Đổi Develop không tự dò lại; UI cho người dùng dò lại.

## 2. `ret_blemish_apply`

- Vào `{sessionId, detectionId, proposalIds: string[] | 'all', deselectedIds?: string[]}`. `'all'` = mọi đề xuất đang `selected` trong kết quả dò, không phải mọi ứng viên. `deselectedIds` là các điểm người dùng chủ động bỏ; một id nằm ở cả hai danh sách là lỗi đối số.
- Lệnh chọn nguồn patch (REQ-R02-10), lưu nguồn vào điểm, rồi upsert một lớp `blemish` cho mỗi mặt với `auto: false`. Hợp nhất theo id với lớp đang có: điểm không nhắc tới giữ nguyên. Toàn bộ là một bước History.
- Ra `{layerIds: string[], paramsVersion, applied: number, skippedSpots: [{id, reason: 'no_source'}], metrics: SkinMetrics[]}`. Khi không điểm nào thay đổi, giữ nguyên phiên bản và History.
- Tắt điểm đã áp: gửi id trong `deselectedIds`, `proposalIds: []`. Bật lại điểm đã lưu: gửi id trong `proposalIds`; nguồn được chọn lại. Hai thao tác này chấp nhận id có trong lớp đã lưu.
- Trường `engine` của bản nháp API cũ bị bỏ: v1 chỉ có patch cổ điển.

## 3. `ret_apply_auto` và lớp

- Phần R02 chạy trong cùng lệnh, cùng giao dịch và cùng kết quả của R01; không thêm lệnh mới. Lớp tạo ra có `auto: true`. Mặt đã có lớp `blemish` hoặc `dark_circle` với `auto: false` thì giữ nguyên lớp đó và không tạo thêm lớp cùng loại.
- `dark_circle` và `amount` của `blemish` chỉnh bằng `ret_layer_upsert`; R02 sở hữu hai `type` này. Upsert từ IPC không nhận thay đổi `spots` (`E_INVALID_ARG`), điểm chỉ đổi qua §2. `wrinkle` bị từ chối tạo mới ở v1; lớp `wrinkle` đọc được từ sidecar là identity và giữ nguyên dữ liệu.
- Má tham chiếu không đủ tin cậy: lớp `dark_circle` là identity, UI hiện info cục bộ `retouch.skin.info_no_reference`.

## 4. Lỗi

| Mã | Khi |
|---|---|
| `E_NOT_FOUND` | phiên không tồn tại; `detectionId` không thuộc phiên |
| `E_INVALID_STATE` | chưa phân tích mặt; mask bắt buộc chưa sẵn sàng; kết quả dò đã cũ so với đầu vào hiện tại |
| `E_NO_FACE` | FaceSet đã phân tích rỗng |
| `E_INVALID_ARG{path, …}` | ngoài khoảng, id lạ, id trùng hai danh sách, quá 1000 điểm mỗi lớp |
| `E_CANCELLED` | job dò bị hủy |
| `E_MODEL_REQUIRED` | chỉ khi phân tích mặt không chạy được vì thiếu model bắt buộc của M03/M04; bản thân bộ dò không cần model |

- Key lỗi `common.error.*` đã có trong vi/en. Lỗi đối số giữ nguyên lớp, History và phiên bản.
- Overlay đề xuất do UI vẽ qua `geom_view_map` (U04); không thêm giá trị cho `ret_set_overlay`.
- Kiểu có tọa độ dùng `Debug` che nội dung như `FaceBboxDto`; log chỉ ghi số lượng, thời gian và id phiên/job (REQ-R02-25).
