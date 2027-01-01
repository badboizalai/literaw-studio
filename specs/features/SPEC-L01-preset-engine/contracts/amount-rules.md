# Bảng lớp preset, nhóm và loại Amount — SPEC-L01

Status: Approved (CHG-0051). Hai nguồn: loại Amount, min/max/step đọc từ `x-literaw` của `params_schema()` (SPEC-P02, `AmountRule`); lớp preset và nhóm là bảng §1–§2, hiện thực ở `literaw-preset/src/rules.rs`. Test TC-UNIT-PRESET-021 đi qua mọi lá của `params_schema()` và fail nếu có lá không nằm trong bảng, nên spec nào thêm lá mới (vd. SPEC-L03) phải thêm dòng vào bảng này trong cùng CHG.

## 1. Nhóm (FR-123)
| Nhóm | Key i18n | Section P02 | Lớp | Mặc định khi áp |
|---|---|---|---|---|
| `tone` | `preset.group.tone` | `exposure.ev`, `tone.{highlights, shadows, whites, blacks, contrast}`, `curve.*`, `presence.{texture, clarity, dehaze}` | yes | chọn nếu preset có path |
| `color` | `preset.group.color` | `profile.{id, intensity}`, `hsl.*`, `vibrance`, `saturation`, `grading.*`, `presence.skin_protect` ¹ | yes | chọn nếu có |
| `look` | `preset.group.look` | `look.{lut_id, amount, film_sim}`, `look.{skin_protect, skin_protect_scope}` ¹ | yes | chọn nếu có |
| `detail` | `preset.group.detail` | `sharpen.*`, `denoise.{luma, luma_detail, chroma, mode, ai_strength}` | yes | chọn nếu có |
| `effects` | `preset.group.effects` | `effects.{grain, vignette, glow, halation}.*` trừ `effects.grain.seed` | yes | chọn nếu có |
| `wb` | `preset.group.wb` | `wb.{mode, temp_k, tint}` (tuyệt đối hoặc tương đối) | opt_in | **không chọn** |
| `retouch` | `preset.group.retouch` | `retouch_recipe` (không phải `retouch.layers`) | opt_in | **không chọn** |
| `optics` | `preset.group.optics` | `lens.{enable, ca, vignette, distortion}` | opt_in | **không chọn** |
| `crop_aspect` | `preset.group.crop_aspect` | `geometry.crop.aspect` | opt_in | **không chọn** |

¹ Không ghi trong `params`: suy ra từ trường gốc `skin_protect` của preset (REQ-L01-10/11). `look.{skin_protect, skin_protect_scope}` được đặt khi áp nhóm `color` **hoặc** `look` theo hai yêu cầu đó; có mặt trong `params` ⇒ bỏ qua + báo cáo.

## 2. Lá lớp `never`
`geometry.crop.{x, y, w, h, angle}`, `geometry.rotate`, `geometry.flip_h`, `geometry.perspective.*`, `lens.profile_id`, `demosaic.method`, `tone.method`, `exposure.hl_reconstruct` (chọn thuật toán theo máy/nguồn ảnh, không phải look), `ai.*`, `masks`, `retouch.layers`, `heal.ops`, `effects.grain.seed`.

`geometry.crop.{x, y, w, h}` chỉ đổi gián tiếp khi áp `crop_aspect` (`geom::fit_crop`, REQ-L01-09).

## 3. Loại Amount (REQ-L01-05)
| Loại | Áp cho | Công thức (t = amount/100 ∈ [0, 2]) | Kẹp |
|---|---|---|---|
| `lerp` | số nguyên/thực có `x-literaw.amount = lerp` | `v = A + t·(B − A)`, làm tròn theo `step` (half away from zero); `look.skin_protect`: dùng `min(t, 1)` | [min, max] |
| `lerp_mired` | `wb.temp_k` | `nodes::wb::lerp_temp_mired(T_A, T_B, t)` với T_A hiệu dụng (REQ-L01-13), rồi làm tròn step 50 | [2 000, 50 000] |
| `lerp_points` | `curve.{rgb, r, g, b}` | `nodes::curve::lerp_points(A, B, t)` — REQ-P06-11 | y ∈ [0, 1], không giảm |
| `lerp_polar` | cặp `grading.<zone>.{h, s}` | `lerp_wheel` — P07 plan §2.11 (T-P07-12); L01 không viết lại công thức | s ∈ [0, 100], h ∈ [0, 360) |
| `scale` | `look.amount` | nếu `(lut_id, film_sim)` của A = B: như `lerp`; ngược lại `v = round(B·t)` | [0, 200] |
| `discrete` | enum, bool, chuỗi, id, mảng `curve.parametric.splits` (`look.{lut_id, film_sim, skin_protect_scope}`, `profile.id`, `wb.mode`, `denoise.mode`, `lens.{enable, ca}`, `geometry.crop.aspect`, `effects.glow.mode`) | t = 0 ⇒ A; t > 0 ⇒ B | — |

Ghi chú:
- t = 0 trả thẳng A, t = 1 trả thẳng B, không qua công thức (REQ-L01-06).
- `wb` tương đối được **giải trước** thành B tuyệt đối (REQ-L01-13) rồi mới nội suy `lerp_mired`.
- `geometry.crop.aspect` = `free`/`custom` trong preset ⇒ bỏ qua + báo cáo (REQ-L01-09).
- Với t > 1, `lerp_points` theo P06; `lerp_polar` ngoại suy vector rồi kẹp s.
- Thứ tự tính không phụ thuộc thứ tự khóa JSON (tất định — REQ-L01-25).

## 4. `retouch_recipe` (nhóm `retouch`, opt_in)
`{ level: 0..3, skin_tone?: keep|cool_white|warm_white|cream|honey, skin_tone_amount?: 0..100 }` → gọi `ret_apply_auto{level, skinTone}` (R01–R03) trong cùng patch; cường độ lớp nhân `min(t, 1)` (REQ-L01-12). Khi R01–R03 chưa có, recipe được đọc/ghi nguyên vẹn nhưng bỏ qua lúc áp, có báo cáo (REQ-L01-22). Context Profile (L04) có thể chặn (`corporate`: không tự áp `skin_tone` — REQ-R03-13).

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
| `wb.{temp, tint, relative:true}` | `wb.relative.{temp_mired_delta, tint_delta}` | `−3·temp`, `tint` `[ƯỚC LƯỢNG]`, hiệu chỉnh ở SPEC-L04 (spec §9 Q4) |
| `skin_protect` (0–1) | `skin_protect` (0–100) | ×100 |
| `amount_default` | `amount_default` | trực tiếp (≤ 100) |
| `context`, `avoid_context` | `context`, `avoid_context` | ánh xạ sang id Context Profile (L04 `contracts/trend-pack-manifest.md`) |
| `source`, `verified_from_source`, `unsourced_fields`, `confidence`, `source_note` | `provenance.*` | trực tiếp |
