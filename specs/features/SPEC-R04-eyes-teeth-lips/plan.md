---
id: PLAN-R04
spec: SPEC-R04
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-R04 (Mắt, răng, môi)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Thuật toán cổ điển cục bộ; không model mới; không log toạ độ/thống kê màu (REQ-R04-21) |
| 2 Không phá hủy | ✔ | Lớp tham số trong `retouch.layers[]`, mask AI chỉ tham chiếu |
| 3 Hiệu năng | ✔ | Thống kê ROI ≤ 512 cache; kéo slider chỉ đổi uniforms; ≤ 2 ms/mặt Tier B |
| 4 Chính xác màu | ✔ | Oklab từ working tuyến tính; đo Lab D50 (DEC-073); gamut mapping chroma tường minh (4.3); CPU tham chiếu |
| 5–6 i18n/Tooltip | ✔ | Key `retouch.face.*` 4 trường; trạng thái "đã chạm trần" có văn bản |
| 7.1 Rào chắn | ✔ | Trần cứng trong thuật toán (§5 contract); trần tự động theo level qua R06 |
| 7.3 Trước/sau | ✔ | `enabled`, `opacity`, `\` so sánh, hoàn tác |
| 7.4 Đa dạng | ✔ | Chỉ thống kê chính vùng (không theo da); gate Monk REQ-R04-18; không đổi màu mống mắt |
| 8 License | ✔ | Không dependency/model mới |
| 9 Clean-room | ✔ | Oklab, Frangi, USM từ bài báo; sản phẩm khác chỉ quan sát kết quả |
| 10 Test-first | ✔ | Property trần + golden viết trước |
| 11 A11y | ✔ | Bàn phím, aria-valuetext |
| 12 Ổn định | ✔ | Mặt/mask kém → bỏ qua có lý do; không panic |

## 2. Thiết kế
### 2.1 Vị trí
- `literaw-retouch::features::{stats, eye, teeth, lip, gamut, metrics, defaults}` — CPU tham chiếu (f32 pixel, f64 tích lũy thống kê).
- `literaw-gpu::kernels::features::{features.wgsl, vesselness.wgsl}` — một compute pass cho 3 lớp của một mặt trên ROI (mắt, miệng), parity CPU.
- `literaw-core::nodes::retouch` (N15): executor gọi R04 sau `skin_tone`, trước R05 (DEC-074); mask qua `mask_at` (A04).
- `src-tauri`: mở rộng `ret_layer_upsert`, `ret_apply_auto`, `ret_get_metrics`; UI `ui/src/lib/panels/retouch/FeaturesPanel.svelte`.

```mermaid
flowchart LR
  IN[N15 sau skin_tone, Oklab] --> ROI[ROI mắt/miệng ↓ ≤512]
  A04[A04 mask_at sclera/iris/eye/teeth/mouth_inner/lip] --> ROI
  ROI --> ST[FeatureStats cache<br/>median/MAD/p97, V Frangi, λ iris LUT]
  IN --> K[features.wgsl trên ROI full-res/tile]
  ST --> K
  K --> GM[gamut map chroma]
  GM --> OUT[→ R05 liquify]
  OUT --> MET[FeatureMetrics crop 384] --> R06[R06]
```

### 2.2 Luồng
- Thêm lớp/đổi đầu vào N15: `prepare` thống kê trên ROI giảm mẫu (nền, ~ 8 ms Tier B) — frame đầu chưa áp hoặc dùng kết quả cũ.
- Kéo slider: chỉ uniforms; λ mống mắt tra LUT 101 giá trị (tính trong `prepare`).
- Export: thống kê dùng lại (DEC-045); pass theo tile, halo ⌈3·0,025·IOD⌉ px (Hessian) + 2 px (5×5 kẹp).
- `FeatureMetrics`: debounce 150 ms trên crop W_f = 384 (cùng crop với TRS của R01).

### 2.3 Chi tiết
1. **Soft-clip:** tanh trên GPU dùng `tanh` WGSL; CPU dùng `f32::tanh`; parity ≤ 2e-4.
2. **Frangi:** Hessian bằng đạo hàm Gauss 2 thang trên kênh a (ROI ≤ 512), chuẩn hóa p99; tính một lần.
3. **λ mống mắt:** từ histogram L* lòng trắng/mống mắt trước, mô phỏng tác động `brighten` 0..100 trên histogram (không trên pixel) → LUT.
4. **Kẹp 5×5 detail:** min/max trượt tách hàng/cột (van Herk/Gil-Werman) — CPU và GPU dùng cùng định nghĩa.
5. **Gamut:** kiểm sau mỗi lớp trên pixel w > 0; nhị phân 12 bước chroma.
6. **Identity:** pixel w·|Δ| = 0 bỏ qua chuyển đổi (bit-identical).

### 2.4 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| Cộng ΔL hằng (05_RETOUCH "tăng L cục bộ") | Loại: làm phẳng bóng đổ mí/khóe miệng → "dán trắng"; chọn nhân kiểu phơi sáng + soft-clip |
| Trần theo độ sáng da | Loại: vô hiệu với da sẫm (bất công Monk); chọn trần theo chính vùng + tuyệt đối |
| Okhsl cho răng (05_RETOUCH) | Loại: Oklab đủ (sàn b tương đối), thống nhất R01–R04 (DEC-073) |
| Hard clip per channel | Loại: đổi hue; chọn gamut map chroma (Constitution 4.3) |
| Model AI làm trắng răng/mắt | Không cần ở 1.0; rủi ro license (RISK-004) |

## 3. Contracts
- `contracts/feature-color-math.md` · `contracts/feature_types.rs` · `contracts/eye_mouth.schema.json`.
- WGSL: `FeatureUniforms` 64 B (bytemuck; kiểm `size_of` + offset bằng naga reflect).
- IPC: mở rộng `SPEC-R01/contracts/ipc-retouch-skin.md` (contract §7). i18n keys: spec §6.2.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | identity (0, mask 0, disabled); trần §5 trên lưới slider × SYN (proptest đầu vào ngẫu nhiên trong miền da/màu hợp lệ); catchlight/đồng tử bất biến; a,b mống mắt bất biến; khử mạch ≤ 80 %; detail không halo; răng không sang xanh; môi rò ≤ 1 %; gamut; quan hệ L*↔L Oklab | TC-UNIT-FEAT-001…004, TC-UNIT-EYE-001…005, TC-UNIT-TEETH-001, TC-UNIT-LIP-001 |
| Golden | G3 + SYN level 1–3, recipe R08_retouch_v1; mắt đỏ ≥ 10 ảnh, cười ≥ 20 ảnh | TC-GOLD-FEAT-001…003, TC-GOLD-EYE-001, TC-GOLD-TEETH-001, TC-GOLD-LIP-001 |
| Integration | đa mặt + face_ref; ret_apply_auto + Context + R06 limit mock; skip reasons; FeatureMetrics; riêng tư | TC-INT-FEAT-001…005 |
| E2E | BAP + red-flag checklist; UI vi/en, bàn phím, NVDA | TC-E2E-FEAT-001, TC-E2E-FEAT-002 |
| Perf | frame, prepare, export | TC-PERF-FEAT-001 |
| Bias | Monk 4 nhóm: hiệu quả tương đối, Δh mống mắt | TC-GOLD-FEAT-003 |
- Dữ liệu tổng hợp SYN-EYE/TEETH/LIP (contract §8); ảnh người chỉ bộ có release (07_TEST_DATA), không commit repo công khai.

## 5. Rollout
- Cờ `retouch_features_v1` (bật khi M04 ≥ Basic có `sclera`/`teeth` đạt ship floor). `lip_color` sau cờ phụ `retouch_lips` (Could).
- Sidecar: lớp mới (oneOf) cùng CHG-002/CHG-006 của P13 (DEC-078); không migration (chưa có dữ liệu cũ).
- `impl_version` N15 tăng khi đổi hệ số → cache thống kê miss.
- Hiệu chỉnh hệ số sau BAP: chỉ `level_defaults`/`AUTO_CAP` và hệ số `[ƯỚC LƯỢNG]`; trần cứng chỉ đổi qua CHG + golden người duyệt.

## 6. Rủi ro & spike
- **Spike 1 ngày (trong T-R04-02):** Frangi 2 thang trên Tier C + độ nhạy với nhiễu ISO cao; phương án lùi: chỉ cổng độ đỏ (V = 1).
- Mask `teeth` heuristic (IoU 0,70) → lan lợi; giảm bằng cổng a* tương đối + erode; nếu golden thất bại → yêu cầu M04 cải thiện.
- Hệ số `[ƯỚC LƯỢNG]`, BAP thiếu Monk 1–3/8–10 (BLK-002).
- DEC chưa chốt (Q1, Q2) → task G-12 phía R06 Blocked; R04 vẫn xuất số đo.
