# IPC preset — SPEC-L01 (tauri-specta; tên TS camelCase sinh tự động — SPEC-F04)

Status: Approved (CHG-0051). Thay `07-engineering/05_API_CONTRACTS.md` §8 (sửa ở đợt sync). Chỉ dùng mã lỗi có trong `ErrorCode` của F04; key `common.error.<code>` (DEC-011, DEC-154). Không thêm event, `JobKind` hay mã lỗi mới vào F04.

## 1. Lệnh
| Command | Input | Output | Lỗi | REQ |
|---|---|---|---|---|
| `preset_list` | `{source?: 'system'\|'user'\|'pack'\|'all', folder?, tag?, context?, text?, favoritesOnly?}` | `PresetSummary[]` = `{id, hash, source, packId?, folder?, nameKey?, nameText?, category, tags, context, avoidContext, amountDefault, groups, experimental, verified, readonly, favorite, order}` | — | REQ-L01-17 |
| `preset_get` | `{presetId}` | `{preset: PresetFile (đã migrate), report: LoadReport}` | `E_PRESET_INVALID`, `E_NOT_FOUND` | REQ-L01-14 |
| `preset_preview` | `{sessionId, presetId, amount, groups?}` | `{gen}` — khung qua `dev://preview-frame` (`variant = after`, `gen` mới), không đổi `paramsVersion` | `E_PRESET_INVALID`, `E_NOT_FOUND`, `E_INVALID_STATE` (ảnh chưa giải mã) | REQ-L01-18 |
| `preset_preview_end` | `{sessionId}` | `null` (render lại khung thật) | `E_NOT_FOUND` | REQ-L01-18 |
| `preset_apply` | `{sessionId, presetId, amount: 0..200, groups?}` | `{paramsVersion, report: ApplyReport}` | `E_PRESET_INVALID`, `E_INVALID_ARG{path:"amount"}`, `E_NOT_FOUND` | REQ-L01-04, 09, 22 |
| `preset_set_amount` | `{sessionId, amount: 0..200}` | `{paramsVersion}` (gộp entry trong 3 s — BR-004) | `E_INVALID_STATE` (đã tách), `E_INVALID_ARG{path:"amount"}` | REQ-L01-07, 08 |
| `preset_amount_state` | `{sessionId}` | `{active, presetId?, amount?, groups?, detachedReason?: 'edited'\|'undone'\|'preset_changed'\|'truncated'}` | `E_NOT_FOUND` | REQ-L01-08 |
| `preset_save` | `{sessionId, name:{vi, en?}, groups[], category, tags[], folder?}` | `{presetId}` | `E_INVALID_ARG`, `E_PERMISSION` | REQ-L01-16 |
| `preset_rename` / `preset_favorite` / `preset_move` / `preset_reorder` | `{presetId, name}` / `{presetId, favorite}` / `{presetId, folder?}` / `{presetIds[]}` | `null` | `E_NOT_FOUND`, `E_PERMISSION` (đổi tên/chuyển preset system hoặc pack) | REQ-L01-17 |
| `preset_delete` | `{presetId}` | `null` (Thùng rác) | `E_NOT_FOUND`, `E_PERMISSION` (system/pack) | REQ-L01-17 |
| `preset_import_file` | `{path}` (`.literaw-preset.json`) | `{presetId, report: LoadReport}` | `E_PRESET_INVALID`, `E_NOT_FOUND` | REQ-L01-14, 15 |
| `preset_import_pack` | `{path, acceptUnverified: boolean}` | `{status:'installed', packId, imported, trust:'verified'\|'unverified'}` hoặc `{status:'needs_confirmation', packId}` (chưa ghi gì) | `E_PRESET_INVALID`, `E_NOT_FOUND` | REQ-L01-21 |
| `preset_uninstall_pack` | `{packId}` | `{removed}` | `E_NOT_FOUND` | REQ-L01-21 |
| `preset_export` | `{presetIds[], format: 'json'\|'pack', path, includeUserLut: boolean}` | `null` (`json`: đúng 1 id, không nhúng LUT; `format:'xmp'` thuộc SPEC-L02) | `E_INVALID_ARG`, `E_NOT_FOUND`, `E_PERMISSION` | REQ-L01-20 |

- `groups` vắng = các nhóm có trong preset, trừ nhóm opt-in (REQ-L01-09).
- Lỗi đĩa ánh xạ như `look_*` hiện có: `CoreError::Io` → `IpcError`.
- Yêu thích và thứ tự ghi ở `order.json` của người dùng, nên áp được cho preset system/pack.
- `path` do hộp thoại hệ thống chọn; đuôi đích của `preset_export` bắt buộc là `.literaw-preset.json` hoặc `.literaw-pack` (`E_INVALID_ARG{path:"extension"}`), không ghi đè loại tệp khác.
- Cài pack là command async trên worker thread (≤ 256 MiB giải nén), không phải Job. Sau mỗi lệnh ghi thư viện, UI gọi lại `preset_list`.

## 2. Thumbnail
`literaw://preset-thumb/{sessionId}/{presetId}?a={amount}&v={paramsVersion}-{hash8}` cho `<img>`; chưa mở ảnh ⇒ `sessionId` = `_`.

| Tình huống | Mã | Thân |
|---|---|---|
| Có trong cache hoặc render xong (ưu tiên thấp, REQ-L01-19) | 200 | JPEG cạnh dài ≤ 256 px |
| `sessionId = _` | 200 | `thumbnail` đóng gói của preset, không có ⇒ SVG giữ chỗ |
| Ảnh chưa giải mã / render lỗi | 200 | SVG giữ chỗ |
| `sessionId`/`presetId` không tồn tại | 404 | rỗng |

- `v` chỉ để `<img>` tải lại khi params hoặc preset đổi; khóa cache thật nằm ở core (REQ-L01-19). `Cache-Control: no-store`.
- Không có đường dẫn tệp trong URL. Dùng chung handler và CSP với `literaw://thumb` (T-U02-07).

## 3. Sự kiện (đã có ở F04)
- `dev://params-changed{source:'preset'}` sau `preset_apply`/`preset_set_amount`.
- LUT thiếu: `dev://degraded{reason:'lut_missing'}` do P08 phát; preset chỉ báo qua `ApplyReport.skipped`.

## 4. History
Entry `{label_key:'common.history.preset_apply', label_params:{preset_id, preset_hash, amount, groups}, source:'preset', coalesce_key:'preset:<preset_hash>', patch:[RFC 6902 có old]}`; `groups` là chuỗi nối bằng dấu phẩy. `preset_set_amount` trong 3 s gộp vào entry đó (cập nhật `value` + `label_params.amount`, giữ `old`), ngoài 3 s thêm `common.history.preset_amount`. A tái dựng từ `old` của entry `preset_apply` gốc chuỗi (REQ-L01-08).
