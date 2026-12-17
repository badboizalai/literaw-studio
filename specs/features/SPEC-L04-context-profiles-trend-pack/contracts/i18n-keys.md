# Key i18n — SPEC-L04 (vi trước, en cùng PR; DEC-007, DEC-010)

## 1. Context Profile (15 id)
- `context.profile.<id>.{label, tooltip_short, tooltip_long, guide_anchor}` — `guide_anchor` = `09-preset-va-ngu-canh#ngu-canh-<id>`.
- `context.goal.<id>` (một câu), `context.avoid.<id>.<n>` (n = 1..3).
- Có sẵn: `context.profile.select`, `context.profile.auto_detect`.

Mẫu (vi / en):
| Key | vi | en |
|---|---|---|
| `context.profile.graduation.label` | Kỷ yếu / tốt nghiệp | Graduation yearbook |
| `context.profile.graduation.tooltip_short` | Da tự nhiên, trẻ trung, giống bạn thật | Natural, youthful skin that still looks like you |
| `context.goal.graduation` | Trẻ trung, giống bạn thật | Youthful and true to life |
| `context.avoid.graduation.1` | Làm mọi khuôn mặt giống nhau | Making every face look the same |
| `context.profile.corporate.tooltip_short` | Chân thực, không làm đẹp rõ rệt | Authentic, no obvious beautification |
| `context.profile.night_neon.tooltip_short` | Giữ ám màu đèn có chủ đích | Keeps intentional light color casts |

## 2. Áp ngữ cảnh, tùy chỉnh, cảnh báo
- `context.apply.{button, with_preset, with_retouch, hint_no_change, done}` — `hint_no_change`: "Chọn ngữ cảnh không làm thay đổi ảnh" / "Choosing a context does not change your photo".
- `context.level.{none, light, medium, strong}`.
- `context.custom.{duplicate, edit, delete, export, import, clamped, invalid}`.
- `context.warning.preset_avoid` — "Preset này không hợp với ngữ cảnh {context}: {reason}".
- `context.onboarding.{title, subtitle, skip}`.
- `history.context_apply` — "Áp ngữ cảnh {context}".

## 3. Preset hệ thống, tag, huy hiệu, gợi ý
- `preset.builtin.<id>.{label, tooltip_short, tooltip_long, guide_anchor}` cho 40 ứng viên (giữ key cho preset trượt — không hiển thị).
- `preset.builtin.<id>.avoid` — lý do không hợp (dùng cho toast REQ-L04-13).
- `preset.tag.{warm, cool, pastel, airy, green, blue, pink, muted, vivid, natural, bw, grain, lut, skin_tone, intentional_cast}`.
- `preset.badge.{experimental, context_fit, context_avoid, source_verified, source_unverified}`.
- `preset.suggest.{title, why}`; `preset.suggest.reason.{indoor_warm, night, portrait, no_people, outdoor_sun, context_match, skin_light_avoid, skin_deep_avoid}` — hai mục `skin_*` chỉ nói về **preset** ("Preset này có thể làm da sẫm ám xám — đã bỏ qua"), không mô tả người.
- Có sẵn: `preset.card.{amount, apply, skin_protect}`, `common.warning.preset_strong`, `common.toast.preset_applied`.

## 4. Từ cấm (CI, vi/en/zh, không phân biệt hoa thường)
`trắng da`, `làm trắng`, `trắng sáng`, `whitening`, `whiten`, `美白`, `Douyin`, `TikTok`, `抖音`, `Xiaohongshu`, `小红书`, `Instagram`, `Kodak`, `Portra`, `Fuji`, `Fujifilm`, `Polaroid`, `王家卫`, `Wong Kar`, `Morandi`, `Maillard`, `纯欲`. Ngoại lệ: tên gốc research chỉ trong `provenance.refs`, không hiển thị.
