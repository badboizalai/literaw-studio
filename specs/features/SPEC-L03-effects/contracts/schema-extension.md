# Delta chờ CHG liên spec P02/L01 — N16 v1 (SPEC-L03)

CHG-0092 duyệt thiết kế L03. T-L03-01 phải chuẩn bị và áp CHG riêng đã duyệt cho P02/L01 trước khi đổi schema, quy tắc dirty và bảng preset. Nguồn kiểu là `crates/literaw-core/src/params/mod.rs`, hợp đồng sinh là `SPEC-P02/contracts/params.schema.json`.

## 1. Trường thêm vào params/2

| JSON Pointer | Kiểu | Khoảng / enum | Default / neutral | `x-literaw.amount` | Lớp preset (L01) | `x-literaw.i18n` |
|---|---|---|---|---|---|---|
| `/effects/grain/seed` | u32 | 0..4294967295, bước 1 | 0 | discrete | never | null (không control) |
| `/effects/vignette/highlights` | i16 | 0..100, bước 1 | 0 | lerp | yes (effects) | `effects.vignette.highlights` |
| `/effects/glow/mode` | `GlowMode` | `bloom`, `orton` | `bloom` | discrete | yes (effects) | `effects.glow.mode` |

Giữ section `DevelopParams.effects: Effects` với `Grain`, `EffVignette`, `Glow`, `Halation`. Các lá cũ đều i16 và giữ khoảng, default, step và Amount P02. Mọi lá mới dùng `x-literaw.node: N16`, tier `advanced`. Catalog bỏ seed ẩn khỏi manifest UI. Gán metadata i18n cho 5 lá cũ đang `null` theo bảng P02: `/effects/vignette/{feather,roundness}`, `/effects/glow/{radius,threshold}`, `/effects/halation/radius`. Giữ key `effects.glow.main` và `effects.halation.main` cho amount. T-L03-01 bổ sung đồng thời tool-leaf vi/en để catalog build được.

## 2. Dirty và halo

- `PathToNodeMap` vẫn dùng ánh xạ chính `/effects/*` → N16 và `/geometry/*`, `/lens/distortion` → N17. Khi N16 hoạt động, quy tắc dirty bổ sung phải hạ mốc chạy lại đến N16 nếu V, kích thước V hoặc distortion (kênh G) hiệu lực đổi. Tính cả orientation, kích thước nguồn và hiệu lực của lens profile. `lens.ca` chỉ đổi vị trí mẫu màu ở N17, không thuộc lưới kênh G N16.
- Dùng khóa lưới riêng theo `GeomMap` ở L0. Khóa output dùng đầu vào N15, params, dữ liệu hình học cần dùng và footprint grain. Khóa pass toàn cục dùng key N15 toàn khung L3, params chuẩn bị, kích thước V ảnh hưởng σ và phiên bản N16, độc lập ROI/level/quality đầu ra. Kiểm hit khi chỉ đổi ROI và miss khi đổi input L3/crop làm đổi σ.
- Giữ halo cục bộ N16 bằng 0 khi bloom/halation dùng pass toàn khung L3. CHG P02 cập nhật dòng N16 trong bảng `path-to-node.md` (cột halo vẫn còn ghi `4σ glow`) và ghi điều kiện dirty/global, không thêm ID.

## 3. Tương thích lưu trữ và preset

- Đây là thêm lá có default tương thích theo P13 `migrations.md` §1. Giữ `PARAMS_SCHEMA_VERSION = 2`, `SIDECAR_SCHEMA_VERSION = 3`. `serde(default)` hoặc đường đọc sparse hiện có nạp default khi thiếu; lớp lưu sidecar giữ lá lạ, kể cả snapshot. Không thêm migration hay field ngoài `params`.
- CHG cùng L01 cập nhật bảng `amount-rules.md` và preset rules để seed là `never`. Dùng `discrete` theo P02 CHG-007; `none` là alias cũ. L02 có thể dùng `/effects/vignette/highlights` sau CHG; `PostCropVignetteStyle` đi theo nhánh xấp xỉ của L02 vì v1 dùng exposure cố định.
- Rays, leak, vignette paint và `/effects/halation/threshold` được hoãn. V1 dùng ngưỡng halation nội bộ 80. Tái dùng validate và lỗi P02/F04 cho các lá có schema, không cấp IPC hoặc lỗi mới.
