# PathToNodeMap, node registry & quy tắc dirty — SPEC-P02

Status: Draft · v0.5 (áp CHG-001/-003/-005/-006/-007, 2026-12-17) · Nguồn: `params.schema.json` (`x-literaw.node`) → sinh `PathToNodeMap` lúc build (REQ-P02-10). Bảng dưới là **bản đọc cho người**; bản máy sinh từ schema và có test so khớp.

## 1. Node registry (N00–N20 trừ N03, + N04N, N04R, N10D, A01–A05)
| Node | Tên | Section tham số | Cache class | Halo @L0 (px) | Spec thuật toán | Ghi chú |
|---|---|---|---|---|---|---|
| N00 | Decode | — (`ctx.source`) | high (CPU RAM) | 0 | P01 | key = fast_hash + decoder version |
| N01 | Black/White + CFA normalise | — | none | 0 | P03 | từ metadata P01 |
| N02 | Lens vignetting | `lens.*` trừ `distortion`, `ca` | none | 2 | P10 | `lens.ca*` → N17 (CHG-005) |
| N03 | (bỏ trống) | — | — | — | — | Denoise trước demosaic bị bỏ (DEC-054, CHG-005); mã N03 không tái dùng |
| N04 | Demosaic + giai đoạn H | `demosaic.*`, `exposure.hl_reconstruct` (+ `quality`) | high | 16–24 (+ halo giai đoạn H theo P05: 0 với off/clip, ≤ 8 với opposed) | P03 / P05 | ★★ pyramid dựng sau N04 **đã gồm giai đoạn H** (pyramid L1–L4 lấy sau H, P11); key ext `hl_mode` + `HighlightStage.impl_version` (REQ-P02-35) |
| N04N | Denoise cổ điển (sau demosaic) | `denoise.*` | high (theo tầng pyramid) | 126 | P09 / M0x (AI) | ★ sau N04 (và sau pyramid — chạy ở level L với σ_L, DEC-152), trước N04R/N05; nguồn RGB: chạy trên ảnh đã nạp (REQ-P02-39) |
| N04R | Heal / Clone / Remove | `heal.ops[]` | high (theo từng op) | bán kính vùng nguồn tối đa của op (M06; tile planner dùng `source_bbox`) | M06 | sau N04N, trước N05; key nối chuỗi qua op chồng lấn phía trước (REQ-P02-40) |
| N05 | White balance | `wb.*` | — (fused N05+N06) | 0 | P05 | |
| N06 | Camera→Working | `profile.*` | high | 0 | P04 | ★ "scene-linear base" |
| N07 | Exposure | `exposure.*` trừ `hl_reconstruct` | none | 0 | P05 | `hl_reconstruct` thuộc N04 (DEC-036, CHG-003) |
| N08 | Tone HL/Sh/W/B/Contrast | `tone.*` | high | pyramid | P05 | ★ |
| N09 | Tone curve | `curve.*` | none (fusion) | 0 | P06 | |
| N10 | Texture/Clarity/Dehaze | `presence.*` | none | pyramid | P05 | |
| N10D | Detail sharpen | `sharpen.*` | none | `max(⌈3σ⌉, 4)` khi `mask > 0`, `⌈3σ⌉` khi `mask = 0` (REQ-P09-13, CHG-0023) | P09 | chính thức: sau N10, trước N11 (DEC-055, CHG-005) |
| N11 | HSL & Vibrance/Saturation | `hsl.*`, `vibrance`, `saturation` | none (fusion) | 0 | P07 | |
| N12 | Color grading | `grading.*` | none (fusion) | 0 | P07 | |
| N13 | Look/Profile LUT | `look.*` | none (fusion) | 0 | P08 | |
| N14 | Local adjustments | `masks[i].*` (+ input mask từ A04) | high per mask (mask texture) | theo feather | M01 | dirty theo mask i; có cạnh dữ liệu phụ từ A04 (REQ-P02-24) |
| N15 | Retouch layers | `retouch.layers[j].*` (+ input mask từ A04) | high | theo layer | R0x | R01–R05 (layer da/mắt/liquify); **không** chứa heal/clone/remove (→ N04R, CHG-006) |
| N16 | Effects | `effects.*` | none | 0 | L03 | Glow và halation chuẩn bị toàn khung L3 (CHG-0097) |
| N17 | Geometry (+ distortion + TCA) | `geometry.*`, `lens.distortion`, `lens.ca` | none | 2 (bilinear) / 3 (Lanczos) | P10 | 1 lần resample (bilinear preview / Lanczos-3 thích ứng export) |
| N18 | Output transform | — (`ctx.display` khi preview; export settings P12) | none | 0 | P04/P12 | không thuộc DevelopParams |
| N19 | Sharpen & resize (export) | — (export settings) | none | 3σ | P12 | |
| N20 | Encode | — (export settings) | none | 0 | P12 | chỉ export |
| A01 | AnalysisImage | `geometry.orientation`, `lens.profile` (id) | normal | — | P11 / M03 | nền, ngoài chuỗi pixel; sRGB8 cạnh dài 2048 (CHG-001) |
| A02 | FaceAnalysis | `ai.face.*` | high + `AiResultCache` đĩa | — | M03 | input A01 |
| A03 | PersonParsing | `ai.parsing.*` | high + `AiResultCache` đĩa | — | M04 | input A01, A02 |
| A04 | MaskRefine | — (key theo `(class, face_idx, level, roi)`) | none | — | M04 | GPU, chạy theo level/tile; cấp mask cho N14/N15 |
| A05 | SceneSegmentation | — (options `mask_ai_generate` + `faceset_hash?` trong key) | high + `AiResultCache` đĩa | — | M05 | input A01 (+ A02); lớp `person`/`subject`/`sky`, upsample qua A04; chạy nền như A01–A03 (DEC-156) |

Thứ tự topo (preview): N00 → N01 → N02 → N04 → [pyramid] → N04N(L) → N04R(L) → N05 → N06 → N07 → N08 → N09 → N10 → N10D → N11 → N12 → N13 → {A01 → A02 → A03 → A05 → A04} → N14 → N15 → N16 → N17 → N18. Export thêm N19 → N20. A01–A03 chạy nền bất đồng bộ; A04 theo level/tile.
Ghi chú: `lens.distortion` và `lens.ca*` đổi → dirty **N17** (không N02) vì distortion/TCA áp khi resample; các trường `lens.*` khác → N02. `/exposure/hl_reconstruct` → **N04** (các path khác của `exposure.*` → N07). `/heal/*` → N04R. `/ai/face/*` → A02, `/ai/parsing/*` → A03; `/geometry/orientation` và `/lens/profile` dirty thêm A01.
NodeId hợp lệ: `^(N\d{2}[DNR]?|A\d{2})$`. Nguồn RGB: N00–N04 thay bằng node nạp RGB; N04N, N04R, A01–A04 vẫn chạy trên ảnh đã nạp.

## 2. Quy tắc dirty & cache
1. `changed_paths(patch)` lấy từ diff trước/sau (không từ patch thô) → path lá dạng JSON Pointer (`/tone/shadows`).
2. Map path → node bằng tiền tố dài nhất (`/lens/distortion` → N17 trước `/lens` → N02).
3. `first_dirty = min_topo(nodes)`; mọi node ≥ first_dirty theo topo bị coi là dirty **chỉ khi** cache key của chúng đổi — vì key chứa key input, đây là hệ quả tự nhiên (không cần cờ riêng).
3a. Quy tắc riêng nút phụ: A01–A03 chỉ dirty bởi path thuộc sections của chúng (A01: `geometry.orientation`, `lens.profile`; A02: `ai.face.*`; A03: `ai.parsing.*`); dirty A02 lan A03 → A04 → N14, N15; dirty N14/N15 **không** lan ngược về A*. Đổi exposure/WB/HSL/LUT/curve/crop không dirty A* (span `node{id:"A03"}` = 0). Key A01–A03 theo REQ-P02-26 (không có working space/adapter), A04 kế thừa key A03 + `(class, face_idx, level, roi)`. Hiện thực: `PipelineGraph::aux_dirty` (theo `sections` trong registry; A05 nằm trong chuỗi lan vì có input A01, A02), độc lập với `first_dirty`.
3b. `hl_reconstruct` đổi → dirty N04 trở xuống (không dirty N07 riêng); `exposure.ev` đổi → N04 hit. `denoise.*` đổi → N04 hit, N04N trở xuống chạy. `heal.ops[k]` đổi → chỉ vùng op k và các op chồng lấn phía sau (trực tiếp/bắc cầu, `heal_dirty_ops` + khóa nối chuỗi `heal_op_keys`/`heal_patch_key` đồng bộ M06 `heal_types.rs`); tham số develop từ N05 trở xuống đổi → N04R hit.
3c. `params_hash(sections)` hỗ trợ section con theo path: `sections(N04)` = [`demosaic`, `exposure.hl_reconstruct`]; `sections(N07)` = `exposure` loại `hl_reconstruct`. Key ext N04 = `hl_mode` + `HighlightStage.impl_version` (bỏ khi `hl_mode=off`). Key N13 thêm `look.skin_protect_scope`; N13 với `color_stack` phụ thuộc đầu vào N11 (dirty từ N11).
3d. N16 hoạt động và dùng tọa độ hoặc kích thước khung V: thay đổi hình học hiệu lực làm đổi V, D_V hoặc distortion kênh G hạ `first_dirty` xuống N16 nếu mốc hiện tại muộn hơn. Xét `geometry.*`, orientation, kích thước nguồn và hiệu lực của `lens.profile`/`lens.distortion`. `lens.ca` chỉ thay đổi vị trí mẫu màu ở N17. Ánh xạ chính giữ `/effects/*` → N16 và `/geometry/*`, `/lens/distortion`, `/lens/ca` → N17 (CHG-0097).
4. `masks[i]` đổi → chỉ mask texture i invalid; output N14 invalid (key chứa hash mọi mask).
5. `ctx` đổi (display profile, working space, adapter CPU/GPU, quality) → key mọi node bị ảnh hưởng đổi.
5a. Sau áp CHG-003/-005: bump `impl_version` N02, N04, N04N (mới), N07, N17 để vô hiệu cache cũ (path tham số không đổi ⇒ không cần migration sidecar).
6. Node `impl_version` tăng (đổi thuật toán) → cache cũ tự miss; thumbnail/preview đĩa (U02) dùng `impl_version` tổng hợp.
7. Không dùng thời gian/con trỏ/địa chỉ texture trong key (xác định).

### N16 — Khóa hình học và pass toàn cục (CHG-0097)

- `ViewCoordMap` dùng khóa riêng theo `GeomMap` ở L0. Khóa output N16 gồm đầu vào N15, tham số N16, hình học cần dùng và footprint grain. Output giữ `CacheClass::None`.
- `NodeDesc::is_global` đăng ký N16 cùng N08/N10 để chuẩn bị glow và halation từ đầu ra N15 toàn khung ở L3. Khóa pass gồm khóa N15 toàn khung L3, tham số chuẩn bị, kích thước V ảnh hưởng σ và `impl_version` N16. Đổi ROI, level hoặc quality đầu ra tái sử dụng pass. Đổi đầu vào L3 hoặc crop làm đổi σ cần chuẩn bị lại. Halo cục bộ N16 bằng 0.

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
| `/look/skin_protect_scope` | `edit.hsl.skin_protect_scope` |
| `/denoise/luma_detail` | `edit.detail.denoise_luma_detail` |
| `/denoise/ai_strength` | `edit.detail.ai_denoise_strength` |
| `/geometry/perspective/{v,h,rotate,scale}` | `edit.crop.perspective_v`, `…_h`, `…_rotate`, `…_scale` (hoặc gộp `edit.crop.auto_upright` cho chế độ tự động) |
| `/demosaic/method` | `edit.detail.demosaic_method` |

Ghi chú ánh xạ chưa chắc chắn (review Content): `look.skin_protect` → `edit.hsl.skin_protect` (key có sẵn, cần xác nhận nghĩa "bảo vệ da khi áp look/LUT"); `curve.r/g/b` → `edit.curve.channel` (1 key cho bộ chọn kênh).
CI (T-P02-03): lá có control mà `i18n=null` và không nằm trong bảng này → fail; nằm trong bảng → warning tới khi bổ sung.
