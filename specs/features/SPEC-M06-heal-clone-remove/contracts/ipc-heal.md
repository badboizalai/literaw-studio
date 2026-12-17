# IPC — SPEC-M06 Heal / Clone / Remove (Draft)

> Command qua `tauri-specta` (không viết tay kiểu TS). Lỗi theo bảng F04: `E_INVALID_ARG`, `E_NOT_FOUND`, `E_MODEL_REQUIRED`, `E_AI_FAILED`, `E_CANCELLED`, `E_OOM`, `E_SIDECAR_*`. Toạ độ đầu vào từ UI là **toạ độ view** (`viewPt`); core ánh xạ view→O bằng `GeomMap` (REQ-P10-15) và lưu khung O chuẩn hóa. Thay thế `ret_heal_spot` / `ret_blemish_apply{engine}` trong `05_API_CONTRACTS` (cần CHG — SPEC-M06 Q10).

## 1. Command
| Command | Input | Output | History | Ghi chú |
|---|---|---|---|---|
| `heal_add` | `{sessionId, mode:'heal'\|'clone', viewPt, r, feather?, opacity?, sourceViewPt?}` | `{opId, source:{offset, picked}, roi}` | 1 entry `common.history.retouch_apply` | Không có `sourceViewPt` → chọn nguồn tự động (REQ-M06-03) |
| `heal_stroke_begin` | `{sessionId, mode, r, feather?, engine?}` | `{strokeId}` | — | Dùng bộ thu nét M01 (`lrs1`) |
| `heal_stroke_append` | `{strokeId, viewPts:[{x,y,p?}]}` | `{}` | — | Gộp ≤ 120 Hz; core giảm điểm RDP 0,25 px |
| `heal_stroke_end` | `{strokeId}` | `{opId, roi, jobId?}` | 1 entry | `remove` → job nền (REQ-M06-11) |
| `heal_stroke_cancel` | `{strokeId}` | `{}` | — | |
| `heal_update` | `{sessionId, opId, patch:{viewPt?, r?, feather?, opacity?, enabled?, sourceViewPt?, engine?}}` | `{roi}` | coalesce `heal:<opId>` (800 ms) | Kéo handle (REQ-M06-15) |
| `heal_pick_again` | `{sessionId, opId}` | `{source}` | 1 entry | Ứng viên tốt kế tiếp (loại offset hiện tại) — tất định |
| `heal_remove_op` | `{sessionId, opId}` | `{}` | 1 entry | |
| `heal_clear_all` | `{sessionId}` | `{removed}` | 1 entry | |
| `heal_list` | `{sessionId}` | `{ops: HealOpView[]}` | — | `HealOpView` = HealOp + toạ độ view + `state: 'preview'\|'settled'\|'computing'\|'failed'` |
| `heal_set_visualize` | `{sessionId, on, threshold?}` | `{}` | — | Chỉ preview (REQ-M06-17) |
| `heal_engine_status` | `{}` | `{ai: 'available'\|'missing'\|'gated'\|'revoked', modelRef?}` | — | UI dùng để đổi nhãn "Xóa AI" (Constitution 7.2) |

## 2. Event
| Event | Payload | Khi |
|---|---|---|
| `job://progress` | `{jobId, kind:'heal_remove'\|'heal_patch', progress, stage}` | Job vá L0 (DEC-030) |
| `job://done` / `job://failed` | `{jobId, opId, resolvedEngine?, error?}` | Kết thúc job |
| `dev://heal-state` | `{sessionId, opId, state}` | Đổi trạng thái preview/settled |

## 3. Lỗi đặc thù (`E_INVALID_ARG.reason`)
`radius_out_of_range`, `region_too_large` (bbox remove > 25 % ảnh), `too_many_ops` (`max: 1000`), `source_outside_image`, `stroke_budget` (ngân sách M01), `mode_engine_mismatch`. `E_AI_FAILED.reason`: `license_gate`, `inference`, `vram`. `E_MODEL_REQUIRED{modelId}` khi `engine:'ai'` tường minh mà model chưa có.

## 4. Node & sidecar (cần CHG — không sửa ở spec này)
- **N04R** (CHG-006, REQ-P02-40/-41): giữa N04N (NR cổ điển, DEC-054/CHG-005) và N05 WB; `NodeKind::Mixed`; tham số = `heal.ops[]` (canonical JSON) + `impl_version`. Regex NodeId P02 `^(N\d{2}[DNR]?|A\d{2})$`.
- **Sidecar P13:** section gốc `heal` theo `heal.schema.json`; tài liệu không có `heal` ≡ `{ops:[]}`; JSON Patch History trên `/heal/ops/<i>`.
