---
id: CHG-0033
title: Duyệt SPEC-U04-before-after-zoom-overlay (đóng câu hỏi mở Q-U04-01..08, đồng bộ hợp đồng, Draft→Approved)
spec: SPEC-U04-before-after-zoom-overlay
status: Approved
owner: Tech Lead
---
# CHG-0033 — Duyệt SPEC-U04-before-after-zoom-overlay (Gate S1/S2)

> Thực hiện theo ủy quyền duyệt của chủ dự án (tiền lệ `8dd2b61` / `CHG-0001`, `CHG-0022`, `CHG-0030`). Toàn bộ câu hỏi mở `Q-U04-01`…`Q-U04-08` trong `specs/features/SPEC-U04-before-after-zoom-overlay/spec.md` được đóng, đối chiếu với mã đã merge (`crates/literaw-app/src/ipc/{events,error,frames,geom}.rs`, `crates/literaw-core/src/{params,geom}/`, `ui/src/lib/ipc/frames.ts`, `ui/vite.config.ts`, `ui/package.json`, `locales/*.json`), các DEC (`DEC-007`, `DEC-010`, `DEC-099`, `DEC-100`, `DEC-162`, `DEC-170`, `DEC-172`, `DEC-175`) và spec đã `Approved` (`SPEC-F02`, `F04`, `P02`, `P10`, `P11`, `M01`, `U01`, `U03`). Sau đó `SPEC-U04` chuyển `Approved` (`spec.md` v0.2, `plan.md` v0.2, `tasks.md` `Active`). Không sửa spec `Approved` nào, không sửa `specs/README.md` hay `06_CONSISTENCY_DECISIONS.md` (đợt đồng bộ sau).

## 1. Quyết định đóng câu hỏi mở (Q-U04-01…08)

| Câu hỏi | Quyết định | Căn cứ & tác động |
|---|---|---|
| **Q-U04-01** (chữ ký `dev_compare_set`) | **`dev_compare_set{sessionId, mode:'off'\|'prepare'\|'show', base:'original'\|'pre_retouch'}`**; core chỉ render khung Trước, UI ghép chia đôi/thanh chia. `dev://preview-frame` thêm `variant` (mặc định `after`) và `roi?` (vùng khung V ở L0; vắng = toàn ảnh). | Đã là `DEC-100`. Payload F04 `events.md` (Approved) chưa có `variant` lẫn vùng ảnh của khung (U04 cần để vẽ tile đúng chỗ) ⇒ T-U04-06 tạo CHG cộng thêm F04, chờ duyệt rồi mới sửa `events.md`/`events.rs`. 05_API_CONTRACTS §5 sửa ở đợt sync. |
| **Q-U04-02** (ranh giới overlay mask) | **M01 sở hữu α R8, chế độ, nút, phím `O`; U04 sở hữu ghép, thẳng hàng, hiệu năng.** | `DEC-100`, M01 Q10 (`CHG-0028`); không cần DEC mới. |
| **Q-U04-03** ("Trước" là gì) | **`defaults_for(loại nguồn)` ⊕ section `geometry` hiện tại; ở Retouch thêm `pre_retouch`** (tham số hiện tại, `retouch`/`heal` về mặc định). Snapshot làm "Trước" hoãn v1.x. | Theo đề xuất spec; `DevelopParams::defaults_for(SourceKind)` đã merge. |
| **Q-U04-04** (lưu theo ảnh) | **Chỉ nhớ trong phiên theo `imageId`** ở 1.0; không ghi sidecar, không thêm cột `index.db`. | Thận trọng: sidecar là dữ liệu chỉnh sửa (Hiến chương 2); U02 Approved không có chỗ; xem lại v1.x qua CHG U02. |
| **Q-U04-05** (`\` giữ hay bật/tắt) | **Giữ `\` = xem nhanh; `Y`/nút = bật/tắt bền.** | `DEC-100`; khớp 01_UX/US-020 và U01 `view.before_after`. FR-028 sửa ở đợt sync. |
| **Q-U04-06** (ngưỡng cháy) | **Khung hiển thị 8-bit: cháy sáng = ≥ 1 kênh = 255, mất tối = mọi kênh = 0**, chung với histogram U03. | `DEC-099`, Q-U03-08 (`CHG-0022`). |
| **Q-U04-07** (độ phủ overlay đỏ) | **0,5·α** theo REQ-M01-21. | M01 Approved; token `--mask-overlay` 45 % → 50 % ở đợt sync 02_DESIGN_SYSTEM. |
| **Q-U04-08** (cạnh nhau vs 1 viewport P11) | **1 viewport/session**: hai khung cùng `ViewTransform`, `dev_set_viewport` gửi `canvasPx` của một khung; khung Trước là generation riêng (`variant:'before'`) trên cùng lưới tile. | Không đổi P11; VRAM thêm trong ngân sách §5 (≤ 64 MB); giữ cờ `compare-side-by-side` làm đường lùi. |

## 2. Đồng bộ với mã đã merge & spec Approved

- **Phím tắt (REQ-U04-22, §6):** U01 `shortcuts.default.json` đã khai báo `view.before_after` (`Backslash`, `global`, tool-leaf `view.compare.before_after`), `view.zoom_toggle` (`KeyZ`, `global`), `view.clipping` (`KeyJ`, `edit`) ⇒ U04 dùng lại, không đăng ký trùng. Bỏ tool-leaf mới `view.compare.peek` (dùng `view.compare.before_after`; `VIEW_KEYS.peek` sửa theo). Hành động mới U04 (phạm vi `edit`/`retouch`/`effects`): `view.compare_split` `KeyY`, `view.compare_orientation` `Shift+KeyY`, `view.zoom_fit` `Ctrl+Digit0`, `view.zoom_actual` `Ctrl+Digit1`, `view.zoom_in` `Ctrl+Equal`, `view.zoom_out` `Ctrl+Minus` — không trùng U01/M01/U03. `Space` và mũi tên là phím cục bộ canvas (khi canvas có focus), không đăng ký toàn cục (tránh nuốt `Space` của nút/slider).
- **`geom_view_map`:** P10 không có command này (chỉ `geom_map_view_to_source`/`…_to_view` theo điểm) ⇒ thành command **U04 sở hữu**, tính O→V (homography phối cảnh + crop/xoay, chính xác bằng 3×3 vì méo ống kính nằm ở S→C) từ `literaw_core::geom`; hiện thực ở T-U04-06 (thêm Depends `T-P10-08`, test `TC-INT-VIEW-003`). T-U04-09 bỏ nhánh "mở CHG P10 và dừng".
- **Vị trí mã Rust:** `crates/literaw-app/src/commands/compare.rs`/`src/events.rs` không tồn tại ⇒ `crates/literaw-app/src/ipc/compare.rs` (+ `ipc/mod.rs`), `ipc/events.rs` (DEC-162); core `crates/literaw-core/src/compare/mod.rs` + khai báo `lib.rs`.
- **Hợp đồng `ipc-view.md`:** lỗi `E_INVALID_ARG{path:'mode'|'base'}` cho giá trị lạ (mã có trong `ErrorCode`); `pre_retouch` khi `retouch`/`heal` mặc định = develop hiện tại (sửa câu "coi như original" mâu thuẫn REQ-U04-12). Khóa cache `pre_retouch` gồm mọi section trừ `retouch`/`heal` ⇒ REQ-U04-13 và plan §2.3 sửa cho khớp `ipc-view.md` §3 (bản cũ nói chỉ vô hiệu khi geometry đổi — sai với `pre_retouch`).
- **Sink F02:** ADR-012/`DEC-175` đã bỏ C1/C2 (`literaw://frame`) ⇒ spike T-U04-01 đo B SharedBuffer vs C3 `Channel`; Depends đổi `T-P11-15` → `T-F02-07` (spike dùng khung tổng hợp, không cần đợi P11).
- **i18n:** `view.zoom.{fill,actual,double,in,out}` (P11 định nghĩa nội dung) chưa có trong `locales/*.json` và không task P11 nào thêm ⇒ T-U04-04 thêm. `guide_anchor` mọi key mới = `03-chinh-sua-co-ban#che-do-su-dung` (anchor có thật); `#truoc-sau-va-phong-to` chỉ là đề xuất cho Content/U06.
- **Không thêm dependency:** `fast-check` không có trong `package.json` ⇒ test tọa độ dùng bảng điểm từ PRNG có seed (plan §4, `canvas-layers.md` §4, T-U04-05).
- **E2E:** đường dẫn theo quy ước U01 `ui/e2e/<khu>/` ⇒ `ui/e2e/canvas/*.spec.ts`, `ui/e2e/fixtures/canvas/**`.
- **`tasks.md`:** 12 task giữ `Todo`, có Depends (id có thật: `T-F02-07`, `T-U01-04`, `T-U01-10`, `T-P11-15`, `T-P02-11`, `T-P10-08`, `T-M01-13`), Files, Routing, Test trước; đồ thị phụ thuộc viết lại cho khớp.

## 3. Rủi ro còn lại

1. **CHG F04 (`variant`, `roi?` của `dev://preview-frame`)** chưa tạo/duyệt ⇒ T-U04-06 dừng ở bước đó; T-U04-03 chạy được với `roi` vắng (= toàn ảnh, đủ cho Fit) nhưng vẽ tile ≥ 100 % cần `roi`.
2. **`dev://preview-frame` chưa có trong `ipc/events.rs`** (P11 T-P11-15 chưa merge) ⇒ U04 Rust phụ thuộc tiến độ P11.
3. **Thư mục canvas:** P11 T-P11-05 đặt `EmbeddedCrossfade.svelte` ở `ui/src/lib/develop/canvas/`, U04 dùng `ui/src/lib/canvas/` (dùng chung Chỉnh sửa/Retouch/Hiệu ứng) — ImageCanvas phải host lớp crossfade của P11; cần thống nhất khi hiện thực.
4. **Hiệu năng chưa đo:** ≤ 6 ms/khung luồng UI, ≥ 55 FPS, `\` ≤ 100 ms là mục tiêu, chưa có số đo (T-U04-01/-11).
5. **Đợt sync tài liệu:** 05_API_CONTRACTS §5, FR-028, token `--mask-overlay`, `06_CONSISTENCY_DECISIONS.md`, `specs/README.md` chưa cập nhật.
