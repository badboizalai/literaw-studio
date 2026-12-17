---
id: PLAN-R07
spec: SPEC-R07
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-R07 (Chỉnh dáng thân)

> Spec ngoài 1.0 (v1.1, Could) — plan giữ Draft; chỉ triển khai sau khi R05 Approved/Implementing và PO chốt Q-16 (đề xuất).

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Guides là toạ độ người dùng xác nhận; keypoint/mask/trường chỉ trong bộ nhớ/cache (REQ-R07-24) |
| 2 Không phá hủy | ✔ | Lớp tham số trong `retouch.layers[]`; không pixel |
| 3 Hiệu năng | ✔ | Lưới 65×129 CPU ≤ 4 ms; gộp vào pass warp R05 (không pass mới) |
| 4 Chính xác | ✔ | CPU f64 tham chiếu, parity ≤ 0,02 px, tham số 0 ⇒ bit-identical |
| 5–6 i18n/Tooltip | ✔ | `retouch.body.*` 4 trường; văn bản trung tính |
| 7.1 Rào chắn | ✔ | Trần tuyệt đối 6/6/5 %; trần ngữ cảnh `body` qua R06 `limit` |
| 7.3 Trước/sau | ✔ | `enabled`, `opacity`, đặt lại; so sánh trước/sau chung (U04) |
| 7.4 Không tự động đổi cơ thể | ✔ | Không auto; preset/sync không mang guides, xác nhận từng ảnh; gate bias vóc dáng + Monk |
| 8 License | ✔ (có điều kiện) | Không model bắt buộc; pose model chỉ khi có dòng ma trận license + LicenseGate (DEC-116 (đề xuất)) |
| 9 Clean-room | ✔ | MLS từ bài báo (dùng chung R05); không đọc mã ứng dụng làm đẹp |
| 10 Test-first | ✔ | Property mô hình/trần/Jacobian/oob viết trước |
| 11 A11y | ✔ | Guide focus được, phím di chuyển, nhãn chữ |
| 12 Ổn định | ✔ | Guides sai/người nghiêng/nhỏ → vô hiệu có lý do |

## 2. Thiết kế
### 2.1 Vị trí
- `literaw-retouch::body::{guides, frame, models, contour, field, caps, metrics}` — CPU f64; dùng lại `literaw-retouch::liquify::{mls, fold, lines}` (R05) qua trait `WarpField`.
- `literaw-gpu::kernels::warp` (R05) — mở rộng uniform để nhận thêm lưới thân (≤ 8) trong cùng pass; không kernel mới.
- `literaw-core::nodes::retouch` (N15): thứ tự `… → R04 → liquify_face → liquify_body → liquify_manual` (DEC-117 (đề xuất)).
- `src-tauri`: `ret_layer_upsert` (`liquify_body`), `ret_get_metrics.bodies[]`, `ret_body_suggest_guides` (đề xuất); UI `ui/src/lib/panels/retouch/BodyPanel.svelte` + overlay guide trong viewer (U04).

```mermaid
flowchart LR
  G[guides người dùng<br/>toạ độ khung O] --> GM[GeomMap P10 → px N15]
  PM[mask person M05] --> CT[lấy biên eo/hông]
  POSE[pose model qua LicenseGate<br/>tùy chọn] -. gợi ý, cần xác nhận .-> G
  GM --> FR[hệ thân ŷ_b, x̂_b, B]
  CT --> FR
  P[tham số waist/hips/legs] --> MD[mô hình slider → d_i]
  FR --> MD --> MLS[MLS similarity ngược<br/>lưới 65×129]
  FACE[elip mặt R05/M03] --> ANC[neo đầu/mặt, bàn chân, khung]
  ANC --> MLS
  MLS --> PL[protect_lines] --> FOLD[Jacobian λ_fold] --> OOB[λ_oob trong khung]
  OOB --> CMP[ghép b_faces∘b_body∘b_manual] --> GPU[warp.wgsl R05 — 1 pass]
  OOB --> MET[BodyMetrics] --> R06[R06]
```

### 2.2 Luồng
- Đặt/kéo guide: lấy biên từ mask (≤ 2 ms) → dựng hệ thân → nếu slider ≠ 0, giải lưới. Guide đổi = 1 entry History khi thả chuột.
- Đổi slider: giải lưới (≤ 4 ms) → kiểm Jacobian trên trường tổng + λ_oob → upload lưới (67 KB) → pass warp chung.
- Mask `person` chưa sẵn (M05 chạy nền): guides tay vẫn dùng được; biên tự cập nhật khi mask tới (không đổi tham số).

### 2.3 Chi tiết
1. **Dải Gauss eo/hông:** điểm điều khiển = 9 mẫu trên mỗi biên trong ±1,5σ quanh đường, σ = 0,25·|y_hip − y_waist| (`body-models.md` §3); ngoài dải là neo → thon cục bộ, không kéo cả thân.
2. **Chân dài:** dịch dọc trục tỉ lệ toạ độ trục giữa hông và mắt cá; dưới mắt cá tịnh tiến cứng; vùng dưới bàn chân tới mép ảnh nén lại (neo ở mép dưới) — nếu bàn chân sát/cắt khung thì bỏ neo mép dưới (nội dung đẩy ra ngoài khung, không cần lấp).
3. **Neo đầu/mặt:** mọi điểm điều khiển trong elip mặt R05 hoặc hộp đầu dùng chung dịch chuyển tịnh tiến của vai-giữa ⇒ R07 không đổi hình dạng mặt.
4. **λ:** λ_eff = min(λ_fold, λ_oob) chỉ nhân dịch chuyển thân; tham số lưu giữ nguyên.
5. **Ghép:** mỗi trường lưu riêng; GPU lấy mẫu tuần tự 3 trường (manual → body → faces) để tính toạ độ nguồn, rồi resample một lần.

### 2.4 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| Pose model bắt buộc (05_RETOUCH §6) | Loại cho v1.1: chưa có dòng ma trận license (Constitution 8.3); chọn guides tay + gợi ý tùy chọn |
| Lấp nền bằng inpainting khi thon eo | Loại: BLK-012, DEC-064; ánh xạ ngược không tạo lỗ, chỉ cần giữ lấy mẫu trong khung |
| Pass warp riêng cho thân | Loại: 2 lần resample làm mềm ảnh, tốn băng thông; gộp vào trường tổng |
| Trường thân theo pixel (lưới 1/8 ảnh) | Loại: phụ thuộc độ phân giải; lưới hệ thân 65×129 đủ mượt |
| TPS toàn cục | Giữ làm so sánh trong spike (như R05); MLS cục bộ hơn với neo dày |

## 3. Contracts
- `contracts/body-models.md` · `contracts/body-warp.md` · `contracts/body_types.rs` · `contracts/body.schema.json`.
- WGSL: mở rộng `WarpUniforms` R05 với `body_count` + mảng mô tả lưới thân (≤ 8) — kiểm offset bằng naga reflect.
- IPC: `ret_layer_upsert` type `liquify_body`; `ret_get_metrics.bodies[]`; `ret_body_suggest_guides` (đề xuất); i18n theo spec §6.2.
- Sidecar: enum `type` thêm `liquify_body` — CHG P13 (đề xuất); thứ tự N15 — CHG R05/P02 (đề xuất) theo DEC-117 (đề xuất).

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | schema, hệ thân + biên, mô hình tuyến tính/trần, u ≡ 0, neo mặt, Jacobian, oob, ghép trường, đường thẳng, scale_to_caps | TC-UNIT-BODY-001…009 |
| Golden | trần trên SYN-BODY + G-BODY, ghép R05+R07, đường nền, tile/preview, bias vóc dáng/Monk | TC-GOLD-BODY-001…005 |
| Integration | sidecar/riêng tư, pose gate, R06 mock, không auto + xác nhận, guides không hợp lệ, tile | TC-INT-BODY-001…006 |
| E2E | đặt guide tay/bàn phím, gợi ý dáng, không gập, xác nhận preset/sync, BAP, i18n/a11y | TC-E2E-BODY-001…006 |
| Perf | giải lưới, lấy biên, frame, export | TC-PERF-BODY-001 |
- **SYN-BODY / SYN-BODY-LINES:** hình người tổng hợp (silhouette tham số: vai, eo, hông, chân; texture tổng hợp; mask chuẩn) trước nền khung cửa/sàn gạch; lưới ô vuông để phát hiện gập. **G-BODY:** chỉ ảnh có model release đa vóc dáng (BLK-002).

## 5. Rollout
- Cờ `retouch_body_v1` (tắt mặc định; bật ở v1.1 khi R05 đạt gate và PO chốt Q-16 (đề xuất)); `retouch_body_pose_suggest` riêng (tắt tới khi có pose model qua LicenseGate).
- Sidecar: lớp mới qua CHG P13 (đề xuất); file 1.0 không có lớp → không migration; bản 1.0 mở sidecar có `liquify_body` → giữ nguyên lớp không hiểu (P13 unknown-preserve), không áp, báo "cần phiên bản mới hơn".
- Đổi hằng số mô hình → tăng `impl_version` N15 + golden mới (người duyệt); trần tuyệt đối chỉ đổi qua CHG.

## 6. Rủi ro & spike
- **Spike 2 ngày (T-R07-02):** dải Gauss σ, mật độ lưới 33×65 / 65×129, neo bàn chân/mép dưới, ảnh lưới + BAP nhanh nội bộ trên SYN-BODY và 10 ảnh release.
- **Pose model:** chỉ đánh giá `dev_only` sau khi Legal/AI Lead thêm dòng ma trận license (Q8); không phân phối.
- **FTO (Q6):** trait `WarpField` giữ phương án TPS.
- **Dữ liệu (BLK-002):** cần buổi chụp toàn thân có release đa vóc dáng trước gate bias.
