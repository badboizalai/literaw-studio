---
id: PLAN-M01
spec: SPEC-M01
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-M01 (Mask engine & điều chỉnh cục bộ)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Không I/O mạng; nét cọ/mask chỉ trong sidecar và cache cục bộ |
| 2 Không phá hủy | ✔ | Mask là tham số trong sidecar (P13), nét vector; Gộp nét là 1 entry History hoàn tác được |
| 3 Hiệu năng | ✔ | Raster theo level/tile + dirty rect; feather σ lớn tính ở level thô; shader N14 một lượt cho mọi mask |
| 4 Chính xác | ✔ | f32 khi tính; R16 cho raster cọ; CPU tham chiếu cho mọi thành phần; golden + parity GPU |
| 5–6 i18n/tooltip | ✔ | `edit.mask.*`, `edit.mask_adjust.*` 4 trường; `common.mask.*` chuỗi trạng thái; key mới liệt kê ở spec §6 |
| 9 Clean-room | ✔ | Công thức từ định nghĩa toán công khai (smoothstep, Oklab — Ottosson 2020, tổng xác suất); không đọc mã GPL (darktable/GIMP) |
| 10 Test trước | ✔ | proptest đại số kết hợp, công thức thành phần, round-trip mã hóa nét trước khi hiện thực |
| 11 A11y | ✔ | Handle điều khiển bằng phím, overlay `bw` |
| 12 Ổn định | ✔ | Giải mã nét có giới hạn, fuzz; lỗi → `E_INVALID_ARG`, không panic |
| ⚠ FTO | ⚠ | Không dùng guided filter (DEC-067/RISK-018): `refine.smooth` mặc định joint bilateral sau trait `EdgeAwareSmoother`, Legal rà trước Beta; Auto Mask không dùng bộ lọc giữ biên (spec Q6) |

## 2. Thiết kế
### 2.1 Crate & module
- `literaw-core::params::mask` — kiểu `Mask`, `Component`, `LocalAdjust`, validate, giới hạn (nguồn sự thật Rust — DEC-012; JSON Schema sinh bằng `gen-contracts` vào `contracts/mask.schema.json`). Tài liệu giữ `masks: Vec<Value>` (P02, giữ trường lạ); kiểu typed dùng để validate/đánh giá.
- `literaw-core::mask::stroke_codec` — mã hóa/giải mã `lrs1` (thuần, `#![forbid(unsafe_code)]`).
- `literaw-core::mask` — CPU tham chiếu: `eval_linear/radial/luminance/color`, `StrokeRasterizer` (dab), `combine`, `refine`, `feather`, `MaskStack::evaluate(level, roi)`; N14 CPU executor ở `literaw-core::nodes::local` (`NodeExec`, T-P02-10). Không có crate `literaw-pipeline` (CHG-0028).
- `literaw-gpu` — WGSL ở `shaders/mask/`: `mask_analytic.wgsl` (linear/radial/range), `mask_dabs.wgsl` (raster dab theo bin tile), `mask_feather.wgsl` (Gauss tách lớp); `shaders/local/n14_local.wgsl` (áp tuần tự ≤ 32 mask); host ở `src/nodes/{mask,local}.rs`.
- `literaw-app::ipc::mask` — IPC `mask_*` (tauri-specta), nối `EditSession` + History (P13); `literaw-app::ipc::mask_overlay` — `literaw://mask/…`.
- `ui/src/lib/develop/mask/` — bảng Mask, công cụ canvas (handle, cọ), nút/phím `O` overlay; U04 ghép overlay lên canvas (DEC-100).

### 2.2 Luồng dữ liệu
```mermaid
flowchart LR
  UI[Canvas: cọ/handle] -- mask_stroke_append (≤60/s) --> CMD[commands::mask]
  CMD --> ES[EditSession: validate + paramsVersion]
  ES --> H[History P13: 1 entry/nét]
  ES --> SC[Sidecar autosave P13]
  ES --> G[P02 dirty: N14 mask i]
  G --> MS[MaskStack.evaluate(level, roi)]
  MS --> RC[(NodeCache nhóm 'mask atlas': raster brush/AI/feather)]
  A04[M04/M05 mask_at] --> MS
  GD[Guide trung tính (A01 biến đổi)] --> MS
  MS --> N14[N14 shader: I += α_i(F_i(I) − I)]
  N14 --> N15
```
- **Thứ tự đánh giá cho mỗi mask i ở (level, tile):** (1) thành phần analytic (linear/radial) + range (luminance/color — cần ảnh vào N14) đánh giá per-pixel trong shader; (2) thành phần raster (brush — kể cả `raster` đã Gộp nét làm A₀ — và ai) lấy từ cache theo khóa REQ-M01-19; (3) kết hợp theo REQ-M01-10; (4) refine; (5) feather — nếu σ_L0 ≥ 4 px thì lấy từ "feather pass" toàn ảnh ở level k (tính một lần khi tham số mask đổi, cache như `GlobalPasses` P11), ngược lại blur tại chỗ với halo; (6) invert, opacity.
- **Vấn đề feather với range:** range phụ thuộc ảnh vào N14 (đổi khi slider toàn cục đổi). Feather pass level k của mask có range SHALL được tính lại khi đầu vào N14 đổi — chi phí nhỏ (level k thô, ≤ 10 ms Tier B). Mask không có range: pass feather cache độc lập develop.
- **Halo tile (CHG-0081):** halo N14 = tổng bán kính dọc đường phụ thuộc dài nhất, làm tròn 16 px sau khi cộng. Với mask i theo thứ tự: `H_i = max(H_{i−1} + K_i, A_i)`; `K_i` = tổng bán kính các kernel cục bộ đang chạy (clarity/texture P05, noise/sharpness P09; 0 khi mask chỉ có điều chỉnh từng pixel), `A_i` = ⌈3σ⌉ của feather tại chỗ (≤ 12 px vì σ < 4 px) + halo refine.smooth, vì α đọc ảnh gốc vào N14. Feather σ lớn không cần halo (lấy mẫu pass level k). Chuỗi có điều chỉnh nặng chạy bằng CPU tham chiếu; cách chạy GPU chọn sau phép đo ở T-M01-15.

### 2.3 Rasterize nét cọ (CPU tham chiếu & GPU)
- Tiền xử lý (CPU, khi nhận nét): làm mượt Catmull-Rom centripetal qua điểm, lấy mẫu lại theo cung thành dab ở **toạ độ khung O** (bước `max(0,1·r_eff, 0,5 px L0)` — px L0 tính từ kích thước khung O ở L0, độc lập level render ⇒ cùng tập dab ở mọi level).
- Dab lưu `DabGpu{c:vec2 (ℓ), r_eff, flow_eff, density, flags(erase, auto), stroke_idx, c_ref (Oklab, nếu auto)}`; `c_ref` lấy một lần khi tạo dab từ guide trung tính level L_ref = L2 (tất định).
- Raster ở (level, tile): bin dab theo tile 64² (bbox r_eff + 1 px); compute shader mỗi pixel duyệt các nét giao tile theo thứ tự nét, trong nét duyệt dab theo thứ tự (S cục bộ nét → s → gộp A). Bit-identical giữa các lần chạy vì thứ tự cố định, không atomic.
- Cập nhật tăng dần khi vẽ: chỉ rasterize lại tile giao bbox của dab mới; S của nét đang vẽ giữ trong texture tạm R16 tới khi `stroke_end`.
- Precision: raster R16Unorm; CPU tham chiếu f32; ngưỡng parity 1/1024.

### 2.4 Lựa chọn đã cân nhắc
| Vấn đề | Chọn | Loại bỏ | Lý do |
|---|---|---|---|
| Lưu nét | Vector + mã hóa `lrs1` | Raster RLE trong sidecar (04_AI §7 "delta RLE") | Độc lập độ phân giải, nhỏ (~3 B/điểm), export L0 sắc nét; RLE chỉ cho Gộp nét |
| Kết hợp | Đại số xác suất | max/min | Mượt, liên tục đạo hàm; subtract = intersect(a, 1−b); min/max tạo gãy biên khi feather chồng |
| Feather | Gauss chuẩn hóa ℓ, tính ở level thô khi lớn | Blur mọi level với halo 3σ | Halo 900 px không khả thi trong tile 1024² |
| Range L | Oklab L clamp [0,1] trên đầu vào N14 | Y tuyến tính; L sau DRT | Đồng nhất cảm nhận; không phụ thuộc DRT (P05) — Q3 |
| Precision raster | R16Unorm | R8 (02_PIPELINE) | Flow 1–5 % tích lũy (FR-093 dùng chung engine) gây banding ở R8 |

## 3. Contracts
- JSON Schema: `contracts/mask.schema.json` (tinh chỉnh tương thích `$defs/mask_envelope` của P02 — không sửa P02, CHG-0028 Q1; sinh lại từ Rust bằng `gen-contracts`, CI diff = 0).
- Rust/WGSL: `contracts/mask_types.rs` (serde + schemars + bytemuck; offset WGSL kiểm bằng naga test).
- Mã hóa nét: `contracts/stroke-encoding.md`.
- IPC: `contracts/ipc-mask.md` (tauri-specta; mã lỗi F04 có sẵn, không mã mới; AI sẵn sàng qua `job://done{kind:"ai.mask"}` — DEC-068; event mới `dev://mask-state` đăng ký F04 qua CHG cộng thêm ở T-M01-10).
- i18n: key ở spec §6 (vi trước, en cùng PR).

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | giới hạn + validate nguyên tử; khung O; công thức linear/radial/luminance/color; dab profile/flow/density/erase; Auto Mask; đại số kết hợp; feather/contrast/invert; round-trip `lrs1` + fuzz; neutral adjust = identity | TC-UNIT-MASK-001…012 |
| Golden | mask đặt đúng qua `GeomMap`; gradient không banding; color range; Intersect tham chiếu; feather preview≈export; mask local adjust G1/G2; tile vs toàn khung | TC-GOLD-MASK-001…007, TC-INT-PIPE-007 |
| Integration | IPC + History + sidecar; cache hit khi kéo slider; AI pending→ready; ngân sách nét + Gộp nét; parity GPU đa adapter; overlay | TC-INT-MASK-001…008 |
| E2E | overlay phím O vi/en; luồng bàn phím tạo/sửa mask | TC-E2E-MASK-001, TC-E2E-MASK-002 |
| Perf | nét cọ 60 FPS; kéo handle; N14 8 mask; feather pass; export tile; Gộp nét | TC-PERF-MASK-001…006 |
Fixture: ảnh tổng hợp (thang xám Oklab, patch màu, biên cứng đỏ/xanh) sinh bằng code trong test `literaw-core` (harness `literaw-testkit::golden`); ảnh thật lấy G1/G2 của 04_GOLDEN (có quyền sử dụng — BLK-002).

## 5. Rollout
- Feature flag `masks_v1` (mặc định bật ở Chuyên sâu sau T-M01-10; Cơ bản chỉ hiện linear/radial/brush).
- Sidecar: thay đổi **cộng thêm** trong `masks[]` (phong bì P02 đã có) ⇒ không tăng `schema_version`; `mask_envelope` của P02 (Approved) giữ nguyên — schema M01 là tinh chỉnh tương thích, không thêm `type` (spec Q1, CHG-0028). Bản app cũ gặp `components[]`/`pts:"lrs1:"` giữ nguyên trường lạ (REQ-P13-04).
- Thứ tự: core types/codec → CPU ref → WGSL → N14 → IPC/History → UI → perf/golden.

## 6. Rủi ro & spike
- **Spike S-M01-1 (0,5 ngày, T-M01-12):** Pointer Events `pressure`/`pointerType=pen` trong WebView2 với Windows Ink; đo độ trễ sự kiện → khung.
- **Spike S-M01-2 (0,5 ngày, T-M01-05):** binning dab GPU vs CPU raster + upload cho 2 000 nét; chọn đường mặc định Tier C.
- Rủi ro chính: sidecar phình (ngân sách + gộp), feather lớn/tile (level thô), clarity cục bộ đắt (giới hạn interactive), FTO bộ lọc giữ biên (không guided filter; joint bilateral sau trait, Legal rà trước Beta).
