# IPC & sự kiện — SPEC-M04

## 1. Commands (đối chiếu `05_API_CONTRACTS.md` §6–7)
| Command | Input | Output | Lỗi | Thay đổi |
|---|---|---|---|---|
| `mask_ai_generate` | `{sessionId, task:'face_parts'\|'person', options:{classes?: MaskClass[], faceRef?:{faceId, bboxNorm}, maxParseFaces?}}` | `{jobId}` hoặc (cache) `{maskId, classes, capability, lowConfidence}` | `E_MODEL_REQUIRED`, `E_NO_FACE` (face_parts), `E_AI_FAILED`, `E_CANCELLED` | `task` thêm `face_parts`/`person` (thay `'person'` chung chung); `classes` theo `MaskClass` snake_case |
| `ai_parsing_capability` | `{}` | `{capability:'full'\|'reduced'\|'basic'\|'none', missing:string[] /*lớp không có*/, reason?: 'license_gate'\|'model_absent'\|'runtime'}` | – | mới — UI hiển thị tính năng bị tắt |
| `ret_analyze_faces` (M03) | | thêm `parts:{faceSkin, eyes, brows, lips, teeth, hair, underEye}: boolean` theo cấp + `lowConfidence` | | khớp `05_API_CONTRACTS` §7 `parts` |
- `MaskClass` dạng snake_case: `face_skin, body_skin, neck, skin_all, hair, clothes, others, person, eye_l, eye_r, iris_l, iris_r, sclera_l, sclera_r, brow_l, brow_r, lip_upper, lip_lower, mouth_inner, teeth, under_eye_l, under_eye_r, nostrils`. UI nhóm "Mắt" = eye_l ∪ eye_r, v.v.
- Không trả pixel qua JSON. Overlay mask (M01, phím O) lấy qua kênh nhị phân hiện có của M01 (R8 tile) — M04 chỉ cung cấp `mask_at` (A04).

## 2. Events
| Event | Payload | Ghi chú |
|---|---|---|
| `ai://mask-ready` | `{sessionId, version, maskId, task, classes, capability, lowConfidence:boolean, fromCache:boolean}` | ≤ 16 KB; `version` = paramsVersion (REQ-F04-07) |
| `job://progress` `kind:'ai_parse'` | `{phase:'multiclass'\|'polygon'\|'refine', pct}` | thay `ai://progress` của 05_API_CONTRACTS §7 cho job (Q13 M02) |

## 3. Mapping lỗi
| ParseError | ErrorCode | messageKey | params |
|---|---|---|---|
| Ai (model thiếu/sai/gate/runtime) | `E_MODEL_REQUIRED` / `E_MODEL_INTEGRITY` / `E_AI_FAILED` | `common.error.*` (DEC-011) | `reason` |
| NoFace | `E_NO_FACE` | `common.error.no_face` | – |
| Cancelled | `E_CANCELLED` | `common.error.cancelled` | – |
| BadCache | (nội bộ → tính lại) | – | – |

## 4. Sidecar
Xem `mask-format.md` §6 (tham chiếu, không pixel; CHG P13/M01 — spec Q9).

## 5. i18n
Key `edit.mask.person_*`, `edit.mask.ai_capability.*`, `edit.mask.ai_low_confidence` (spec §6). Thông điệp cấp năng lực ví dụ (vi): "Chế độ cơ bản: chưa tách được tóc và quần áo. Mask da dựa trên màu da của khuôn mặt." — en tương đương, cùng PR.
