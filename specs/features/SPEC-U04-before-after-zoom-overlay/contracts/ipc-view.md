# IPC cho canvas, so sánh trước/sau — SPEC-U04

| Mục | Nội dung |
|---|---|
| Mục đích | Command/event core ↔ canvas cho viewport, khung "Trước", overlay mask |
| Trạng thái | Approved (CHG-0033, DEC-100) — thay đổi cộng thêm so với `docs/07-engineering/05_API_CONTRACTS.md` §5 (cập nhật ở đợt sync tài liệu) |
| Liên quan | SPEC-F04 (events.md, binary-frames.md), SPEC-P11 (`dev_set_viewport`), SPEC-M01 (`ipc-mask.md`), SPEC-P10 (`GeomMap`) |
| Vị trí mã | `crates/literaw-app/src/ipc/compare.rs` (khai báo ở `ipc/mod.rs`; `pub` command theo DEC-162), `crates/literaw-core/src/compare/mod.rs`; kiểu TS sinh bởi tauri-specta |

## 1. Command
| Command | Params | Return | Lỗi | Ghi chú |
|---|---|---|---|---|
| `dev_set_viewport` | `{sessionId, x, y, w, h, zoom, canvasPx:{w,h}, quality:'interactive'\|'settled'}` | `void` | `E_NOT_FOUND` | P11 sở hữu; UI gửi ≤ 1/khung, `settled` sau 120 ms dừng |
| `dev_compare_set` **(chữ ký mới)** | `{sessionId, mode:'off'\|'prepare'\|'show', base:'original'\|'pre_retouch'}` | `void` | `E_NOT_FOUND` (session lạ), `E_INVALID_ARG{path:'mode'\|'base'}` (giá trị lạ) | `pre_retouch` khi `retouch`/`heal` đều mặc định ⇒ khung Trước = develop hiện tại (không lỗi); `prepare` = render nền ưu tiên thấp; `show` = cần khung Trước ngay (giữ `\`, chia đôi, cạnh nhau); `off` = giải phóng texture Trước |
| `mask_get_overlay` | `{sessionId, maskId}` | URL `literaw://mask/{sessionId}/{maskId}?v=<paramsVersion>` | `E_NOT_FOUND` | M01 sở hữu |
| `geom_view_map` (**U04 sở hữu**, CHG-0033) | `{sessionId}` | `{o_to_v: [f32;9], crop:{x,y,w,h}, version}` | `E_NOT_FOUND`, `E_INVALID_STATE` (ảnh chưa decode xong; CHG-0046) | P10 chỉ có ánh xạ điểm (`geom_map_view_to_source`/`…_to_view`); O→P→V là homography (phối cảnh) + crop/xoay nên một ma trận 3×3 chuẩn hóa là chính xác (méo ống kính ở S→C, trước khung O). Tính từ `literaw_core::geom` (`perspective_homography`, `CropRect`), không đổi spec P10; `version` = `paramsVersion`; dùng để thẳng hàng mask (khung O) và khung P cho Crop |

Tương thích ngược: chữ ký cũ `{mode:'before'|'split', splitAt}` chưa được hiện thực ở bất kỳ spec nào → thay thế trực tiếp khi cập nhật 05_API_CONTRACTS (không cần migration).

## 2. Event
| Event | Thay đổi | Ghi chú |
|---|---|---|
| `dev://preview-frame` | thêm `variant: 'after' \| 'before'` (mặc định `after` nếu thiếu) và `roi?: {x,y,w,h}` (vùng khung V, px L0, mà khung phủ; vắng = toàn ảnh) — cộng thêm vào payload F04 `{sessionId, gen, slot, w, h, version, level, final}` | CHG-0044 (F04), CHG-0046: `gen` là một bộ đếm chung mỗi phiên cho cả hai `variant`; UI chỉ bỏ khung có `gen` nhỏ hơn `gen` cuối của cùng `variant` |
| `dev://degraded` | không đổi | canvas giữ khung cuối |

## 3. Quy tắc
- Không gửi pixel qua JSON (TC-INT-IPC-008); khung qua sink F02, mask qua `literaw://mask`.
- Khung Before SHALL không làm thay đổi `paramsVersion`, không tạo History, không ghi sidecar.
- Cache Before vô hiệu chỉ khi đổi: viewport/level, `base`, `params_hash(geometry)`, (`pre_retouch`) `params_hash(non-retouch sections)` — `params_hash(p, sections)` của `literaw_core::params` (đã merge).
- Cạnh nhau (Q-U04-08): 1 viewport/session; `canvasPx` = kích thước một khung; Before là generation riêng trên cùng lưới tile.
