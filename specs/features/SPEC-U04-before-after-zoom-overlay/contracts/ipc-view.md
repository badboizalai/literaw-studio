# IPC cho canvas, so sánh trước/sau — SPEC-U04

| Mục | Nội dung |
|---|---|
| Mục đích | Command/event core ↔ canvas cho viewport, khung "Trước", overlay mask |
| Trạng thái | Draft — thay đổi cộng thêm so với `docs/07-engineering/05_API_CONTRACTS.md` §5, chờ Q-U04-01 |
| Liên quan | SPEC-F04 (events.md, binary-frames.md), SPEC-P11 (`dev_set_viewport`), SPEC-M01 (`ipc-mask.md`), SPEC-P10 (`GeomMap`) |

## 1. Command
| Command | Params | Return | Lỗi | Ghi chú |
|---|---|---|---|---|
| `dev_set_viewport` | `{sessionId, x, y, w, h, zoom, canvasPx:{w,h}, quality:'interactive'\|'settled'}` | `void` | `E_NOT_FOUND` | P11 sở hữu; UI gửi ≤ 1/khung, `settled` sau 120 ms dừng |
| `dev_compare_set` **(chữ ký mới)** | `{sessionId, mode:'off'\|'prepare'\|'show', base:'original'\|'pre_retouch'}` | `void` | `E_NOT_FOUND`, `E_INVALID_ARG` (`pre_retouch` khi không có section retouch → coi như original, không lỗi) | `prepare` = render nền ưu tiên thấp; `show` = cần khung Trước ngay (giữ `\`, chia đôi, cạnh nhau); `off` = giải phóng texture Trước |
| `mask_get_overlay` | `{sessionId, maskId}` | URL `literaw://mask/{sessionId}/{maskId}?v=<paramsVersion>` | `E_NOT_FOUND` | M01 sở hữu |
| `geom_view_map` (P10, nếu chưa có — đề xuất) | `{sessionId}` | `{o_to_v: [f32;9], crop:{x,y,w,h}, version}` | | dùng để thẳng hàng mask (khung O) với ảnh hiển thị (khung V) |

Tương thích ngược: chữ ký cũ `{mode:'before'|'split', splitAt}` chưa được hiện thực ở bất kỳ spec nào → thay thế trực tiếp khi cập nhật 05_API_CONTRACTS (không cần migration).

## 2. Event
| Event | Thay đổi | Ghi chú |
|---|---|---|
| `dev://preview-frame` | thêm `variant: 'after' \| 'before'` (mặc định `after` nếu thiếu — cộng thêm, DEC-028) | khung Before dùng chung `gen` của generation Trước riêng; UI lọc gen theo từng variant |
| `dev://degraded` | không đổi | canvas giữ khung cuối |

## 3. Quy tắc
- Không gửi pixel qua JSON (TC-INT-IPC-008); khung qua sink F02, mask qua `literaw://mask`.
- Khung Before SHALL không làm thay đổi `paramsVersion`, không tạo History, không ghi sidecar.
- Cache Before vô hiệu chỉ khi đổi: viewport/level, `base`, `params_hash(geometry)`, (`pre_retouch`) `params_hash(non-retouch sections)`.
