---
id: PLAN-R04
spec: SPEC-R04
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-R04 (Mắt, răng, môi)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Thuật toán cổ điển cục bộ; không model mới; không log toạ độ/thống kê màu (REQ-R04-21) |
| 2 Không phá hủy | ✔ | Lớp tham số trong `retouch.layers[]`, mask AI chỉ tham chiếu |
| 3 Hiệu năng | ✔ | Thống kê ROI ≤ 512 cache; kéo slider dùng lại thống kê nguồn; ≤ 2 ms/mặt Tier B |
| 4 Chính xác màu | ✔ | Oklab từ working tuyến tính; đo Lab D50 (DEC-073); gamut mapping chroma tường minh (4.3); CPU tham chiếu |
| 5–6 i18n/Tooltip | ✔ | Control `retouch.face.*` có 4 trường; R06 hiển thị G-12 |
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
- `crates/literaw-gpu/shaders/retouch/features.wgsl` và `literaw-gpu::nodes::retouch_features` — pass pixel trên ROI sau khi có thống kê và giới hạn lớp, đối chiếu CPU.
- N15 `RetouchLayers` trong executor dùng chung của T-P11-19 (CHG-0085), gọi R04 sau `skin_tone`, trước R05 (DEC-074). Lấy mask qua `MaskRefine::mask_at` (A04).
- `crates/literaw-app/src/ipc/retouch_skin.rs` mở rộng các lệnh R01 `ret_layer_upsert`, `ret_apply_auto`, `ret_get_metrics`; UI `ui/src/lib/panels/retouch/FeaturesPanel.svelte`.

```mermaid
flowchart LR
  IN[N15 sau skin_tone, Oklab] --> ROI[ROI mắt/miệng ↓ ≤512]
  A04[A04 mask_at sclera/iris/eye/teeth/mouth_inner/lip] --> ROI
  ROI --> ST[FeatureStats cache<br/>median/MAD/p97, V Frangi, λ iris LUT]
  IN --> K[features.wgsl trên ROI full-res/tile]
  ST --> LIMIT[Giới hạn lớp trên ROI chung]
  LIMIT --> K
  K --> GM[gamut map chroma]
  GM --> OUT[→ R05 liquify]
  OUT --> MET[FeatureMetrics crop 384] --> R06[R06]
```

### 2.2 Luồng
- Thêm lớp/đổi đầu vào N15: `prepare` thống kê trên ROI giảm mẫu ở nền — frame đầu chờ thống kê bằng đường preview bất đồng bộ hoặc hiện ảnh chưa áp lớp R04. Cache chỉ tái dùng khi khớp khóa nguồn.
- Kéo slider dùng LUT λ ứng viên và kiểm lớp hoàn chỉnh theo hợp đồng §5. Thống kê nguồn và V giữ trong cache. Áp giới hạn trước khi chia tile.
- Export: thống kê dùng lại (DEC-045); pass theo tile. Hessian nằm trong ROI prepare. Halo tile đủ chuỗi bộ lọc cục bộ ở mức đích (NG tới 0,1·IOD của gloss, Gaussian độ nét 0,008·IOD, kẹp 5×5 và giãn/feather mask), dùng kernel hữu hạn chung trong CPU/GPU và mép ROI theo hợp đồng.
- `FeatureMetrics`: debounce 150 ms trên crop W_f = 384 (cùng crop với TRS của R01).

### 2.3 Chi tiết
1. **Soft-clip:** tanh trên GPU dùng `tanh` WGSL; CPU dùng `f32::tanh`; parity ≤ 2e-4.
2. **Frangi:** Hessian bằng đạo hàm Gauss 2 thang trên kênh a (ROI ≤ 512), chuẩn hóa p99; tính một lần.
3. **λ mống mắt:** từ histogram L* lòng trắng/mống mắt trước, mô phỏng tác động `brighten` 0..100 trên histogram (không trên pixel) → LUT ứng viên; kiểm lại đầu ra có opacity và tất cả slider theo §5 hợp đồng.
4. **Kẹp 5×5 detail:** min/max trượt tách hàng/cột (van Herk/Gil-Werman) — CPU và GPU dùng cùng định nghĩa.
5. **Gamut:** kiểm sau mỗi lớp trên pixel w > 0; nhị phân 12 bước chroma; kiểm trần thực bằng Lab D50 sau gamut map.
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
- IPC mở rộng R01 khi T-R01-10 sẵn sàng theo `feature-color-math.md` §7. Key i18n theo spec §6.2.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | identity (0, mask 0, disabled); trần §5 trên lưới slider × SYN (proptest đầu vào ngẫu nhiên trong miền da/màu hợp lệ); catchlight/đồng tử bất biến; a,b mống mắt bất biến; khử mạch ≤ 80 %; detail không halo; răng không sang xanh; môi rò ≤ 1 %; gamut; quan hệ L*↔L Oklab | TC-UNIT-FEAT-001…004, TC-UNIT-EYE-001…005, TC-UNIT-TEETH-001, TC-UNIT-LIP-001 |
| Golden | G3 + SYN level 1–3, recipe R08_retouch_v1; mắt đỏ ≥ 10 ảnh, cười ≥ 20 ảnh | TC-GOLD-FEAT-001…003, TC-GOLD-EYE-001, TC-GOLD-TEETH-001, TC-GOLD-LIP-001 |
| Integration | đa mặt + face_ref; ret_apply_auto + Context + R06 limit; skip reasons; FeatureMetrics; riêng tư | TC-INT-FEAT-001…005 |
| E2E | BAP + red-flag checklist; UI vi/en, bàn phím, NVDA | TC-E2E-FEAT-001, TC-E2E-FEAT-002 |
| Perf | frame, prepare, export | TC-PERF-FEAT-001 |
| Bias | Monk 4 nhóm: hiệu quả tương đối, Δh mống mắt | TC-GOLD-FEAT-003 |
- Dữ liệu tổng hợp SYN-EYE/TEETH/LIP (contract §8); ảnh người chỉ bộ có release (07_TEST_DATA), không commit repo công khai.

## 5. Rollout
- `retouch_features_v1` chỉ bật sau khi cấp Reduced của M04 (hoặc Basic nếu cần) đạt ship floor vùng liên quan và R04 đạt các gate chất lượng, Monk/BAP và §5 của spec. Multiclass vẫn `ship:false` theo gate license M04. Môi thuộc cùng rollout, chỉ chỉnh tay.
- Sidecar v3 và params/2 đã có phong bì và loại lớp. Schema R04 dùng lại P02/P13. Lớp được validate khi ghi, dữ liệu lớp cũ không dùng được giữ nguyên; không bump schema hay thêm migration.
- Tăng `impl_version` N15 khi thay hệ số để tách khóa cache. BAP kiểm mặc định level; thay đổi mặc định đã chốt hay trần cứng cần CHG và golden được duyệt.

## 6. Rủi ro
- T-R04-02 đo Frangi 2 thang trên Tier C và đo độ nhạy khi nhiễu ISO cao. Nếu trượt ngân sách, thử `V = 1`. Dùng một lựa chọn cho cả preview/export và đo lại golden, Monk, ngân sách với lựa chọn đó. Cả hai đường trượt thì cờ phát hành giữ tắt.
- IoU răng 0,70 là ship floor của M04. Cổng a* tương đối và erode giảm lan lợi. Nếu golden răng không đạt, giữ cờ tắt và chuyển bằng chứng cho M04.
- T-R04-09/10 phải báo “không đủ dữ liệu” nếu thiếu mẫu hợp lệ ở nhóm Monk 1–3 hoặc 8–10. BLK-002 và gate phát hành vẫn mở khi thiếu bằng chứng.
- G-12 do R06 sở hữu, mức vàng theo Gate G0 Q-13/DEC-084. R04 dùng R06 `limit` khi áp tự động; kiểm bằng mock trước khi nối triển khai T-R06-05. Chỉ báo riêng trên slider và khử đỏ do flash hoãn sau v1.
