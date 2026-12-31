---
id: CHG-0097
title: "SPEC-P02 — Delta tham số N16 v1, metadata i18n, dirty hình học và prep toàn cục"
spec: SPEC-P02
status: Approved
owner: Tech Lead
---
# CHG-0097 — Delta `SPEC-P02` cho hiệu ứng N16 v1 (`SPEC-L03`)

Tech Lead duyệt ngày 2026-12-31 theo ủy quyền của chủ dự án, không đổi nội dung đề xuất. CHG-0096 và CHG-0097 áp dụng cùng một PR.

## Bối cảnh

[CHG-0092](../CHG-0092-approve-effects/proposal.md) đã duyệt thiết kế [SPEC-L03](../../features/SPEC-L03-effects/spec.md) (REQ-L03-03, REQ-L03-21, AC-L03-12) và [hợp đồng mở rộng schema](../../features/SPEC-L03-effects/contracts/schema-extension.md). [SPEC-P02](../../features/SPEC-P02-processing-graph-params/spec.md) hiện ở trạng thái `Approved` nên T-L03-01 cần CHG riêng cho P02 trước khi cập nhật `DevelopParams`, sinh lại `params.schema.json` / `params.d.ts` và cập nhật [path-to-node.md](../../features/SPEC-P02-processing-graph-params/contracts/path-to-node.md).

## Thay đổi đề xuất

### 1. Bổ sung 3 lá vào `DevelopParams.effects` (`params/2.json`)

Giữ nguyên cấu trúc `DevelopParams.effects: Effects` (`Grain`, `EffVignette`, `Glow`, `Halation`) và mọi lá `i16` hiện có (khoảng, mặc định, step, `x-literaw.amount`). Bổ sung đúng 3 lá với `x-literaw.node = "N16"` và `tier = "advanced"`:

| JSON Pointer | Kiểu | Khoảng / enum | Default / neutral | `x-literaw.amount` | `x-literaw.i18n` |
|---|---|---|---|---|---|
| `/effects/grain/seed` | `u32` | `0..4294967295`, bước 1 | `0` | `discrete` | `null` (ẩn khỏi catalog/manifest UI) |
| `/effects/vignette/highlights` | `i16` | `0..100`, bước 1 | `0` | `lerp` | `effects.vignette.highlights` |
| `/effects/glow/mode` | `GlowMode` (`bloom` \| `orton`) | enum `snake_case` | `bloom` | `discrete` | `effects.glow.mode` |

### 2. Gán metadata `x-literaw.i18n` cho 5 lá hiện đang `null`

Theo bảng mục §3 của [path-to-node.md](../../features/SPEC-P02-processing-graph-params/contracts/path-to-node.md), gán key cho 5 lá hiện có và gỡ 5 dòng tương ứng khỏi bảng key còn thiếu:

- `/effects/vignette/feather` → `effects.vignette.feather`
- `/effects/vignette/roundness` → `effects.vignette.roundness`
- `/effects/glow/radius` → `effects.glow.radius`
- `/effects/glow/threshold` → `effects.glow.threshold`
- `/effects/halation/radius` → `effects.halation.radius`

Giữ nguyên `effects.glow.main` và `effects.halation.main` cho amount. T-L03-01 bổ sung đồng thời 7 tool-leaf 4 trường vi/en tương ứng (5 lá trên + `effects.vignette.highlights` + `effects.glow.mode`) để catalog và kiểm tra i18n build sạch. Catalog bỏ `/effects/grain/seed` (`i18n: null`) khỏi manifest UI.

### 3. Quy tắc dirty, `NodeDesc::is_global` và halo của N16

Cập nhật [path-to-node.md](../../features/SPEC-P02-processing-graph-params/contracts/path-to-node.md), không thêm ID node mới:

- **Ánh xạ chính:** giữ `/effects/*` → `N16` và `/geometry/*`, `/lens/distortion`, `/lens/ca` → `N17`.
- **Dirty có điều kiện của N16:** khi N16 hoạt động (dùng tọa độ khung V hoặc kích thước `D_V`), thay đổi hình học hiệu lực làm đổi V, `D_V` hoặc distortion kênh G (gồm `geometry.*`, `orientation`, kích thước nguồn, hiệu lực `lens.profile`/`lens.distortion`) phải hạ mốc chạy lại xuống `N16`. `lens.ca` chỉ đổi vị trí mẫu màu ở `N17`, không thuộc lưới kênh G của `N16` và không vô hiệu `N16`.
- **Khóa cache:** lưới `ViewCoordMap` dùng khóa riêng theo `GeomMap` ở L0; khóa output N16 gồm đầu vào N15, tham số N16, dữ liệu hình học cần dùng và footprint grain; giữ `CacheClass::None` cho output N16.
- **Pass toàn cục L3 (`NodeDesc::is_global`):** đăng ký `N16` cùng `N08`/`N10` để chuẩn bị field glow/halation trên đầu ra N15 toàn khung ở L3. Khóa pass toàn cục phụ thuộc khóa N15 toàn khung L3, tham số chuẩn bị, kích thước V ảnh hưởng σ và `impl_version` của N16, độc lập ROI/level/quality đầu ra (hit khi chỉ đổi ROI, miss khi đổi đầu vào L3 hoặc crop làm đổi σ).
- **Halo cục bộ N16:** cập nhật cột `Halo @L0 (px)` của dòng `N16` trong §1 từ `4σ glow` sang `0` vì bloom/halation dùng pass toàn khung L3.

### 4. Tương thích lưu trữ và xác thực

- Đây là thay đổi cộng thêm lá có giá trị mặc định tương thích theo [P13 migrations.md](../../features/SPEC-P13-sidecar-history/contracts/migrations.md) §1: giữ nguyên `PARAMS_SCHEMA_VERSION = 2` và `SIDECAR_SCHEMA_VERSION = 3`, không thêm hàm migration.
- `serde(default)` và đường đọc sparse nạp mặc định cho sidecar/snapshot cũ, đồng thời giữ nguyên trường lạ.
- Validate dùng lại đường hiện hành của P02/F04 (`E_INVALID_ARG`, JSON Pointer `path`, `common.error.invalid_arg`), không thêm IPC hay mã lỗi mới.

## Phạm vi áp dụng sau khi duyệt

- **T-L03-01:** cập nhật `crates/literaw-core/src/params/` (`mod.rs`, validate/sparse), sinh lại `SPEC-P02/contracts/{params.schema.json,params.d.ts}`, cập nhật `path-to-node.md`, thêm locale vi/en + artifact sinh, bổ sung test `TC-UNIT-FX-011`.
- **T-L03-03 / T-L03-07:** nối quy tắc dirty hình học và đăng ký `NodeDesc::is_global` / `GlobalPasses` L3 vào runtime (`TC-UNIT-FX-003`, `TC-INT-FX-002`).

## Tiêu chí duyệt

- Ba lá mới và năm metadata i18n khớp `SPEC-L03/contracts/schema-extension.md` và `contracts/effects_types.rs`.
- `params.schema.json` và `params.d.ts` sinh sạch bằng `gen-contracts`, không đổi `PARAMS_SCHEMA_VERSION = 2` hay `SIDECAR_SCHEMA_VERSION = 3`.
- `TC-UNIT-FX-011` xác minh schema/catalog, round-trip sidecar/snapshot cũ, giữ trường lạ và lỗi JSON Pointer.
