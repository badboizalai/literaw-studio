---
id: PLAN-L03
spec: SPEC-L03
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-L03 (Hiệu ứng N16)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Texture người dùng lưu cục bộ; không mạng |
| 2 Không phá hủy | ✔ | Chỉ params; texture người dùng xóa qua Thùng rác |
| 3 Hiệu năng | ✔ | Pass toàn cục 1/8 res cho hiệu ứng bán kính lớn; ngân sách REQ-L03-20 |
| 4 Chính xác màu | ✔ | Linear Rec.2020, không clip ngầm, CPU tham chiếu, golden |
| 5 i18n | ✔ | Key `effects.*` vi/en, tên texture qua key |
| 6 Tooltip | ✔ | 4 trường mọi control |
| 7 Rào chắn | ✔ | Mặc định 0; preset L04 giới hạn grain cho corporate (G-11, L04) |
| 8 License | ✔ | Texture thủ tục, không bitmap bên thứ ba |
| 9 Clean-room | ✔ | Toán từ nguyên lý + bài báo công bố (pcg3d) |
| 10 Test-first | ✔ | Bất biến `effects-math.md` §10 viết trước |
| 11 A11y | ✔ | Tay nắm điểm nguồn có bàn phím, nhãn chữ |
| 12 Ổn định | ✔ | Texture thiếu ⇒ bỏ qua leak; giải mã ảnh có giới hạn |

## 2. Thiết kế
### 2.1 Vị trí
- `crates/literaw-pipeline/src/nodes/n16_effects/` — `mod.rs` (điều phối, bỏ qua), `grain.rs`, `vignette.rs`, `glow.rs`, `halation.rs`, `rays.rs`, `leak.rs`, `coords.rs` (`ViewCoordMap`), `cpu_ref.rs`.
- `crates/literaw-gpu/shaders/n16_effects.wgsl` (kernel áp per-pixel hợp nhất: leak + vignette + grain + cộng glow/halation/rays đã upsample), `n16_pyramid.wgsl` (down/up 13-tap), `n16_rays.wgsl`, `n16_halation.wgsl` (Gaussian tách lớp cắt 3σ).
- `crates/literaw-pipeline/src/global_passes/effects.rs` — đăng ký 3 pass toàn cục (glow, halation, rays) vào `GlobalPasses` (P11) tính trên x0 1/8 res.
- `crates/literaw-io/src/fx_texture/` — thư viện texture (builtin generators + người dùng), cache.
- `crates/literaw-app/src/fx/commands.rs` — IPC `fx_texture_*`.
- `ui/src/lib/panels/effects/*.svelte`, `ui/src/lib/canvas/RaysSourceHandle.svelte`.

### 2.2 Luồng dữ liệu
```mermaid
flowchart LR
  N15[x0 = N15 out] --> GP[GlobalPasses 1/8: bright-pass, glow pyramid, halation, rays]
  N15 --> K[n16_effects.wgsl per-pixel]
  GP -->|textures f16 1/8| K
  VCM[ViewCoordMap 129² từ GeomMap] --> K
  TEX[leak texture ≤2048] --> K
  K --> N17[N17 geometry resample]
```
- Kernel per-pixel đọc x0, upsample bilinear các texture pass toàn cục theo tọa độ chuẩn hóa miền N16, tra `ViewCoordMap` → u, v; áp theo thứ tự `effects-math.md` §1. Một lần đọc/ghi ảnh ⇒ ≤ 2 ms cho grain + vignette + leak ở fit-screen.
- Pass toàn cục chỉ chạy lại khi tham số liên quan hoặc x0 1/8 đổi (key cache P11).
- Bỏ qua: `enable_mask = 0` ⇒ node trả handle đầu vào (không kernel).

### 2.3 Grain tất định
- `pcg3d` thuần u32 ở CPU và WGSL; không dùng `sin`-hash (khác nhau giữa GPU). Value noise + quintic tính f32; sai khác GPU/CPU do FMA ≤ 1 LSB 16-bit (kiểm TC-UNIT-FX-005).
- `κ` và octave bỏ được tính trên CPU theo level (P11 `LevelSelector`) và tỉ lệ export, truyền uniform.

### 2.4 Vignette & bám crop
- `ViewCoordMap` dựng trên CPU qua `GeomMap::map_source_to_view` (P10 REQ-P10-15, ≤ 1 ms/1 000 điểm ⇒ ≈ 17 ms, chỉ khi geometry đổi); upload RG32F 129². CHG P02 dirty N16 theo geometry (`contracts/schema-extension.md` §2).

### 2.5 Light leak
- Builtin: sinh CPU (rayon) 1024 px khi dùng lần đầu ≤ 80 ms, cache đĩa. Người dùng: `image` crate với `Limits` (max 8192², alloc ≤ 256 MB), PNG 8/16-bit, JPEG; ICC nhúng bỏ qua (giả định sRGB — ghi tooltip); resize Lanczos-3 về ≤ 2048; lưu PNG 16-bit linear? → lưu PNG 16-bit sRGB-encoded để nén tốt, chuyển linear khi nạp.

### 2.6 Phương án đã loại
| Phương án | Lý do loại |
|---|---|
| Grain bằng texture noise lát gạch | Lặp pattern (FR-110) |
| Grain bằng RNG theo thời gian | Không tất định (NFR-034) |
| Glow full-res Gaussian | > 12 ms @24MP cho bán kính lớn; khác preview/export |
| Rays N theo Tier | Preview ≠ export |
| Bitmap light leak từ thư viện ảnh miễn phí | Rủi ro license, kích thước installer |
| Vignette trong khung nguồn (không bám crop) | Vi phạm FR-111 |

## 3. Contracts
- `contracts/effects-math.md`, `contracts/effects_types.rs`, `contracts/leak-generators.md`, `contracts/schema-extension.md`.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit CPU ref | bất biến §10, σ grain, tự tương quan, halation hỗ trợ hữu hạn, pyramid | TC-UNIT-FX-001…010 |
| Unit schema | trường mới, migration | TC-UNIT-FX-011 |
| Unit i18n | key/tooltip | TC-UNIT-FX-012 |
| Golden | vignette crop, grain preview≈export, glow, halation, rays, leak, GPU vs CPU, tile vs full | TC-GOLD-FX-001…007 |
| Integration | texture người dùng, tile/adapter | TC-INT-FX-001, TC-INT-FX-002 |
| E2E | kéo điểm nguồn, panel a11y | TC-E2E-FX-001, TC-E2E-FX-002 |
| Perf | thời gian từng hiệu ứng, slider p95, VRAM | TC-PERF-FX-001, TC-PERF-FX-002 |

Bộ ảnh: G1–G8 của SPEC-P11/P05 (G8 = ảnh đèn đêm), ảnh tổng hợp xám đồng nhất 61MP, ảnh 3 đốm sáng, ảnh ngược sáng có mặt trời (CC0).

## 5. Rollout
- S7 MVP: grain + vignette (FR-110, FR-111) không cờ. v1: glow, halation (cờ `fx-light`), rays, leak (cờ `fx-rays-leak`) tới khi golden thẩm mỹ được duyệt.
- CHG P02 (schema + dirty) phải duyệt trước T-L03-09/10; grain/vignette không phụ thuộc trường mới trừ `seed`, `style`, `highlights` (có thể giao sau với mặc định).
- Hằng [ƯỚC LƯỢNG] hiệu chỉnh trước Review (Q1) — đổi hằng = tăng `impl_version` N16.

## 6. Rủi ro
| Rủi ro | Giảm thiểu |
|---|---|
| Hạt khác nhau preview/export (US-072) | κ + bỏ octave theo footprint; golden σ ±10 % |
| Hạt bị mềm do resample N17 | Đo; Q2 xem xét node sau N17 |
| Glow/halation ở 1/8 res thiếu chi tiết bán kính nhỏ | σ min ≈ 1,5 px pass; bán kính nhỏ nhất vẫn ≥ 1 px pass — kiểm golden |
| Hiệu năng iGPU | Pass toàn cục cache; kernel per-pixel hợp nhất |
