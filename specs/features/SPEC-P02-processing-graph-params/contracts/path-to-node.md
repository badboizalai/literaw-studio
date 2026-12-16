# PathToNodeMap, node registry & quy tắc dirty — SPEC-P02

Status: Draft · Nguồn: `params.schema.json` (`x-literaw.node`) → sinh `PathToNodeMap` lúc build (REQ-P02-10). Bảng dưới là **bản đọc cho người**; bản máy sinh từ schema và có test so khớp.

## 1. Node registry (N00–N20 + N10D tạm)
| Node | Tên | Section tham số | Cache class | Halo @L0 (px) | Spec thuật toán | Ghi chú |
|---|---|---|---|---|---|---|
| N00 | Decode | — (`ctx.source`) | high (CPU RAM) | 0 | P01 | key = fast_hash + decoder version |
| N01 | Black/White + CFA normalise | — | none | 0 | P03 | từ metadata P01 |
| N02 | Lens (vignette, TCA; distortion gộp N17) | `lens.*` | none | 2 | P10 | |
| N03 | Denoise | `denoise.*` | high | 32 | P09 / M0x (AI) | ★ |
| N04 | Demosaic | `demosaic.*` (+ `quality`) | high | 16–24 | P03 | ★★ pyramid dựng sau N04 |
| N05 | White balance | `wb.*` | — (fused N05+N06) | 0 | P05 | |
| N06 | Camera→Working | `profile.*` | high | 0 | P04 | ★ "scene-linear base" |
| N07 | Exposure & HL reconstruct | `exposure.*` | none | 4 | P05 | |
| N08 | Tone HL/Sh/W/B/Contrast | `tone.*` | high | pyramid | P05 | ★ |
| N09 | Tone curve | `curve.*` | none (fusion) | 0 | P06 | |
| N10 | Texture/Clarity/Dehaze | `presence.*` | none | pyramid | P05 | |
| N10D | Detail sharpen (**tạm**, Q-P02-04) | `sharpen.*` | none | 3σ | P09 | |
| N11 | HSL & Vibrance/Saturation | `hsl.*`, `vibrance`, `saturation` | none (fusion) | 0 | P07 | |
| N12 | Color grading | `grading.*` | none (fusion) | 0 | P07 | |
| N13 | Look/Profile LUT | `look.*` | none (fusion) | 0 | P08 | |
| N14 | Local adjustments | `masks[i].*` | high per mask (mask texture) | theo feather | M01 | dirty theo mask i |
| N15 | Retouch layers | `retouch.layers[j].*` | high | theo layer | R0x | |
| N16 | Effects | `effects.*` | none | 4σ glow | L0x | |
| N17 | Geometry (+ distortion N02) | `geometry.*`, `lens.distortion` | none | 2 (bilinear) / 3 (Lanczos) | P10 | 1 lần resample |
| N18 | Output transform | — (`ctx.display` khi preview; export settings P12) | none | 0 | P04/P12 | không thuộc DevelopParams |
| N19 | Sharpen & resize (export) | — (export settings) | none | 3σ | P12 | |
| N20 | Encode | — (export settings) | none | 0 | P12 | chỉ export |

Thứ tự topo (preview): N00 → N01 → N02 → N03 → N04 → [pyramid] → N05 → N06 → N07 → N08 → N09 → N10 → N10D → N11 → N12 → N13 → N14 → N15 → N16 → N17 → N18. Export thêm N19 → N20.
Ghi chú: `lens.distortion` đổi → dirty **N17** (không N02) vì distortion áp khi resample; các trường `lens.*` khác → N02.

## 2. Quy tắc dirty & cache
1. `changed_paths(patch)` lấy từ diff trước/sau (không từ patch thô) → path lá dạng JSON Pointer (`/tone/shadows`).
2. Map path → node bằng tiền tố dài nhất (`/lens/distortion` → N17 trước `/lens` → N02).
3. `first_dirty = min_topo(nodes)`; mọi node ≥ first_dirty theo topo bị coi là dirty **chỉ khi** cache key của chúng đổi — vì key chứa key input, đây là hệ quả tự nhiên (không cần cờ riêng).
4. `masks[i]` đổi → chỉ mask texture i invalid; output N14 invalid (key chứa hash mọi mask).
5. `ctx` đổi (display profile, working space, adapter CPU/GPU, quality) → key mọi node bị ảnh hưởng đổi.
6. Node `impl_version` tăng (đổi thuật toán) → cache cũ tự miss; thumbnail/preview đĩa (U02) dùng `impl_version` tổng hợp.
7. Không dùng thời gian/con trỏ/địa chỉ texture trong key (xác định).

## 3. Key i18n còn thiếu (cần SPEC-F05/Content bổ sung, đủ 4 trường vi/en)
Lá có `x-literaw.i18n = null` và **có control UI** (lá không có control như `geometry.crop.x/y/w/h` hay h/s/l của wheel dùng key cha thì không cần):

| Path | Key đề xuất |
|---|---|
| `/wb/mode` | `edit.basic.wb_mode` |
| `/profile/intensity` | `edit.profile.intensity` |
| `/exposure/hl_reconstruct` | `edit.basic.highlight_recovery` |
| `/tone/method` | `edit.basic.tone_method` |
| `/presence/skin_protect` | `edit.basic.texture_skin_protect` |
| `/look/film_sim` | `edit.profile.film_sim` |
| `/denoise/luma_detail` | `edit.detail.denoise_luma_detail` |
| `/denoise/ai_strength` | `edit.detail.ai_denoise_strength` |
| `/geometry/perspective/{v,h,rotate,scale}` | `edit.crop.perspective_v`, `…_h`, `…_rotate`, `…_scale` (hoặc gộp `edit.crop.auto_upright` cho chế độ tự động) |
| `/effects/vignette/{feather,roundness}` | `effects.vignette.feather`, `effects.vignette.roundness` |
| `/effects/glow/{radius,threshold}` | `effects.glow.radius`, `effects.glow.threshold` |
| `/effects/halation/radius` | `effects.halation.radius` |
| `/demosaic/method` | `edit.detail.demosaic_method` |

Ghi chú ánh xạ chưa chắc chắn (review Content): `look.skin_protect` → `edit.hsl.skin_protect` (key có sẵn, cần xác nhận nghĩa "bảo vệ da khi áp look/LUT"); `curve.r/g/b` → `edit.curve.channel` (1 key cho bộ chọn kênh).
CI (T-P02-03): lá có control mà `i18n=null` và không nằm trong bảng này → fail; nằm trong bảng → warning tới khi bổ sung.
