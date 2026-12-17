# CHG đề xuất cho SPEC-P02 — mở rộng `effects.*` và dirty N16 theo geometry (SPEC-L03)

Status: Draft — **đề xuất**, không sửa spec P02 tại đây (tạo `specs/changes/CHG-nnnn-effects-schema` khi duyệt). Liên quan DEC đề xuất L-7 (khung tọa độ), L-8 (seed), L-11 (schema).

## 1. Trường mới / đổi
| Path | Kiểu | Khoảng | Mặc định (neutral) | `x-literaw.amount` | Lớp preset (L01) | Key i18n |
|---|---|---|---|---|---|---|
| `/effects/grain/seed` | u32 | 0..2³²−1 | 0 | none | never | `effects.grain.seed` |
| `/effects/vignette/style` | enum | exposure, paint | exposure | discrete | yes | `effects.vignette.style` |
| `/effects/vignette/highlights` | f32 | 0..100 | 0 | lerp | yes | `effects.vignette.highlights` |
| `/effects/glow/mode` | enum | bloom, orton | bloom | discrete | yes | `effects.glow.mode` |
| `/effects/halation/threshold` | f32 | 0..100 | 80 | lerp | yes | `effects.halation.threshold` |
| `/effects/rays/amount` | f32 | 0..100 | 0 | lerp | yes | `effects.rays.amount` |
| `/effects/rays/length` | f32 | 0..100 | 50 | lerp | yes | `effects.rays.length` |
| `/effects/rays/threshold` | f32 | 0..100 | 75 | lerp | yes | `effects.rays.threshold` |
| `/effects/rays/decay` | f32 | 0..100 | 50 | lerp | yes | `effects.rays.decay` |
| `/effects/rays/x`, `/effects/rays/y` | f32 | 0..1 | 0,5 / 0,2 | none | never | `effects.rays.source` |
| `/effects/leak/amount` | f32 | 0..100 | 0 | lerp | yes | `effects.leak.amount` |
| `/effects/leak/texture_id` | string? | `builtin:*` \| `k_[0-9a-f]{16}` | null | discrete | yes (asset L01) | `effects.leak.texture` |
| `/effects/leak/blend` | enum | screen, add | screen | discrete | yes | `effects.leak.blend` |
| `/effects/leak/rotation` | enum | 0, 90, 180, 270 | 0 | discrete | yes | `effects.leak.rotation` |
| `/effects/leak/flip` | bool | — | false | discrete | yes | `effects.leak.flip` |
| `/effects/leak/scale` | f32 | 0,5..2 | 1 | lerp | yes | `effects.leak.scale` |
| `/effects/leak/offset_x`, `/offset_y` | f32 | −1..1 | 0 | lerp | yes | `effects.leak.offset` |

## 2. Dirty
- Thêm quy tắc `path-to-node.md` §2: thay đổi `/geometry/*` hoặc `/lens/distortion` làm dirty **N16** (ngoài N17) **khi** N16 đang bật vignette/grain/leak/rays — vì `ViewCoordMap` đổi. Cache key N16 chứa `ViewCoordMap.key`.

## 3. Migration (P13)
- `params_schema_version` +1; `migrate_params_vN` điền mặc định cho trường mới; pixel với sidecar cũ bit-identical (AC-L03-12).

## 4. Ảnh hưởng consumer
- L01 `amount-rules.md`: nhóm `effects` thêm path mới; `grain.seed`, `rays.x/y` = never.
- L02: `PostCropVignetteStyle`, `PostCropVignetteHighlightContrast` dùng `style`, `highlights`.
- U-spec panel Hiệu ứng: control mới (Tier 3 cho rays/leak).
