# Key i18n — SPEC-L04

Theo schema F05, `context` và `preset` chứa tool-leaf bốn trường `{label, tooltip_short, tooltip_long, guide_anchor}`. Chuỗi đơn, trạng thái và History dùng `common`. Vi trước, en cùng PR; tối đa 28 grapheme cho label và 80 cho tooltip ngắn. Dùng cùng anchor vi/en.

## 1. Context Profile
- Dùng lại `context.profile.select`. Các hồ sơ dùng `context.profile.<id>.{label, tooltip_short, tooltip_long, guide_anchor}`, anchor `09-preset-va-ngu-canh#ngu-canh`.
- `common.context.goal.<id>` và `common.context.avoid.<id>_1`…`<id>_3`; id theo DEC-097. Giá trị `ContextProfile.name_key` trỏ đến `.label`.
- `context.apply.{button, with_preset, with_retouch}.{label,tooltip_short,tooltip_long,guide_anchor}`; giải thích thao tác chọn giữ nguyên ảnh trong tooltip. `common.context.level.{none, light, medium, strong}` là chuỗi thường.
- `common.history.context_apply` — "Áp ngữ cảnh" / "Apply context"; id lưu ở `label_params.context_id`. Lỗi và onboarding dùng key F04/U07 có sẵn.

| Key | vi | en |
|---|---|---|
| `context.profile.graduation.label` | Kỷ yếu / tốt nghiệp | Graduation yearbook |
| `context.profile.graduation.tooltip_short` | Da tự nhiên, trẻ trung, giống bạn thật | Natural, youthful skin that still looks like you |
| `common.context.goal.graduation` | Trẻ trung, giống bạn thật | Youthful and true to life |
| `common.context.avoid.graduation_1` | Làm mọi khuôn mặt giống nhau | Making every face look the same |
| `context.profile.corporate.tooltip_short` | Chân thực, không làm đẹp rõ rệt | Authentic, no obvious beautification |
| `context.profile.night_neon.tooltip_short` | Giữ ám màu đèn có chủ đích | Keeps intentional light color casts |

## 2. Preset và huy hiệu
- Bản đóng gói có `name` và `description` dạng văn bản L01 với cả `vi` và `en`. Mỗi preset đã phát hành có tool-leaf `preset.builtin.<id>.{label,tooltip_short,tooltip_long,guide_anchor}` dùng anchor `09-preset-va-ngu-canh#goi-preset`. Tra key bằng id gốc trong pack đã xác minh, kể cả khi id cài đặt được L01 đổi. Tên và mô tả pack cho người dùng đúng nội dung vi/en đã duyệt.
- `common.preset.tag.<tag>` cho tag hệ thống; `common.preset.badge.{experimental,context_fit,context_avoid}` cho huy hiệu. Trạng thái nguồn dùng `common.preset.{pack_verified,pack_unverified}` có sẵn.
- `common.preset.context_avoid_message` — "Preset này không hợp với {context}: {reason}" / "This preset may not suit {context}: {reason}". Lý do đã duyệt lấy từ `common.preset.avoid.<id>` nếu có; dùng `common.preset.context_avoid_reason` (preset được thiết kế cho ngữ cảnh khác) làm mặc định.
- Dùng lại `preset.card.{amount,apply,skin_protect}`, `common.warning.preset_strong`, `common.toast.preset_applied`.

## 3. Quét tên và mô tả
Quét nội dung profile/preset của L04 được xuất bản trong locale vi/en, zh nếu có, và text trong pack. So không phân biệt hoa thường. Cấm `trắng da`, `làm trắng`, `trắng sáng`, `whitening`, `whiten`, `美白`, `Douyin`, `TikTok`, `抖音`, `Xiaohongshu`, `小红书`, `Instagram`, `Kodak`, `Portra`, `Fuji`, `Fujifilm`, `Polaroid`, `王家卫`, `Wong Kar`, `Morandi`, `Maillard`, `纯欲`. Cho phép "đen trắng" cho ảnh đơn sắc. Tên gốc nằm trong dữ liệu nghiên cứu/nguồn của Curator.
