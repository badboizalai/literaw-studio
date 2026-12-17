# Bảng lớp preset, nhóm và loại Amount — SPEC-L01

Status: Draft · Nguồn sự thật: `x-literaw` trong `params.schema.json` (SPEC-P02) **cộng** hai thuộc tính mới đề xuất `x-literaw.preset` (`yes|opt_in|never`) và `x-literaw.group` (CHG P02 đề xuất, chưa có CHG — spec §9 Q1); loại Amount `lerp_mired`/`lerp_polar`/`discrete` theo CHG-007 (REQ-P02-42). Bảng dưới là bản đọc cho người; bản máy sinh từ schema và có test so khớp (REQ-L01-03).

## 1. Nhóm (FR-123)
| Nhóm | Key i18n | Section P02 | Lớp | Mặc định khi áp |
|---|---|---|---|---|
| `tone` | `preset.group.tone` | `exposure.ev`, `tone.{highlights, shadows, whites, blacks, contrast}`, `curve.*`, `presence.{texture, clarity, dehaze}` | yes | chọn nếu preset có path |
| `color` | `preset.group.color` | `profile.{id, intensity}`, `hsl.*`, `vibrance`, `saturation`, `grading.*`, `presence.skin_protect` | yes | chọn nếu có |
| `look` | `preset.group.look` | `look.{lut_id, amount, skin_protect, film_sim}` (+ `skin_protect_scope`, CHG-007) | yes | chọn nếu có |
| `detail` | `preset.group.detail` | `sharpen.*`, `denoise.{luma, luma_detail, chroma, mode, ai_strength}` | yes | chọn nếu có |
| `effects` | `preset.group.effects` | `effects.*` (gồm trường mới của SPEC-L03) | yes | chọn nếu có |
| `wb` | `preset.group.wb` | `wb.{mode, temp_k, tint}` (tuyệt đối hoặc tương đối) | opt_in | **không chọn** |
| `retouch` | `preset.group.retouch` | `retouch_recipe` (không phải `retouch.layers`) | opt_in | **không chọn** |
| `optics` | `preset.group.optics` | `lens.{enable, ca, vignette, distortion}` | opt_in | **không chọn** |
| `crop_aspect` | `preset.group.crop_aspect` | `geometry.crop.aspect` | opt_in | **không chọn** |

`tone.method`, `exposure.hl_reconstruct` thuộc `tone` nhưng lớp `opt_in` (đổi thuật toán, không phải look).

## 2. Lá lớp `never`
`geometry.crop.{x, y, w, h, angle}`, `geometry.rotate`, `geometry.flip_h`, `geometry.perspective.*`, `lens.profile_id`, `demosaic.method`, `masks[]`, `retouch.layers[]`, section `heal` (CHG-006). Ghi chú: `effects.leak.offset_*` tương đối khung V (post-crop) nên lớp `yes`; `effects.rays.{x, y}` (điểm nguồn tia sáng gắn với nội dung ảnh, khung O) lớp `opt_in` trong nhóm `effects`.

## 3. Loại Amount (REQ-L01-05)
| Loại | Áp cho | Công thức (t = amount/100 ∈ [0, 2]) | Kẹp |
|---|---|---|---|
| `lerp` | số nguyên/thực có `x-literaw.amount = lerp` | `v = A + t·(B − A)`, làm tròn theo `step` (half away from zero) | [min, max] |
| `lerp_mired` | `wb.temp_k` | `m = (1 − t)·10⁶/T_A + t·10⁶/T_B`; `T = 10⁶/m`, làm tròn step 50; nếu m ≤ 20 ⇒ 50 000 | [2 000, 50 000] |
| `lerp_points` | `curve.{rgb, r, g, b}` | `curve::lerp(A, B, t)` — REQ-P06-11 | y ∈ [0, 1], không giảm |
| `lerp_polar` | cặp `grading.<zone>.{h, s}` | `p_X = s_X·(cos h_X, sin h_X)`, `p = p_A + t(p_B − p_A)`, `s = clamp(|p|, 0, 100)`, `h = |p| < 0,5 ? h_B : atan2(p)` làm tròn 1° — P07 plan §2.11 | s ∈ [0, 100], h ∈ [0, 360) |
| `scale` | `look.amount` | nếu `(lut_id, film_sim)` của A = B: như `lerp`; ngược lại `v = round(B·t)` | [0, 200] |
| `discrete` | enum, bool, chuỗi, id (`lut_id`, `film_sim`, `profile.id`, `wb.mode`, `denoise.mode`, `glow.mode`, `leak.texture_id`, `leak.blend`, …) | t = 0 ⇒ A; t > 0 ⇒ B | — |
| `no_extrapolate` (biến thể) | `look.skin_protect`, `retouch_recipe.*` | `v = A + min(t, 1)·(B − A)` | như gốc |

Ghi chú:
- `wb` tương đối được **giải trước** thành B tuyệt đối (REQ-L01-13) rồi mới nội suy `lerp_mired`.
- Mảng có cấu trúc khác (`curve.parametric.splits`) dùng `discrete` (CHG-007: P02 đổi `none` → `discrete`, đọc alias `none`).
- Với t > 1, `lerp_points` theo P06; `lerp_polar` ngoại suy vector rồi kẹp s.
- Thứ tự tính không phụ thuộc thứ tự khóa JSON (tất định — REQ-L01-25).

## 4. `retouch_recipe` (nhóm `retouch`, opt_in)
`{ level: 0..3, skin_tone?: keep|cool_white|warm_white|cream|honey, skin_tone_amount?: 0..100 }` → gọi `ret_apply_auto{level, skinTone}` (R01–R03) trong cùng patch; cường độ lớp nhân `min(t, 1)` (REQ-L01-12). Context Profile (L04) có thể chặn (`corporate`: không tự áp `skin_tone` — REQ-R03-13).

## 5. Ánh xạ từ dữ liệu nghiên cứu (dùng bởi SPEC-L04)
| Trường nghiên cứu (`presets_vn.json`/`presets_cn.json`) | Path L01 | Quy tắc |
|---|---|---|
| `tone.exposure` | `exposure.ev` | trực tiếp |
| `tone.{contrast, highlights, shadows, whites, blacks}` | `tone.*` | trực tiếp |
| `presence.{vibrance, saturation}` | `vibrance`, `saturation` | trực tiếp |
| `effects.{clarity, texture}` | `presence.{clarity, texture}` | trực tiếp |
| `effects.grain`, `grain_size`, `grain_roughness` | `effects.grain.{amount, size, roughness}` | trực tiếp |
| `effects.vignette`, `vignette_midpoint`, `vignette_roundness` | `effects.vignette.{amount, midpoint, roundness}` | trực tiếp |
| `effects.halation` | `effects.halation.amount` | trực tiếp |
| `effects.chromatic_aberration`, `effects.date_stamp` | — | không hỗ trợ ⇒ bỏ + ghi `provenance.dropped_fields` |
| `curve.rgb` (0–255) | `curve.rgb` [0, 1] | P06 §7 (chia 255, làm tròn 1e-4) |
| `hsl.<band>.{h, s, l}` | `hsl.<band>.*` | trực tiếp (band trùng tên) |
| `grading.{shadows, highlights}.{h, s}`, `grading.midtones` | `grading.{shadows, highlights, mids}` | `midtones` ⇒ `mids` |
| `grading.balance` | `grading.balance` | trực tiếp |
| `wb.{temp, tint, relative:true}` | `wb.relative.{temp_mired_delta, tint_delta}` | `−3·temp`, `tint` `[ƯỚC LƯỢNG]` (spec Q4) |
| `skin_protect` (0–1) | `skin_protect` (0–100) | ×100 |
| `amount_default` | `amount_default` | trực tiếp (≤ 100) |
| `context`, `avoid_context` | `context`, `avoid_context` | ánh xạ sang id Context Profile (L04 `contracts/trend-pack-manifest.md`) |
| `source`, `verified_from_source`, `unsourced_fields`, `confidence`, `source_note` | `provenance.*` | trực tiếp |
