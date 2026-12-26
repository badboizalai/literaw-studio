# IPC và vòng đời mask AI — SPEC-M05

**Approved (CHG-0074).** Mở rộng `mask_ai_generate` của M04 tại `crates/literaw-app/src/ipc/mask_ai.rs`. Dùng camelCase, tauri-specta và F04. Kết quả có hai dạng như M04.

## 1. Command

| Command | Input M05 | Output |
|---|---|---|
| `mask_ai_generate` | `{sessionId, task:'subject'\|'sky'\|'background'}` hoặc `{sessionId, task:'person', options:{classes:['person']}}` | Job nền `{jobId}` ≤ 20 ms; cache hit `{maskId, paramsVersion, classes, missing, capability, lowConfidence, suggestion}` ≤ 50 ms |
| `job_cancel` (F04) | `{jobId}` | Kết quả F04, terminal `job://cancelled` nếu dừng |

- `task:'person'` yêu cầu duy nhất lớp `person` dùng A05. Giữ đường M04 của `face_parts` và các lựa chọn lớp người khác. `person_seg` chỉ là tên thuật toán trong các tài liệu cũ, lưu và truyền `person` theo P13/M04.
- `background` dùng khóa và plane của `subject`; chỉ tạo khi có chủ thể hợp lệ. Mask mới lưu `type:"ai"`, `ai.task:"subject"`, `invert:true` cấp mask, `name_key:"edit.mask.background.label"`. Giữ nhãn gợi ý khi đảo một gợi ý.
- Kiểm quyền ghi và giới hạn mask theo M01/P13. Tạo mask qua đường M01 sau khi có kết quả, với một entry `common.history.mask_add`; dùng command M01 để kết hợp/sửa (`common.history.mask_edit`). Hủy/lỗi trước khi có kết quả không để lại mask mới, và không ghi History khi tái tạo tự động. Với nền đã lưu, đường render phải giữ hiệu lực bằng 0 khi nguồn chủ thể pending/unavailable thay vì đảo α rỗng thành toàn ảnh.
- Kết quả M05 dùng `classes` của `MaskClass`, `missing:[]` khi thành công, `capability:"reduced"` cho Segmenter, `"basic"` cho cổ điển. `suggestion` theo gate chất lượng và confidence của spec. Overlay qua `literaw://mask/…` (M01).

## 2. Events

| Event | Payload |
|---|---|
| `job://progress` | F04 `{jobId, kind:'ai', done, total, etaS, current}`, ≤ 10/s; `current` có thể là mã stage `person, subject, sky, refine` theo quy ước M04 |
| `job://done` | F04 `{jobId, summary}`, trong đó `summary = {kind:'ai.mask', sessionId, maskId?, paramsVersion, task, classes, missing, capability, lowConfidence, suggestion, regenerated}` |
| `job://failed` / `job://cancelled` | F04, mỗi job có đúng một terminal |
| `ai://runtime-changed` | Event M02 hiện có, chỉ phát khi provider thay đổi; `reason:"cpu_fallback"` khi chuyển CPU do lỗi |

`summary.task` là tác vụ yêu cầu khi tạo và tác vụ chuẩn hóa trong sidecar khi tái tạo; `regenerated` đánh dấu bản model/thuật toán đã đổi. Cache hit đồng bộ dùng output của command. UI theo `jobId` trong lúc tính và dùng `paramsVersion` theo M04 để tránh ghi đè bằng kết quả cũ.

## 3. Lỗi

| Điều kiện | `IpcError.code` | `messageKey` |
|---|---|---|
| Model qua gate nhưng tệp chưa có | `E_MODEL_REQUIRED` (`modelId`, `sizeMb` như M02) | `common.error.model_required` |
| Model hoặc lock sai | `E_MODEL_INTEGRITY` | `common.error.model_integrity` |
| Gate từ chối, thu hồi, hoặc lỗi runtime sau fallback | `E_AI_FAILED` (`reason` theo M02) | `common.error.ai_failed` |
| Hủy | `E_CANCELLED` khi trả lỗi trực tiếp, terminal theo F04 nếu là job | `common.error.cancelled` |
| Phiên hoặc mask đã mất | `E_NOT_FOUND` | `common.error.not_found` |
| Tham số sai hoặc quá giới hạn | `E_INVALID_ARG` | `common.error.invalid_arg` |

Phiên chỉ đọc/khóa dùng lỗi sidecar của M01/P13. Tải model chỉ theo luồng đồng ý của M02.

## 4. Tham chiếu trong `masks[]` của sidecar v3

```json
{
  "id": "m4",
  "name_key": "edit.mask.sky.label",
  "type": "ai",
  "ai": {
    "task": "sky",
    "classes": ["sky"],
    "model": "classic@1",
    "capability": "lite",
    "maskset_hash": "blake3:9a41"
  },
  "adjust": { "exposure": -0.5, "saturation": 10 }
}
```

- `task` là `person`, `subject` hoặc `sky`; `model` lấy `id@version` từ lock hoặc `classic@<impl_version>` theo `AiRef` của M01. Dùng lớp/task để phân biệt các đường cổ điển. `capability:"lite"` là giá trị P13 cho Reduced/Basic. `face_ref` vắng theo DEC-151. `maskset_hash` nếu có phải là digest đầy đủ dạng `blake3:<hex>` (ví dụ trên rút gọn).
- Định dạng theo P13 `sidecar.schema.json#/$defs/ai_mask_ref`, M01 `mask.schema.json#/$defs/AiRef` và P02 `params.schema.json#/$defs/mask_envelope`. `AiRef` merged còn thiếu `capability`; phần ghi mask phụ thuộc CHG M01 do T-M04-10 theo dõi.
- Mở lại khi cache trống hoặc ngữ cảnh A01 đổi thì tái tạo với model hiện hành đủ điều kiện. Reference `person` lớp duy nhất `person` từ Segmenter dùng A05 khi phải tái tạo; đường tham chiếu các lớp M04 khác giữ theo M04. Cập nhật tham chiếu sau thành công, giữ các chỉnh tay, bỏ kết quả nếu job đã hủy hoặc tham chiếu đã bị thay thế. Có thể render cache đã lưu theo REQ-M02-19 khi chưa có kết quả thay thế.
