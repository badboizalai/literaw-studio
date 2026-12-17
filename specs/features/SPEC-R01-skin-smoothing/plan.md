---
id: PLAN-R01
spec: SPEC-R01
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-R01 (Làm mịn da 4 chế độ)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Thuật toán cổ điển cục bộ; không log toạ độ/thống kê màu da (REQ-R01-25) |
| 2 Không phá hủy | ✔ | Lớp tham số trong `retouch.layers[]`; mask AI chỉ tham chiếu |
| 3 Hiệu năng | ✔ | Dải thô cache theo ROI mặt (≤ 1024 px); kéo slider chỉ ghép lại; tile + halo |
| 4 Chính xác | ✔ | Oklab từ working tuyến tính; CPU f32/f64 tham chiếu; identity tuyệt đối khi Δ = 0; golden |
| 5–6 i18n/Tooltip | ✔ | Key `retouch.skin.*` 4 trường; tooltip ≤ 80 ký tự; sửa nội dung `smooth_strong` (Q7) |
| 7.1 Rào chắn | ✔ | Mặc định dưới G-01 (REQ-R01-09); trung hòa sáng trung bình (không làm trắng ẩn) |
| 7.3 Trước/sau | ✔ | `enabled`, `opacity`, giữ `\` so sánh, hoàn tác từng bước |
| 7.4 Đa dạng da | ✔ | Ngưỡng tương đối (σ̂ theo mặt), kẹp tương đối với B1; gate Monk (REQ-R01-22) |
| 8 License | ✔ | Không model ở 1.0; chế độ AI sau phải qua LicenseGate |
| 9 Clean-room | ✔ | Gaussian/normalized convolution/IIR từ bài báo; quy trình PS từ bài hướng dẫn công khai; plugin bên thứ ba chỉ quan sát kết quả |
| 10 Test-first | ✔ | Property/golden viết trước mỗi task |
| 11 A11y | ✔ | Slider bàn phím, aria-label |
| 12 Ổn định | ✔ | Không mặt/mask kém → bỏ qua có lý do, không panic |

## 2. Thiết kế
### 2.1 Vị trí
- `literaw-retouch::skin::{bands, smooth, dnb, manual, metrics, defaults}` — CPU tham chiếu (rayon theo dải, f32 pixel, f64 tích lũy).
- `literaw-gpu::kernels::skin::{ng_gauss.wgsl, skin_smooth.wgsl, dnb.wgsl, metrics.wgsl}` — compute shader; parity với CPU.
- `literaw-core::nodes::retouch` (N15): executor lớp da theo thứ tự `skin-common.md` §6; lấy mask qua `MaskRefine::mask_at` (A04, CHG-001).
- `src-tauri` commands `ret_apply_auto` / `ret_layer_upsert` / `ret_get_metrics` (phần da); UI `ui/src/lib/panels/retouch/SkinPanel.svelte`.

```mermaid
flowchart LR
  IN[N15 input linear Rec.2020] --> OK[Oklab L,a,b]
  A04[A04 mask_at face_skin, face_owner] --> S[giá đỡ s_f]
  OK --> ROI[ROI mặt ↓ ≤1024]
  S --> ROI
  ROI --> COARSE[B1, B2, R, σ̂_T σ̂_M σ̂_D, mean_G<br/>cache: không phụ thuộc slider]
  OK --> FINE[tile + halo: B0, P, T]
  COARSE --> MIX[ΔL = ΔL_A/B + ΔL_C + (g_P−1)P]
  FINE --> MIX
  MIX --> OUT[oklab→rgb chỉ khi α·ΔL≠0]
  OUT --> MET[TRS + SkinMetrics<br/>crop W_f=384]
  MET --> R06[R06 guardrails]
```

### 2.2 Luồng & luồng thực thi
- Thêm lớp: (1) `prepare` dải thô trên ROI giảm mẫu (GPU nếu có, CPU nếu không) — nền, không chặn frame (frame đầu dùng kết quả cũ hoặc chưa áp); (2) frame: shader tile tính B0/P/T + đọc B1/B2/R song tuyến + công thức REQ-R01-04..07; (3) số đo debounce 150 ms trên crop 384.
- Kéo slider R01: chỉ uniforms đổi → ghép lại (≤ 8 ms Tier B fit-screen).
- Kéo slider develop thượng nguồn: đầu vào N15 đổi → dải thô tính lại ở mức preview (ROI nhỏ, ~ 3 ms GPU) — nằm trong ngân sách NFR-004.
- Export: dải thô dùng lại bản đã tính ở ROI giảm mẫu (DEC-045), dải mịn theo tile của P11.

### 2.3 Chi tiết thuật toán
1. **Thang mặt:** `W_f` từ `FaceSet` (M03); |yaw| > 30° → `max(face_w, 0,75·face_h)`; mặt `face_w` < 64 px gốc bỏ qua.
2. **NG Gaussian:** `num = G∗(s·L)`, `den = G∗s`, `B = num/max(den, 1e-4)`; pixel `den < 1e-3` (xa da) → không dùng (α ≈ 0 ở đó). Hai kernel dùng chung pass (vec2).
3. **Thống kê bền:** MAD qua histogram 4096 bin trên ROI giảm mẫu (xác định, không phụ thuộc thứ tự luồng).
4. **Chế độ A/B:** cổng ngoại lai giữ biên độ lớn (≥ 6σ̂) — mụn/đốm lớn hay cấu trúc thật (viền bóng mũi) không bị làm phẳng; R02 xử lý mụn.
5. **Chế độ C:** khác công thức Soft Light của 05_RETOUCH §2.3 (`1 − |2L−1|`): trọng số tông `w_t` phẳng ở vùng giữa, chỉ giảm ở gần đen/trắng — để hiệu lực **như nhau** cho da sáng và da ngăm (công thức gốc giảm 60 % hiệu lực ở L = 0,8). Trung hòa trung bình theo mặt + kẹp tương đối `0,25·B1`.
6. **Kết hợp:** ΔL các thành phần tính từ cùng đầu vào; `g_P` áp một lần; `opacity` nhân α.
7. **Body:** `include_body` → giá đỡ `body_skin`, `W_body`, chỉ chế độ A/B (C không áp lên thân).
8. **Identity:** pixel `α·|ΔL| == 0` bỏ qua chuyển đổi (bit-identical).
9. **TRS:** crop theo bbox mặt ở tầng có W_f ≥ 384 → resample Lanczos2 tới W_f = 384 → tính P_in, P_out (σ_P = 2,3 px), ROI má; dùng output N15 trước R04 (nhánh đo, không ảnh hưởng render).

### 2.4 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| Guided filter (05_RETOUCH §2.1) cho base | Loại: DEC-040/RISK-018 (FTO); Gaussian chuẩn hóa có mặt nạ đủ chống quầng nhờ mask M04 |
| Bilateral/surface blur | Loại: chậm ở σ lớn, phụ thuộc ngưỡng màu → kém công bằng giữa tông da |
| Domain transform | Giữ làm phương án dự phòng sau trait `SkinSmoother` nếu cần biên trong da (cũng cần FTO) |
| Làm việc trên Lab L* | Loại cho phép biến đổi: Oklab rẻ hơn trên GPU, đồng nhất R01–R03 (DEC đề xuất R-3); Lab D50 chỉ để đo |
| Mô hình AI ở 1.0 | Hoãn (FR-082 Could, thiếu model license sạch) |

## 3. Contracts
- `contracts/skin-common.md` (dùng chung R01–R03, R06) · `contracts/skin_types.rs` · `contracts/skin_smooth.schema.json` (oneOf thay envelope P02) · `contracts/ipc-retouch-skin.md`.
- WGSL: `SkinSmoothUniforms` 64 B (bytemuck, kiểm `size_of` + offset bằng naga reflect).
- i18n keys: spec §6.2.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | identity (mask 0, amount 0, disabled); a,b không đổi; phân rã tổng = L; NG không rò từ ngoài da; đơn điệu TRS theo amount/texture; suy giảm dải A/B; C trung hòa trung bình, kẹp; TRS tính đúng trên SYN | TC-UNIT-RET-001, TC-UNIT-RET-002, TC-UNIT-SKIN-001…007, TC-UNIT-DB-001 |
| Golden | G3 30 chân dung (mask golden cố định — cache), level 1–3, từng chế độ; D&B tay; ngưỡng golden "Skin smooth / retouch" | TC-GOLD-SKIN-001…004, TC-GOLD-DB-001, TC-GOLD-DB-002 |
| Integration | `ret_apply_auto` + Context Profile; SkinMetrics → R06 mock; khôi phục kết cấu; low_confidence/mặt nhỏ/không mặt; tile vs full; AI vắng; riêng tư | TC-INT-SKIN-001…007 |
| E2E | BAP (người), UI vi/en, bàn phím, lớp quan sát, D&B tay hoàn tác | TC-E2E-SKIN-001, TC-E2E-SKIN-002, TC-E2E-DB-001, TC-E2E-DB-002 |
| Perf | kéo slider, lần đầu, render đủ, số đo, batch | TC-PERF-SKIN-001…004 |
| Bias | Monk 4 nhóm: TRS, uneven_reduction, ΔL̄, Δh | TC-GOLD-SKIN-004 |
- Dữ liệu tổng hợp **SYN-SKIN** (`crates/literaw-golden/fixtures/syn_skin/`): nhiễu hồng theo dải biết trước (P/T/M), đốm Gauss (mụn giả), gradient khối, mask hình elip — sinh tất định từ seed, không cần ảnh người.
- Ảnh người: chỉ bộ có release (07_TEST_DATA); không commit vào repo công khai.

## 5. Rollout
- Cờ tính năng `retouch_skin_v1` (mặc định bật khi M04 ≥ cấp Basic đạt gate); chế độ AI sau cờ `retouch_skin_ai` (tắt, không có backend).
- Sidecar: lớp `skin_smooth` v1 (schema mới, thay envelope P02 bằng oneOf) — cần CHG P13/06_DATA_MODEL cho mẫu dữ liệu (Q4); đọc sidecar cũ có `algo`/`smooth` 0–1 → migration ánh xạ `algo:light→highpass(level1)`, `natural→highpass+dnb`, `studio→freqsep+dnb`, số ×100.
- `impl_version` của N15 tăng khi đổi hệ số → cache cũ tự miss.
- Hiệu chỉnh hệ số sau BAP beta: chỉ đổi `level_defaults` + hằng số trong một PR có golden mới được người duyệt.

## 6. Rủi ro & spike
- **Spike 1 ngày (T-R01-02):** đo sai số Gauss tháp/IIR so chuẩn ở σ_C lớn (61MP, W_f 2500 px ⇒ σ_C = 200 px) và chi phí GPU Tier C.
- Rủi ro mask: viền `face_skin` sai (M04 leakage ≤ 1 %) → NG vẫn sạch vì loại ngoài giá đỡ, nhưng vùng rò vẫn bị mịn; phụ thuộc ngưỡng M04.
- Hệ số `[ƯỚC LƯỢNG]` → BAP; TRS khác cảm nhận ở ảnh nhiễu cao → ghi chú trong guide.
- Thiếu dữ liệu Monk hai đầu (BLK-002) → gate có thể "không đủ dữ liệu".
- DEC chưa chốt (Q1, Q7, Q8) → task liên quan để Blocked tới khi chốt (T-R01-03 phụ thuộc Q1).
