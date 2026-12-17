# Hợp đồng — IPC & sự kiện rào chắn (SPEC-R06)

> Lệnh Tauri sinh qua `tauri-specta` (không viết tay kiểu TS). Payload không chứa pixel, toạ độ landmark hay số đo màu tuyệt đối của da ngoài các số đã có trong `SkinMetrics`.

## 1. Lệnh
| Lệnh | Vào | Ra | Ghi chú |
|---|---|---|---|
| `guard_list` | `{ image_id }` | `{ warnings: Warning[], meter: { face_id, bars: MeterBars, plastic }[], context: ResolvedContext }` | dùng trạng thái đánh giá mới nhất |
| `guard_action` | `{ image_id, rule, face_id?, action, preview: bool }` | `{ diff: { path, from, to }[], history_id? }` | `preview = true` chỉ trả diff; `false` áp một bước lịch sử (nhãn `history.guard.*`) |
| `guard_dismiss` | `{ image_id, rule, face_id?, severity }` | `{}` | ghi `guard.dismissed` (đề xuất, CHG P13) |
| `guard_apply_full` | `{ image_id, report_id }` | `{ history_id }` | áp `requested` của `LimitReport` như `manual` |
| `ctx_resolve` | `{ context_id }` | `{ context: ResolvedContext, issues: string[] }` | dùng bởi L04/L01 |
| `ret_get_metrics` (mở rộng R01) | — | thêm `plastic`, `level` | REQ-R06-23 |

## 2. Sự kiện
- `dev://guard-changed` `{ image_id, warnings: Warning[], new_rules: Rule[] }` — phát sau khi thả control (§3 guardrail-rules) hoặc khi đổi ngữ cảnh/mặt.
- `dev://guard-meter` `{ image_id, face_id, bars, plastic }` — phát khi số đo đổi, kể cả lúc kéo (≤ 1 lần / 150 ms).
- `dev://guard-limit` `{ image_id, report_id, report: LimitReport }` — khi `limit()` giữ lại ≥ 1 tham số.

## 3. Nội bộ (Rust, không qua IPC)
- `GuardrailEngine::limit(source, requested, ctx, caps)` — gọi bởi `ret_apply_auto` (R01–R04), L01 (preset/Amount), U08 (sync/batch), hành động `natural`.
- `GuardrailEngine::evaluate` — gọi bởi điều phối retouch sau mỗi lần số đo đổi (debounce 150 ms).

## 4. Sidecar (đề xuất — cần CHG cho SPEC-P13)
```json
"guard": { "dismissed": [ { "rule": "G01", "face_ref": { "faceId": 0, "bboxNorm": [0.31, 0.22, 0.18, 0.24] }, "severity": "yellow" } ] }
```
Không lưu cảnh báo đang hoạt động (tính lại khi mở). Thiếu mục ⇒ rỗng.
