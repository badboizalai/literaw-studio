# IPC & vòng đời mask AI — SPEC-M05

| Mục | Nội dung |
|---|---|
| Mục đích | Mở rộng `mask_ai_generate` (M04 `ipc-parsing.md`) cho task subject/sky/person_seg; event; tham chiếu sidecar |
| Trạng thái | Draft. Lỗi theo F04 (không mã mới); event theo DEC-030 + `ai://mask-ready` của M04 (spec Q6) |

## 1. Command
| Command | Input | Output | Lỗi |
|---|---|---|---|
| `mask_ai_generate` | `{sessionId, task:'subject'|'sky'|'person_seg'|'background', options?:{forceClassic?:boolean}, targetMaskId?, op?:'add'|'subtract'|'intersect'}` | `{maskId, jobId|null, fromCache:boolean}` ≤ 50 ms | `E_MODEL_REQUIRED{modelId}`, `E_AI_FAILED`, `E_NOT_FOUND` |
| `mask_ai_regenerate` | `{sessionId, maskId}` | `{jobId}` | như trên |
| `job_cancel` (F04) | `{jobId}` | — | — |
- `background` = mask mới có thành phần `ai{task:'subject'}` với `invert:true` (không có plane riêng).
- `targetMaskId` + `op`: thêm thành phần `ai` vào mask có sẵn (Thêm/Trừ/Giao — M01 REQ-M01-10).
- Mỗi lệnh tạo **1** entry History (`common.history.mask_add` / `mask_edit`); việc plane sẵn sàng sau đó **không** tạo entry.

## 2. Event
| Event | Payload | Ghi chú |
|---|---|---|
| `job://progress` | F04 + `{kind:'ai_seg', phase:'person'|'subject'|'sky'|'refine', pct}` | ≤ 10/s |
| `job://done` / `job://failed` / `job://cancelled` | F04 | terminal |
| `ai://mask-ready` | `{sessionId, version, maskId, task, classes, capability:'model'|'classic', lowConfidence, suggestion, fromCache, regenerated}` | định nghĩa M04, thêm `suggestion`, `regenerated` |
| `ai://runtime-changed` | M02 | CPU fallback |

## 3. Sidecar (thành phần `ai`, M01 `mask.schema.json#/$defs/ai_ref`)
```json
{ "id": "m4", "name_key": "edit.mask.sky.label", "type": "ai",
  "ai": { "task": "sky", "classes": ["sky"], "model": "classic-sky@1", "maskset_hash": "blake3:9a41…" },
  "components": [ { "cid": "c1", "op": "subtract", "type": "brush", "strokes": [ { "r": 0.02, "feather": 0.6, "flow": 1, "density": 1, "pts": "lrs1:…" } ] } ],
  "adjust": { "exposure": -0.5, "saturation": 10 } }
```
- `model` = `id@version` khớp lock (DEC-001) hoặc `classic-<thuật toán>@<impl_version>` cho đường cổ điển.
- Mở trên máy khác/cache trống → tính lại (REQ-M05-10); `maskset_hash` khác → dùng kết quả mới, `regenerated:true` nếu `model` khác.

## 4. Máy trạng thái (UI)
`pending → ready | unavailable | failed`; `ready → pending` (regenerate, đổi orientation/lens profile — đổi `analysis_ctx_hash`); `unavailable → pending` (sau khi tải model). Chi tiết bảng ở plan §2.2.
