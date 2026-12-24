# IPC & sự kiện — SPEC-M04

> Trạng thái: Approved (CHG-0052). tauri-specta, payload camelCase, lỗi `IpcError` + `common.error.<code_snake>` (DEC-011); không mã lỗi mới, không event mới.

## 1. Commands (đối chiếu `05_API_CONTRACTS.md` §6–7)
| Command | Input | Output | Lỗi | Thay đổi |
|---|---|---|---|---|
| `mask_ai_generate` | `{sessionId, task:'face_parts'\|'person', options:{classes?: MaskClass[] /*≤ 16*/, faceRef?:{faceId, bboxNorm}}}` | `{jobId}` ≤ 20 ms (JobKind `ai`), hoặc khi có cache: `{maskId, paramsVersion, classes, missing, capability, lowConfidence}` | `E_MODEL_REQUIRED`, `E_MODEL_INTEGRITY`, `E_NO_FACE` (face_parts), `E_NOT_FOUND` (faceRef không ghép được), `E_AI_FAILED`, `E_CANCELLED` | `task` thêm `face_parts`; `classes` theo `MaskClass` snake_case; số mặt lấy từ param `ai.parsing.max_parse_faces`, không có option riêng |
| `ai_parsing_capability` | `{}` | `{capability:'full'\|'reduced'\|'basic'\|'none', missing:string[] /*lớp không có*/, reason?: 'license_gate'\|'model_absent'\|'runtime'}` | – | mới — UI hiển thị tính năng bị tắt |
- Mask chỉ được tạo (1 entry History `mask_add`, qua đường tạo mask của M01) khi có kết quả; job lỗi/hủy không để lại mask. Thiếu `faceRef` với `face_parts` → mặt lớn nhất; `person` bỏ qua `faceRef`. Lớp không có ở cấp hiện tại nằm trong `missing`; không còn lớp nào → `E_MODEL_REQUIRED`.
- UI biết bộ phận nào dùng được qua `ai_parsing_capability`; không mở rộng `ret_analyze_faces` (M03 Approved).
- `MaskClass` dạng snake_case: `face_skin, body_skin, neck, skin_all, hair, clothes, others, person, eye_l, eye_r, iris_l, iris_r, sclera_l, sclera_r, brow_l, brow_r, lip_upper, lip_lower, mouth_inner, teeth, under_eye_l, under_eye_r, nostrils`. UI nhóm "Mắt" = eye_l ∪ eye_r, v.v.
- Không trả pixel qua JSON. Overlay mask (M01, phím O) lấy qua `literaw://mask/…` của M01 — M04 chỉ cung cấp `mask_at` (A04).

## 2. Events (chỉ dùng `job://*` của F04 — DEC-030, DEC-068)
| Event | Payload | Ghi chú |
|---|---|---|
| `job://progress` `kind:'ai'` | F04 `{jobId, kind, done, total, current}` với `current` = `'multiclass'\|'polygon'\|'refine'` | không trường mới |
| `job://done` | `{jobId, summary}` với `summary = {kind:'ai.mask', sessionId, maskId?, paramsVersion, task, classes, missing, capability, lowConfidence}` | ≤ 16 KB. M01 nghe `summary.kind = "ai.mask"` để vẽ lại (REQ-M01-13); vắng `maskId` = A03 tính lại nền (cache trống, `FaceSet` đổi) → vẽ lại mọi thành phần `ai` của phiên |
| `job://failed` / `job://cancelled` | F04 | lỗi theo §3 |
- `JobKind` là tập đóng (REQ-F04-21) và `job://done` không có trường `kind`, nên "kind = ai.mask" của DEC-068 nằm trong `summary.kind`.

## 3. Mapping lỗi
| ParseError | ErrorCode | messageKey | params |
|---|---|---|---|
| Ai (model thiếu/sai/gate/runtime) | `E_MODEL_REQUIRED` / `E_MODEL_INTEGRITY` / `E_AI_FAILED` | `common.error.*` (DEC-011) | `reason` |
| NoFace | `E_NO_FACE` | `common.error.no_face` | – |
| Cancelled | `E_CANCELLED` | `common.error.cancelled` | – |
| BadCache | (nội bộ → tính lại) | – | – |

## 4. Sidecar
Xem `mask-format.md` §6 (tham chiếu, không pixel; spec Q9).

## 5. i18n
Key `edit.mask.person_*` (4 trường), `common.mask.ai_capability_{full,reduced,basic,none}`, `common.mask.ai_low_confidence` (spec §6). Thông điệp cấp Reduced ví dụ (vi): "Chưa tách được tóc và quần áo. Mask da dựa trên màu da của khuôn mặt." — en tương đương, cùng PR.
