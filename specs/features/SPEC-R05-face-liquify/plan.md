---
id: PLAN-R05
spec: SPEC-R05
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-R05 (Liquify theo khuôn mặt)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Landmark/trường chỉ trong bộ nhớ/cache cục bộ; sidecar chỉ tham số (REQ-R05-01, REQ-R05-26) |
| 2 Không phá hủy | ✔ | Lớp tham số; liquify tay là lưới delta nén, không ghi đè pixel nguồn |
| 3 Hiệu năng | ✔ | TPS trên lưới 65² (ngân sách 3 ms CPU, T-R05-07 đo), warp 1 pass GPU; đường thẳng cache theo ảnh |
| 4 Chính xác | ✔ | CPU f64 tham chiếu, parity trường ≤ 0,02 px, khả nghịch ≤ 0,3 px, identity bit-exact |
| 5–6 i18n/Tooltip | ✔ | Tool-leaf `retouch.liquify.*` 4 trường, chuỗi trạng thái `common.liquify.*`; "đã giới hạn" bằng văn bản |
| 7.1 Rào chắn | ✔ | Trần tuyệt đối (không mở khóa ở v1), trần level cho nguồn tự động, bộ giữ hình học |
| 7.3 Trước/sau | ✔ | `enabled`, `opacity` (nhân λ), đặt lại từng slider/mặt |
| 7.4 Không tự động đổi mặt | ✔ | `ret_apply_auto` không tạo liquify; đồng bộ cần xác nhận + quy tắc 1 mặt (DEC-106); gate Monk |
| 8 License | ✔ | Không model bắt buộc; embedding hoãn sau v1; không mã LSD (AGPL) |
| 9 Clean-room | ✔ | TPS (Bookstein 1989, Wahba 1990), MLS thay thế (Schaefer 2006), Procrustes (Gower 1975), Canny/Hough từ bài báo |
| 10 Test-first | ✔ | Property TPS/Jacobian/Procrustes/caps viết trước |
| 11 A11y | ✔ | Bàn phím, aria-valuetext, overlay có nhãn |
| 12 Ổn định | ✔ | Mặt nghiêng/nhỏ/cắt khung/unbound → vô hiệu có lý do; fallback thiếu mask `person`; không panic |

## 2. Thiết kế
### 2.1 Vị trí
- `crates/literaw-retouch/src/liquify/{params,caps,frame,models,tps,field,spline,fold,identity,lines,manual,metrics,mod}.rs` — CPU tham chiếu (f64 TPS, rayon theo mặt).
- `crates/literaw-gpu/shaders/retouch/{warp.wgsl,manual_dab.wgsl}` và `crates/literaw-gpu/src/nodes/{retouch_liquify,mod}.rs` — B-spline trường + Lanczos2/bilinear lấy mẫu, cập nhật lưới tay.
- `crates/literaw-core/src/nodes/retouch/liquify.rs` và `crates/literaw-core/src/graph/develop.rs` (N15 trong executor dùng chung T-P11-19 / CHG-0085): R05 luôn cuối N15 (`… → R04 → liquify_face → liquify_manual`, DEC-074/117); landmark qua `FaceSet` (M03) + `GeomMap::oriented_to_source` (P10); mask `MaskClass::Person` (M04/M05, có fallback vùng mặt/cổ khi vắng) cho đường nền.
- `crates/literaw-app/src/ipc/{retouch_skin,retouch_liquify,version}.rs`: mở rộng `ret_layer_upsert` và `ret_get_metrics`, thêm `ret_liquify_brush_{begin,append,end,cancel}` và `ret_liquify_overlay`; UI `ui/src/lib/panels/retouch/{LiquifyPanel.svelte,LandmarkOverlay.svelte,ConfirmFaceChange.svelte}` và `ui/src/lib/canvas/tools/LiquifyBrushTool.ts` (trên `CanvasToolHost` U04).

```mermaid
flowchart LR
  FS[FaceSet M03 landmark] --> GM[GeomMap::oriented_to_source → px N15]
  GM --> FR[hệ mặt c, x̂, ŷ, W, H, I]
  P[tham số liquify_face] --> MD[mô hình slider → d_i]
  FR --> MD --> TPS[TPS ngược<br/>lưới 65² f64]
  LN[đoạn thẳng nền cache<br/>Canny+Hough, trừ person/mặt] --> PL[protect_lines ω]
  TPS --> PL --> FOLD[Jacobian 257² → λ_fold]
  FOLD --> ID[Procrustes id_drift → λ_id]
  ID --> GPU[warp.wgsl: B-spline + Lanczos2]
  MAN[liquify_manual U_m] --> GPU
  GPU --> OUT[N16]
  ID --> MET[LiquifyMetrics] --> R06[R06]
```

### 2.2 Luồng
- Đổi slider: CPU dựng điều khiển + giải lưới (≤ 3 ms) → kiểm Jacobian/identity (≤ 1 ms) → upload lưới (34 KB) → GPU warp. Kéo: song tuyến; thả (settle): Lanczos2.
- Lần đầu mở ảnh có liquify: chờ `FaceSet` (cache) + đường thẳng (≤ 40 ms, nền); tới khi có, R05 không áp (frame trước đó) — tránh nhấp nháy.
- Liquify tay: chuỗi lệnh `ret_liquify_brush_{begin,append,end,cancel}` theo mẫu nét cọ M01 (`mask_stroke_*`) → cập nhật `U_m` trên GPU/CPU trong lúc vẽ → `end` commit 1 bước History và ghi lưới nén vào sidecar (nhãn `common.history.liquify_manual`).
- Export: tile + halo ⌈max‖u‖⌉ + 3 px qua executor chung; lưới hệ mặt dùng lại (độc lập độ phân giải).

### 2.3 Chi tiết
1. **Neo tự động:** mọi landmark điều khiển không thuộc slider đang ≠ 0 là neo ⇒ dịch cục bộ, mắt không méo khi chỉnh hàm (05_RETOUCH §5.2).
2. **TPS làm trơn (CHG-0093):** đạt trần slider, ít gợn và ít gập hơn MLS trong spike T-R05-02. MLS similarity trọng số `w²` là phương án thay thế, chỉ dùng nếu T-R05-07 đo TPS trên 3 ms.
3. **Prefilter B-spline:** lọc đệ quy hệ số theo hàng/cột (Unser 1991) trên lưới 65² — CPU, gửi hệ số lên GPU.
4. **Chống ringing:** Lanczos2 kẹp [min,max] 4 mẫu — tránh quầng tối/sáng quanh mi/tóc khi phóng mắt.
5. **λ:** λ_eff = min(λ_fold, λ_id) nhân mọi d của mặt (một lần tìm nhị phân kiểm cả hai điều kiện); tham số lưu giữ nguyên ⇒ tái lập tất định khi mở lại.
6. **Đa mặt:** lưới riêng theo thứ tự `face_id` tăng dần; GPU cộng các trường có elip chứa pixel (tối đa 16 mặt/tile qua danh sách mặt theo tile).

### 2.4 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| MLS similarity/rigid (05_RETOUCH §5.2) | Loại theo CHG-0093: không đạt trần slider, khía quanh neo. Similarity trọng số `w²` giữ làm phương án thay thế khi TPS vượt ngân sách |
| Giải trường thuận rồi nghịch số cho từng pixel | Loại: tốn; trường ngược giải trực tiếp bằng hoán đổi vai trò điều khiển. Nghịch số chỉ dùng cho landmark và mẫu đường thẳng (0,2 ms/478 điểm) |
| Lưới theo pixel (1/8 ảnh) cho slider | Loại: phụ thuộc độ phân giải, chậm; lưới hệ mặt 65² đủ mượt (trường trơn) |
| Trần cứng theo level cho cả kéo tay | Loại: trái BR-014 ("người dùng luôn có quyền bỏ qua"); chọn trần level cứng cho nguồn tự động + cảnh báo R06, trần tuyệt đối cho mọi nguồn |
| Bộ giữ nhận diện bằng embedding bắt buộc | Hoãn sau v1 (DEC-081, Q2): chưa có model qua LicenseGate; v1 dùng bộ giữ hình học Procrustes |
| LSD cho đoạn thẳng | Loại mã tham chiếu (AGPL); Canny + Hough xác suất từ bài báo công khai |

## 3. Contracts
- `contracts/warp-math.md` · `contracts/liquify-models.md` · `contracts/liquify_types.rs` · `contracts/liquify.schema.json`.
- WGSL: `WarpUniforms` 48 B (bytemuck; kiểm `size_of`/offset bằng naga reflect).
- Schema: `liquify.schema.json` tham chiếu `params/2.json#/$defs/retouch_layer_envelope` và `sidecar/3.json#/$defs/{retouch_layer,face_ref}`; không bump schema P02/P13 hay migration.
- IPC: mở rộng `ret_layer_upsert` (`liquify_face`/`liquify_manual`) và `ret_get_metrics`; thêm `ret_liquify_brush_{begin,append,end,cancel}` và `ret_liquify_overlay`; tăng minor `API_VERSION` và sinh lại hợp đồng F04 bằng `gen-contracts` ở T-R05-08. i18n theo spec §6.2 và `locale.schema.json` F05.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | schema; hệ mặt + `GeomMap::oriented_to_source`; mô hình tuyến tính/đúng tập điểm; trần tuyệt đối (đơn và tổ hợp); TPS identity khi d = 0; falloff C¹; Jacobian; Procrustes bất biến similarity; `scale_to_caps` tối đại; đường thẳng + bend + fallback thiếu mask person; lưới tay round-trip; parity CPU/GPU, khả nghịch | TC-UNIT-LIQ-001…011 |
| Golden | 50 mặt eval (trần), SYN-LINES + G3 nền kiến trúc, G3 warp, tile/preview, bias Monk | TC-GOLD-LIQ-001…005 |
| Integration | sidecar/riêng tư; R06 mock + `scale_to_caps`; không auto + xác nhận sync; mặt không hợp lệ/unbound; tile; embedding tắt ở v1 + trait mock | TC-INT-LIQ-001…006 |
| E2E | không gập (lưới), xác nhận sync, liquify tay 60 FPS + undo, overlay sau warp, BAP, i18n/a11y | TC-E2E-LIQ-001…006 |
| Perf | giải trường, tìm λ_fold, warp preview, dab, export, đường thẳng | TC-PERF-LIQ-001, TC-PERF-LIQ-002 |
- **SYN-LINES / SYN-FACE:** mặt tổng hợp dựng từ `canonical_face_model` (M03, Apache-2.0) chiếu 2D + kết cấu tổng hợp, nền khung cửa/đường chéo; lưới ô vuông để phát hiện gập; đặt tại `crates/literaw-testkit/tests/fixtures/{syn_face,syn_lines}/`. Ảnh người chỉ bộ có release (BLK-002).

## 5. Rollout
- Cờ `retouch_liquify_v1` giữ tắt mặc định cho tới khi đạt đủ: (1) M03 đạt gate NME + bias; (2) Legal xác nhận FTO RISK-018 bằng văn bản cho MLS và Hough (DEC-082); (3) R05 đạt golden, hiệu năng §5, công bằng Monk (n ≥ 30/nhóm) và BAP. `liquify_manual` cùng cờ; `retouch_liquify_embed` tắt và hoãn sau v1 (Q2).
- Sidecar: P13 v3 và params/2 đã có loại lớp `liquify_face`/`liquify_manual` và `face_ref`; không bump schema hay migration.
- Đổi hệ số mô hình/hằng số → tăng `impl_version` của N15 và duyệt golden mới; đổi trần tuyệt đối hoặc ngưỡng đã khóa cần CHG.
- Tooltip catalog §12 và guide vi/en cập nhật theo thang mới (Q3, Q6) trong T-R05-09.

## 6. Rủi ro & spike
- **Spike trường warp (T-R05-02, xong, kết luận ở CHG-0093):** so sánh similarity vs rigid vs TPS trên 30 mặt canonical/SYN + ảnh có release: năng lượng uốn trường, gợn giữa neo, ảnh lưới, thời gian; mật độ lưới 33²/65²/129²; ngưỡng ε.
- **Đánh giá tương quan `id_drift` (T-R05-04):** phân tích offline tương quan `id_drift` với đánh giá "nhận ra người" (và embedding nội bộ QA lab nếu có model sạch) để kiểm chứng ngưỡng level — kết quả vào `verification.md`; đổi ngưỡng cần CHG.
- Jitter landmark khi M03 đổi provider → trường lệch nhỏ (chấp nhận, DEC-033).
- FTO MLS và Hough xác suất (DEC-082, RISK-018) — trường chính là TPS từ CHG-0093; FTO MLS chỉ còn liên quan khi dùng phương án thay thế.
- **Chi phí tìm λ_fold:** đo ở T-R05-04 khoảng 47–50 ms/mặt khi phải giới hạn, vượt ngân sách 3 ms. T-R05-07 đo lại trên tier thật và tối ưu hoặc mở CHG.
- **`protect_lines` với TPS:** dải ω 0,04·W gập và cong > 1 px ở đường cách mặt 0,05·W; CHG-0098 (Draft).
- Thiếu mask `person` (cấp Basic/None khi Segmenter chưa qua gate M04/M05) → dùng fallback loại vùng mặt/cổ hình học để không bỏ sót bảo vệ đường nền gần mặt, đồng thời không coi cạnh mặt là đường nền.
