---
id: PLAN-R05
spec: SPEC-R05
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-R05 (Liquify theo khuôn mặt)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Landmark/trường/embedding chỉ trong bộ nhớ; sidecar chỉ tham số (REQ-R05-01, REQ-R05-26) |
| 2 Không phá hủy | ✔ | Lớp tham số; liquify tay là lưới delta, không pixel |
| 3 Hiệu năng | ✔ | MLS trên lưới 65² (≤ 3 ms CPU), warp 1 pass GPU; đường thẳng cache theo ảnh |
| 4 Chính xác | ✔ | CPU f64 tham chiếu, parity trường ≤ 0,02 px, khả nghịch ≤ 0,3 px, identity bit-exact |
| 5–6 i18n/Tooltip | ✔ | `retouch.liquify.*` 4 trường; trạng thái "đã giới hạn" bằng văn bản |
| 7.1 Rào chắn | ✔ | Trần tuyệt đối, trần level cho nguồn tự động, bộ giữ hình học |
| 7.3 Trước/sau | ✔ | `enabled`, `opacity` (nhân λ), đặt lại từng slider/mặt |
| 7.4 Không tự động đổi mặt | ✔ | `ret_apply_auto` không tạo liquify; preset/sync cần xác nhận (REQ-R05-11); gate Monk |
| 8 License | ✔ | Không model bắt buộc; embedding tùy chọn chỉ khi qua LicenseGate; không mã LSD (AGPL) |
| 9 Clean-room | ✔ | MLS (Schaefer 2006), Procrustes, Canny/Hough từ bài báo |
| 10 Test-first | ✔ | Property MLS/Jacobian/Procrustes viết trước |
| 11 A11y | ✔ | Bàn phím, aria-valuetext, overlay có nhãn |
| 12 Ổn định | ✔ | Mặt nghiêng/nhỏ/unbound → vô hiệu có lý do; không panic |

## 2. Thiết kế
### 2.1 Vị trí
- `literaw-retouch::liquify::{frame, models, mls, field, fold, identity, lines, manual, metrics, caps}` — CPU (f64 MLS, rayon theo mặt).
- `literaw-gpu::kernels::warp::{warp.wgsl, manual_dab.wgsl}` — B-spline trường + Lanczos2/bilinear lấy mẫu, cập nhật lưới tay.
- `literaw-core::nodes::retouch` (N15): R05 luôn cuối (DEC-074); landmark qua `FaceSet` (M03) + `GeomMap` (P10); mask `person` (M04/M05) cho đường nền.
- `src-tauri`: `ret_layer_upsert` (type mới), `ret_get_metrics`, `ret_liquify_brush` (đề xuất), xác nhận preset/sync; UI `ui/src/lib/panels/retouch/LiquifyPanel.svelte`, overlay trong viewer (U04).

```mermaid
flowchart LR
  FS[FaceSet M03 landmark] --> GM[GeomMap⁻¹ P10 → px N15]
  GM --> FR[hệ mặt c, x̂, ŷ, W, H, I]
  P[tham số liquify_face] --> MD[mô hình slider → d_i]
  FR --> MD --> MLS[MLS similarity ngược<br/>lưới 65² f64]
  LN[đoạn thẳng nền cache<br/>Canny+Hough, trừ person] --> PL[protect_lines ω]
  MLS --> PL --> FOLD[Jacobian → λ_fold]
  FOLD --> ID[Procrustes id_drift → λ_id]
  ID --> GPU[warp.wgsl: B-spline + Lanczos2]
  MAN[liquify_manual U_m] --> GPU
  GPU --> OUT[N16]
  ID --> MET[LiquifyMetrics] --> R06[R06]
```

### 2.2 Luồng
- Đổi slider: CPU dựng điều khiển + giải lưới (≤ 3 ms) → kiểm Jacobian/identity (≤ 1 ms) → upload lưới (34 KB) → GPU warp. Kéo: song tuyến; thả (200 ms yên): Lanczos2.
- Lần đầu mở ảnh có liquify: chờ `FaceSet` (cache) + đường thẳng (≤ 40 ms, nền); tới khi có, R05 không áp (frame trước đó) — tránh nhấp nháy.
- Liquify tay: dab qua kênh nhị phân → compute shader cập nhật U_m trên GPU + bản CPU đồng bộ khi thả chuột (một nét = một entry history; dữ liệu nén ghi sidecar).
- Export: tile + halo; lưới dùng lại (độc lập độ phân giải).

### 2.3 Chi tiết
1. **Neo tự động:** mọi landmark điều khiển không thuộc slider đang ≠ 0 là neo ⇒ dịch cục bộ, mắt không méo khi chỉnh hàm (05_RETOUCH §5.2).
2. **Similarity vs rigid:** similarity mặc định (cho phép scale cục bộ — cần cho `eye_size`, `nose_width`, `mouth_size`); rigid giữ làm phương án sau `MlsMode`; spike quyết định.
3. **Prefilter B-spline:** lọc đệ quy hệ số theo hàng/cột (Unser 1991) trên lưới 65² — CPU, gửi hệ số.
4. **Chống ringing:** Lanczos2 kẹp [min,max] 4 mẫu — tránh quầng tối/sáng quanh mi/tóc khi phóng mắt.
5. **λ:** λ_eff = min(λ_fold, λ_id) nhân mọi d của mặt; tham số lưu giữ nguyên ⇒ tái lập tất định khi mở lại.
6. **Đa mặt:** lưới riêng; GPU cộng các trường có elip chứa pixel (tối đa 16 mặt/tile qua danh sách mặt theo tile).

### 2.4 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| TPS (05_RETOUCH §5.2) | Giữ làm so sánh trong spike; MLS rẻ hơn (không giải hệ toàn cục), cục bộ hơn với neo |
| MLS thuận + nghịch số | Loại: tốn và kém ổn định; hoán đổi vai trò điều khiển cho ánh xạ ngược trực tiếp |
| Lưới theo pixel (1/8 ảnh) cho slider | Loại: phụ thuộc độ phân giải, chậm; lưới hệ mặt 65² đủ mượt (trường trơn) |
| Trần cứng theo level cho cả kéo tay | Loại: trái BR-014 ("người dùng luôn có quyền bỏ qua"); chọn trần level cứng cho nguồn tự động + cảnh báo, trần tuyệt đối cho mọi nguồn |
| Bộ giữ nhận diện bằng embedding bắt buộc | Loại cho 1.0: REQ-M03-11, license model; chọn hình học + embedding tùy chọn |
| LSD cho đoạn thẳng | Loại mã tham chiếu (AGPL); Canny + Hough xác suất từ bài báo |

## 3. Contracts
- `contracts/warp-math.md` · `contracts/liquify-models.md` · `contracts/liquify_types.rs` · `contracts/liquify.schema.json`.
- WGSL: `WarpUniforms` 48 B (bytemuck; kiểm `size_of`/offset bằng naga reflect).
- IPC: `ret_layer_upsert` type `liquify_face`/`liquify_manual`; `ret_get_metrics.faces[].liquify`; `ret_liquify_brush` (đề xuất, binary `LRAW kind=LIQ_DAB`); i18n: spec §6.2.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | schema; hệ mặt + GeomMap; mô hình tuyến tính/đúng tập điểm; trần tuyệt đối; MLS identity khi d = 0; falloff C¹; Jacobian; Procrustes bất biến similarity; scale_to_caps tối đại; đường thẳng + bend; lưới tay round-trip; parity CPU/GPU, khả nghịch | TC-UNIT-LIQ-001…011 |
| Golden | 50 mặt eval (trần), SYN-LINES + G3 nền kiến trúc, G3 warp, tile/preview, bias | TC-GOLD-LIQ-001…005 |
| Integration | sidecar/riêng tư; R06 mock + scale_to_caps; không auto + xác nhận; mặt không hợp lệ/unbound; tile; embedding tùy chọn | TC-INT-LIQ-001…006 |
| E2E | không gập (lưới), xác nhận preset/sync, liquify tay 60 FPS + undo, overlay, BAP, i18n/a11y | TC-E2E-LIQ-001…006 |
| Perf | MLS, warp preview, dab, export, đường thẳng | TC-PERF-LIQ-001, TC-PERF-LIQ-002 |
- **SYN-LINES / SYN-FACE:** mặt tổng hợp dựng từ `canonical_face_model` (M03, Apache-2.0) chiếu 2D + kết cấu tổng hợp, nền khung cửa/đường chéo; lưới ô vuông để phát hiện gập. Ảnh người chỉ bộ có release.

## 5. Rollout
- Cờ `retouch_liquify_v1` (bật khi M03 đạt gate NME + bias); `liquify_manual` cùng cờ; `identity_check` embedding sau cờ `retouch_liquify_embed` (tắt, chưa có model).
- Sidecar: lớp mới qua CHG-006 (P13, DEC-078) + CHG-002 (`face_ref`); không migration dữ liệu cũ.
- Đổi hệ số mô hình/hằng số → tăng `impl_version` của N15 và golden mới (người duyệt); trần tuyệt đối chỉ đổi qua CHG.
- Tooltip catalog §12 cập nhật theo thang mới (Q6) trước Beta.

## 6. Rủi ro & spike
- **Spike 2 ngày (T-R05-02):** similarity vs rigid vs TPS trên 30 mặt: gợn giữa neo (năng lượng uốn của trường), ảnh lưới, BAP nhanh nội bộ; mật độ lưới 33²/65²/129²; ngưỡng ε.
- **Spike 1 ngày (T-R05-04):** tương quan `id_drift` với embedding (QA lab, model có license dùng nội bộ) để đề xuất ngưỡng level (Q2) — kết quả vào verification.
- Jitter landmark khi M03 đổi provider → trường lệch nhỏ (chấp nhận, DEC-033).
- FTO MLS (Q8) — trait `WarpField` cho phép thay TPS nếu cần.
