---
id: PLAN-L03
spec: SPEC-L03
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-L03 (Hiệu ứng N16)

## 1. Kiểm tra hiến chương

| Điều | Đáp ứng trong thiết kế |
|---|---|
| 1–2 Offline / không phá hủy | Tham số lưu qua P13; nguồn ảnh giữ nguyên; texture tùy chọn hoãn. |
| 3 Hiệu năng | Bỏ qua khi neutral; share hai field L3; đo REQ-L03-20. |
| 4 Màu | Linear Rec.2020 (P04), DRT v1 và không gian cảm nhận (P05/P06), CPU tham chiếu và golden. |
| 5–6 i18n / tooltip | Tool-leaf bốn trường vi/en, guide anchor hiện có, catalog P02. |
| 7 Rào chắn | Amount đều mặc định 0; dùng phân lớp và Amount của L01. |
| 8–9 License / clean-room | Noise và lọc từ nguyên lý công bố; ảnh phim quét kiểm thử có quyền sử dụng. |
| 10 Test-first | Viết kiểm chứng tương ứng trước mỗi task. |
| 11 A11y | UI dùng control U03 và help F05; kiểm bàn phím/NVDA. |
| 12 Ổn định | Biên params dùng validate/IPC hiện có; xử lý float không hữu hạn nội bộ. |

## 2. Thiết kế

### 2.1 Vị trí

- Mở rộng section hiện có ở `crates/literaw-core/src/params/mod.rs` qua CHG P02/L01. Mã node CPU nằm trong `crates/literaw-core/src/nodes/effects/` và nối vào nhánh N16 của `crates/literaw-core/src/graph/develop.rs` (T-P11-19).
- WGSL tại `crates/literaw-gpu/shaders/effects/`, wrapper tại `crates/literaw-gpu/src/nodes/effects.rs`, nối vào executor GPU T-P11-21. Dùng chung ordinal `N16` với CPU.
- Chuẩn bị hai field ở `crates/literaw-core/src/nodes/effects/global.rs` trên `crates/literaw-core/src/tiles/global.rs` (T-P11-12). Mở rộng API hiện có để nhận ảnh trung gian N15 toàn khung ở L3 và key của ảnh đó; giữ đường hiện tại cho N08/N10. Đăng ký N16 cho `NodeDesc::is_global` qua CHG P02.
- UI dùng `ui/src/lib/develop/panels/EffectsPanel.svelte`, manifest/catalog U03, locale ở gốc và guide vi/en. Dùng IPC params và pipeline preview đã đăng ký.

### 2.2 Luồng dữ liệu

```mermaid
flowchart LR
  L3[N15 toàn khung L3] --> GP[GlobalPasses N16: glow và halation]
  N15[N15 tile hoặc toàn khung] --> K[N16: glow, halation, vignette, grain]
  GP -->|field f16 trở lên: upsample bilinear| K
  VCM[ViewCoordMap S sang V ở L0] --> K
  P[Footprint preview hoặc resize xuất] --> K
  K --> N17[N17 resample]
```

N16 chỉ xin field đang dùng. Khi có glow/halation, chuẩn bị từ đầu ra N15 ở L3 có chỉnh upstream (không dùng ảnh chỉ qua N04); key input đổi khi chỉnh upstream hoặc pyramid refine. Lấy mẫu bilinear có gốc tile và dùng cùng field bất kể level/ROI/quality đích. Cache field theo key chuẩn bị; output N16 giữ chính sách `CacheClass::None` hiện có. N16 không cần halo cục bộ. Toàn bộ amount bằng 0 trả thẳng handle, không dựng lưới hoặc chạy pass.

### 2.3 Tọa độ, grain, màu

- `GeomMap::source_to_view` cho lưới 129² S → V ở L0 chưa resize. Dùng khóa hình học hiệu lực của P10, gồm crop/orientation/distortion. Giữ path chính N17, bổ sung dirty N16 có điều kiện qua CHG P02. Kiểm sai số lưới và đường CPU chính xác theo hợp đồng toán §2.
- Seed dùng `RenderCtx.source_fast_hash` hoặc giá trị sidecar, virtual copy giữ seed gốc theo Q5. Noise u32 wrapping đồng nhất CPU/WGSL. Tính footprint và octave trước khi chạy N16 trên preview lẫn export. Resize đầu ra chỉ ở N17.
- Dùng Ψ cho ngưỡng, grain và giữ highlight vignette. Orton dùng Π có residual. Giữ halation ở ngưỡng 80 và hằng Q1 để làm chuẩn golden. Kiểm nghiệm thẩm mỹ ở T-L03-12. Đổi công thức hoặc hằng đã duyệt cần CHG và tăng `impl_version`.
- NaN/Inf khi N16 hoạt động dùng đếm debug nội bộ. Lỗi validate tái dùng `E_INVALID_ARG` và `common.error.invalid_arg`. Giữ IPC và event là hợp đồng hiện hành của F04.

### 2.4 Tương thích v1

Duyệt CHG P02/L01 trước khi đổi tham số. V1 thêm seed ẩn, vignette highlights và glow mode. Các lá đều có default tương thích P13; giữ version params 2/sidecar 3. Vignette exposure là kiểu cố định. Hoãn paint, grain màu/reseed, chỉnh ngưỡng halation, rays, leak và đường nhập/nhúng texture. T-L03-09/10 nằm ngoài đồ thị v1.

## 3. Contracts

- `contracts/effects-math.md` và `contracts/effects_types.rs` định nghĩa từng phép toán và kiểu v1.
- `contracts/schema-extension.md` ghi delta cho P02/L01, điều kiện dirty, key và tương thích P13.
- `contracts/leak-generators.md` lưu thiết kế hậu v1. Các IPC và locale mới cho rays/leak chờ phê duyệt lại phạm vi.

## 4. Chiến lược kiểm thử

| Lớp | Nội dung | TC |
|---|---|---|
| Unit hợp đồng | Bỏ qua, NaN/Inf, lưới, grain, bloom, halation, schema, metadata, sidecar, i18n | TC-UNIT-FX-001…008, TC-UNIT-FX-011, TC-UNIT-FX-012 |
| Golden | Vignette crop, grain preview/export, bloom/Orton, halation, parity/tile | TC-GOLD-FX-001…004, TC-GOLD-FX-007 |
| Integration | Executor chung, key L3, dirty/tiling và parity | TC-INT-FX-002 |
| E2E | Mở ảnh, đổi/reset control, vi/en, tooltip, bàn phím/NVDA | TC-E2E-FX-002 |
| Perf | GPU, VRAM và slider p95 theo spec §5 | TC-PERF-FX-001, TC-PERF-FX-002 |

Bộ ảnh dùng G1–G8, xám tổng hợp 61 MP, xung trên L3, gradient 16-bit và tham chiếu phim quét CC0. Báo cáo đo thật trên Windows với GPU theo tier; số đo chỉ bổ sung khi đã chạy.

## 5. Rollout

- MVP mở grain/vignette khi đạt AC tương ứng. V1 mở bloom/Orton và halation sau golden thẩm mỹ cùng các ngưỡng kỹ thuật. Giữ cờ `fx-light` của bản nháp tắt cho tới khi đủ bằng chứng.
- T-L03-01 chờ CHG liên spec trước khi code schema. T-L03-06/07 tích hợp qua đường chuẩn của T-P11-19/21, dùng chung với export. T-L03-11 cần canvas/preview T-U04-13 và T-P11-20.
- Hoãn T-L03-09/10 và các TC của rays/leak sau v1. Preview/export v1 không phụ thuộc chúng.

## 6. Rủi ro

| Rủi ro | Kiểm chứng |
|---|---|
| Resample N17 làm mềm grain hoặc không đạt σ/phổ | TC-GOLD-FX-002 đo đúng cùng kích thước kể cả export resize 50 %. Không đổi threshold chấp nhận để đạt gate. |
| Field L3 nhận ảnh sai stage hoặc cache cũ | TC-INT-FX-002 đổi chỉnh sửa trước N16 và hình học, so export/preview/tile với full-frame. |
| Bán kính nhỏ làm mất chi tiết; Orton thay đổi highlight | Golden đèn đêm, xung nhỏ và HDR; T-L03-12 ký duyệt mắt. |
| iGPU/Windows không đạt ngân sách | Đo GPU timestamp, VRAM và slider trong đường app thực. |
