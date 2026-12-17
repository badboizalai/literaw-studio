# T-F05-01 Spike: Paraglide JS vs i18next (không merge)

Dữ liệu thật: `locales/{vi,en}.json` (snapshot origin/main): 767 key lồng nhau, 7 chuỗi có placeholder.
Chạy lại: `pnpm install && pnpm build && pnpm test && pnpm bundle` (trong thư mục này; workspace pnpm riêng).

Phiên bản (đều MIT, trừ `intl-messageformat` BSD-3): `@inlang/paraglide-js` 3.5.1, `@inlang/plugin-icu1` 1.3.12,
`@inlang/plugin-message-format` 4.6.4, `@inlang/plugin-i18next` 6.5.7, `i18next` 27.2.13, `i18next-icu` 2.7.1,
`svelte` 5.61.1, `vite` 8.4.4, `vitest` 5.1.2. Cây prod: MIT/Apache/BSD/ISC; MPL-2.0 chỉ ở `lightningcss` (build-time của vite, có sẵn).

## Bảng 5 tiêu chí

| # | Tiêu chí | A. Paraglide JS | B. i18next (+ i18next-icu) |
|---|---|---|---|
| 1 | Nested JSON 767 key | PHẦN: `plugin-message-format` đọc lồng, 767/767 key 1:1, nhưng KHÔNG đọc chuỗi ICU. `plugin-i18next` đọc lồng nhưng tách hậu tố `_short/_long/_one/_other` thành context/plural: 767 -> 604 message, `tooltip_short`+`tooltip_long` gộp thành `tooltip({context})` (sai quy ước key). `plugin-icu1` (ICU) chỉ đọc file phẳng. Workaround sạch: bước `flatten.mjs` (~6 dòng) dotted-key -> `plugin-icu1`: 767/767 key (+3 key spike), export giữ nguyên tên có dấu chấm (`m["common.button.cancel"]`). Bước flatten trùng logic flatten của `i18n-check` (T-F05-02). | CÓ: lồng gốc, `keySeparator '.'`, 767 key. |
| 2 | Tra key động `lookup(key)` | CÓ: `m[key]` (namespace import); key lạ -> `undefined`, adapter trả key. Đánh đổi: tra động làm mất tree-shaking. | CÓ: `i18next.t(key)`. |
| 3 | ICU plural `{count, plural, …}` | CÓ (qua `plugin-icu1` + `Intl.PluralRules`): `1 photo` / `5 photos`, vi chỉ `other`. Lưu ý: 2 chuỗi thật `{name}_{seq:3}` KHÔNG hợp lệ ICU (compile lỗi "invalid syntax"), phải escape `'{'name'}'_'{'seq:3'}'`; điều này đúng với mọi trình ICU, `i18n-check` ICU-lite cần xử lý/quy ước. Phải cài plugin từ npm và trỏ đường dẫn cục bộ (mặc định inlang tải plugin từ CDN `@latest`: không pin, cần mạng, KHÔNG dùng). | CÓ (qua `i18next-icu`, kéo `intl-messageformat`); plural/interpolation OK. Không có kiểm tra cú pháp ICU lúc build. |
| 4 | `setLocale` không reload + rune Svelte 5 | CÓ: `setLocale(l, {reload:false})` + 1 rune `$state` bọc adapter `t()`; `$effect` chạy lại (test xanh). Không tự reactive: bắt buộc rune bọc (đúng ADR "reactive qua rune store"). | CÓ: `changeLanguage()` + rune `$state` bọc `t()`; cùng mức công. |
| 5 | Kích thước bundle (minify + gzip, 2 locale) | Dùng 4 key tĩnh: 4,3 KB / 2,0 KB gz. Tra động toàn bộ 767 key x2 locale: 187 KB / 45,5 KB gz. | 213 KB / 66,3 KB gz (toàn bộ JSON + runtime ICU), không tree-shake được. |

Ngoài bảng: Paraglide cho kiểu `Inputs` theo placeholder (`{done, total}`) và lỗi biên dịch khi key tĩnh sai; i18next cần typegen riêng (T-F05-07). i18next có hệ sinh thái dịch (Crowdin/Weblate) lớn hơn.

## Kết luận: A (Paraglide JS) — giữ quyết định ADR-008

Không có tiêu chí nào "không" thiếu workaround sạch (trigger chuyển B của ADR-008 không kích hoạt). Điều kiện kèm theo:
1. Dùng `@inlang/plugin-icu1` + bước flatten build-time (nguồn chân lý vẫn là `locales/*.json` lồng).
2. KHÔNG dùng `plugin-i18next` (làm hỏng key `_short/_long`).
3. Plugin cài từ npm (pin phiên bản), `modules` trỏ đường dẫn cục bộ; cấm URL CDN.
4. Chuỗi có `{`/`}` literal (`{name}_{seq:3}`) phải escape ICU (`'{'`) trong locale thật khi áp dụng; ghi vào quy ước `i18n-check`.
5. `t(key)` tra động -> bundle ~45 KB gz cho mọi key; chấp nhận được (< i18next 66 KB). Ghi chú: nếu cần giảm, tách chunk guide/tooltip lazy theo locale.

## Ghi chú đề xuất cho ADR-008

> Spike T-F05-01 (2026-12): Paraglide JS 3.5.1 đáp ứng 5/5 tiêu chí trên 767 key thật, với workaround sạch: (a) `@inlang/plugin-icu1` + bước flatten build-time (plugin chỉ đọc JSON phẳng; `plugin-i18next` cấm vì gộp `_short/_long` thành context), (b) plugin cài qua npm pin phiên bản, không tải CDN, (c) escape ICU cho chuỗi `{name}_{seq:3}`. Bundle tra động 45,5 KB gz vs i18next+ICU 66,3 KB gz. Giữ Paraglide (A); i18next vẫn là phương án B.
