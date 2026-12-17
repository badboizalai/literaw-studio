# IPC preset — SPEC-L01 (tauri-specta; tên TS camelCase sinh tự động — SPEC-F04)

Status: Draft. Mở rộng `07-engineering/05_API_CONTRACTS.md` §8. Lỗi theo SPEC-F04 `error-codes.json`; key `common.error.<code>` (DEC-011). Tác vụ dài dùng `job://progress|done|failed` (DEC-030).

## 1. Lệnh
| Command | Input | Output | Lỗi | REQ |
|---|---|---|---|---|
| `preset_list` | `{source?: 'system'\|'user'\|'pack'\|'all', folder?, tag?, context?, text?, favoritesOnly?}` | `PresetSummary[]` = `{id, source, packId?, nameKey?, nameText?, tags, context, avoidContext, amountDefault, groups, experimental, verified, thumbUrl?, favorite, order}` | — | REQ-L01-17 |
| `preset_get` | `{presetId}` | `PresetFile` (đã migrate) + `LoadReport` | `E_PRESET_INVALID`, `E_NOT_FOUND` | REQ-L01-14 |
| `preset_preview` | `{sessionId, presetId, amount, groups?}` | `{previewGen}` — frame qua `dev://preview-frame` (slot `preview_overlay`), không đổi `paramsVersion` | `E_PRESET_INVALID` | REQ-L01-18 |
| `preset_preview_end` | `{sessionId}` | `{}` (trả frame thật) | — | REQ-L01-18 |
| `preset_thumb` | `{sessionId, presetIds[], amount, edge≤256}` | `{jobId}`; từng thumbnail qua `literaw://preset-thumb/<hash>` + `job://progress{kind:'preset.thumb'}` | — | REQ-L01-19 |
| `preset_apply` | `{sessionId, presetId, amount: 0..200, groups?}` | `{paramsVersion, report: ApplyReport}` | `E_PRESET_INVALID`, `E_INVALID_ARG` | REQ-L01-04, 09, 22 |
| `preset_set_amount` | `{sessionId, amount: 0..200}` | `{paramsVersion}` (gộp entry trong 3 s — BR-004) | `E_CONFLICT` (khi đã tách) | REQ-L01-07, 08 |
| `preset_amount_state` | `{sessionId}` | `{active: boolean, presetId?, amount?, groups?, detachedReason?}` | — | REQ-L01-08 |
| `preset_save` | `{sessionId, name:{vi, en?}, groups[], category, tags[], folder?}` | `{presetId}` | `E_INVALID_ARG`, `E_IO` | REQ-L01-16 |
| `preset_rename` / `preset_favorite` / `preset_move` / `preset_reorder` | `{presetId, …}` | `{}` | `E_READONLY` (system/pack) | REQ-L01-17 |
| `preset_delete` | `{presetId}` | `{}` (Thùng rác) | `E_READONLY` | REQ-L01-17 |
| `preset_import_file` | `{path}` (`.literaw-preset.json`) | `{presetId, report: LoadReport}` | `E_PRESET_INVALID` | REQ-L01-14, 15 |
| `preset_import_pack` | `{path, acceptUnverified: boolean}` | `{packId, imported, skipped, trust: 'verified'\|'unverified'}` hoặc `job://prompt{kind:'preset.pack_unverified'}` | `E_PRESET_INVALID` | REQ-L01-21 |
| `preset_uninstall_pack` | `{packId}` | `{removed}` | `E_NOT_FOUND` | REQ-L01-21 |
| `preset_export` | `{presetId, format: 'json'\|'pack', path, includeUserLut: boolean}` | `{path}` (`format:'xmp'` thuộc SPEC-L02) | `E_IO` | REQ-L01-20 |

Ghi chú: `E_CONFLICT`, `E_READONLY`, `E_NOT_FOUND`, `E_IO` dùng mã có sẵn của F04 nếu tồn tại; nếu chưa có → đề xuất bổ sung `error-codes.json` (T-L01-01).

## 2. Sự kiện
- `dev://params-changed{source:'preset'}` (F04) sau `preset_apply`/`preset_set_amount`.
- `preset://library-changed{reason:'saved'|'deleted'|'pack_installed'|'pack_removed'|'renamed'}` — **đề xuất**; nếu Tech Lead muốn tránh namespace mới (tinh thần DEC-030/068) thì dùng `app://library-changed{kind:'preset'}`.
- `dev://degraded{reason:'lut_missing'|'leak_missing', path}` (P08/L03) khi áp preset thiếu asset.

## 3. History
Entry `{label_key:'common.history.preset_apply', label_params:{preset_id, preset_hash, amount, groups}, source:'preset', patch:[RFC 6902 có old]}`. `preset_set_amount` trong 3 s sửa entry đó (cập nhật `amount` + patch), ngoài 3 s thêm `common.history.preset_amount`. A tái dựng = `old` của patch entry preset hoạt động (REQ-L01-08).
