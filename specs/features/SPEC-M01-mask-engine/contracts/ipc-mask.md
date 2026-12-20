# IPC Mask — SPEC-M01 (tauri-specta; lỗi theo SPEC-F04 `error-codes.json`, không thêm mã)

| Mục | Nội dung |
|---|---|
| Mục đích | Command/event cho tạo/sửa mask, nét cọ streaming, overlay; ánh xạ History (P13) |
| Trạng thái | Approved (CHG-0028). Bổ sung/chi tiết hóa `05_API_CONTRACTS.md` §6 (giữ tên hiện có) |

## 1. Command
| Command | Input | Output | Lỗi | History |
|---|---|---|---|---|
| `mask_create` | `{sessionId, mask: MaskInit}` (`type` + tham số gốc; `ai` → dùng `mask_ai_generate` của M04/M05) | `{maskId, paramsVersion}` | `E_INVALID_ARG{max:32}`, `E_NOT_FOUND` | `mask_add` |
| `mask_update` | `{sessionId, maskId, patch: JsonMergePatch}` (tham số gốc, refine, feather, invert, opacity, enabled, name) | `{paramsVersion}` | `E_INVALID_ARG{path,…}`, `E_NOT_FOUND` | `mask_edit`, coalesce `mask:<id>:geom` (handle) hoặc `mask:<id>:<field>` |
| `mask_set_adjust` | `{sessionId, maskId, adjust: Partial<LocalAdjust>}` | `{paramsVersion}` | như trên | coalesce theo path (như slider P13) |
| `mask_component_add` | `{sessionId, maskId, component: ComponentInit}` | `{cid, paramsVersion}` | `E_INVALID_ARG{max:15}` | `mask_edit` |
| `mask_component_update` / `_delete` / `_reorder` | `{sessionId, maskId, cid, patch?|toIndex?}` | `{paramsVersion}` | | `mask_edit` |
| `mask_delete` / `mask_duplicate` / `mask_reorder` / `mask_rename` | `{sessionId, maskId, toIndex?, name?}` | `{paramsVersion, maskId?}` | | `mask_delete` / `mask_add` / `mask_edit` |
| `mask_stroke_begin` | `{sessionId, maskId, cid?, brush:{r, feather, flow, density, erase, autoMask, pressure}}` | `{strokeId}` | `E_INVALID_ARG{reason:'stroke_budget'}` | — |
| `mask_stroke_append` | `{strokeId, viewPts: [[x, y, pressure, tMs]]}` (toạ độ view CSS px × DPR; core đổi sang khung O; ≤ 256 điểm/lần) | `{}` (fire-and-forget; preview cập nhật dirty rect) | `E_INVALID_ARG{max:4096}` | — |
| `mask_stroke_end` | `{strokeId}` | `{paramsVersion}` | | **1 entry** `mask_edit` (REQ-M01-15) |
| `mask_stroke_cancel` | `{strokeId}` | `{}` | | — |
| `mask_brush_stroke` | `{sessionId, maskId, cid?, stroke: Stroke}` (một phát, cho test/tự động; giữ tên `05_API_CONTRACTS`) | `{paramsVersion}` | | 1 entry |
| `mask_merge_strokes` | `{sessionId, maskId, cid?}` | `{paramsVersion}` | | 1 entry `mask_edit` (REQ-M01-18) |
| `mask_sample_color` | `{sessionId, viewPt:[x,y]}` | `{l,a,b}` (trung bình 5×5 px đầu vào N14) | | — |
| `mask_set_overlay` | `{sessionId, maskId|null, mode:'red'|'bw'|'color_on_bw'|'off'}` | `{}` | | — (trạng thái phiên, không lưu sidecar) |
| `mask_get_overlay` | `{sessionId, maskId}` | URL `literaw://mask/{sessionId}/{maskId}?v=<paramsVersion>` (R8 PNG α; U04 ghép theo chế độ — DEC-100) | `E_NOT_FOUND` | — |

- `viewPts` được core ánh xạ view→O bằng `GeomMap` (REQ-P10-15: V→S rồi S→O) để toạ độ lưu luôn ở khung O (REQ-M01-02); UI không tự tính.
- Khi đang vẽ, preview dùng nét tạm (không ghi sidecar); `mask_stroke_end` mới ghi tài liệu + autosave (debounce DEC-015).

## 2. Event
| Event | Payload | Ghi chú |
|---|---|---|
| `dev://preview-frame` | như F02/P11 (DEC-028) | dirty rect theo dab |
| `dev://mask-state` | `{sessionId, version, maskId, state:'ok'|'ai_pending'|'ai_unavailable', strokeBytes, budgetWarn:boolean}` | mới; ≤ 4 KB; đăng ký vào F04 `events.md` (Approved) bằng CHG cộng thêm ở T-M01-10 |
| `job://done` với `kind = "ai.mask"` | (F04 `events.md`, DEC-068/DEC-030 — không namespace `ai://`) | M01 nghe để vẽ lại thành phần `ai` |

## 3. Kiểu TS (sinh tự động — minh họa)
`MaskInit = { type:'linear', p0:[number,number], p1:[number,number] } | { type:'radial', … } | { type:'brush' } | { type:'luminance', … } | { type:'color', … }` · `ComponentInit = MaskInit & { op:'add'|'subtract'|'intersect' }`.

## 4. Quy tắc
- Mọi lỗi là `IpcError` với `messageKey = common.error.<code_snake>` (DEC-011).
- Command thay đổi bị từ chối khi session `readonly` (REQ-P13-06) → `E_SIDECAR_NEWER`/`E_SIDECAR_LOCKED` như P13.
- Không gửi pixel qua JSON (TC-INT-IPC-008): overlay qua `literaw://mask/…`.
