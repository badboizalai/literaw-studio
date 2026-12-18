---
id: PLAN-F05
spec: SPEC-F05
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-F05

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline | Đạt | Locale + font nhúng bundle; không tải từ mạng |
| 5 i18n | Đạt | Mục tiêu chính của spec; 5.2 dùng +40% (Q-F05-07) |
| 6 Tooltip & hướng dẫn | Đạt (khung) | Thiếu key → CI fail; nội dung ở U05/U06 |
| 8 License | Cần bổ sung BOM | Paraglide/i18next/floating-ui/fontsource ✔ BOM; ESLint + plugin chưa có (Q-F05-08) |
| 10 Test-first | Đạt | `i18n-check` rule có test fixture trước; state machine tooltip test fake timers trước |
| 11 A11y | Đạt | role/aria, bàn phím, reduced motion, tương phản |
| 13 Quy trình | Đạt | Spike T-F05-01 timebox 1 ngày |

## 2. Thiết kế
### 2.1 Cấu trúc
```
locales/vi.json, en.json, _meta.json        # nguồn (đã có 766 key)
locales/_glossary_rules.json                 # từ cấm/bắt buộc (từ 02-ba/05_GLOSSARY.md)
ui/src/lib/i18n/
  index.ts          # facade: t, tTool, locale (rune), setLocale, formatters
  adapter.paraglide.ts | adapter.i18next.ts   # chọn sau spike; cùng interface
  keys.gen.ts       # @generated: type MessageKey, ToolKey, ToolField
  pseudo.ts         # vi-XA (dev/test)
ui/src/lib/help/
  controller.ts     # state machine thuần TS (không DOM) — test fake timers
  HelpTip.svelte    # wrapper component
  help.action.ts    # use:help
  position.ts       # floating-ui computePosition(flip, shift, offset(8), arrow)
tools/i18n-check/   # Node/TS CLI: pnpm i18n:check [--report] [--fix-nfc]
tools/eslint-plugin-literaw/  # rules: no-literal-ui-string, require-help-key
crates/literaw-app/src/i18n.rs  # Rust: tra chuỗi native từ JSON nhúng (include_str!)
```
### 2.2 Runtime i18n
- **Facade** tách khỏi thư viện: `I18n { t(key, params?), locale (rune $state), setLocale(id), has(key) }`. Component chỉ import facade → đổi Paraglide↔i18next không đụng component (ADR-008 phương án B).
- **Paraglide (đường A — đã chốt sau spike T-F05-01, CHG-010):** dùng `@inlang/paraglide-js` **3.5.1** + `@inlang/plugin-icu1` **1.3.12** với bước `flatten.mjs` build-time biến `locales/*.json` lồng (nguồn chân lý) thành dotted-key phẳng cho `plugin-icu1` (trùng logic flatten của `i18n-check`). **Cấm** `@inlang/plugin-i18next` (tự gộp hậu tố `_short`/`_long` thành context, làm sai quy ước key). Plugin cài qua npm có ghim phiên bản, `modules` trỏ đường dẫn cục bộ — **cấm** URL CDN. Tra động qua namespace import `m[key]` (bundle toàn bộ 767 key × 2 locale ≈ 45,5 KB gz < ngân sách 120 KB; chấp nhận mất tree-shaking). `setLocale(l, { reload: false })` + rune `$state` bọc adapter `t()` để Svelte 5 re-render. Chuỗi có `{`/`}` literal (`{name}_{seq:3}`) phải escape ICU (`'{'`) trong T-F05-05.
- **Reactivity:** `t()` đọc `locale.current` (rune) → mọi `{t('...')}` trong template tự cập nhật khi đổi; không cần remount. Tooltip đang mở đọc lại chuỗi qua `$derived`.
- **Fallback:** locale hiện hành → `en` → (dev) `⟦key⟧`. Cảnh báo dedupe bằng `Set<key>`; gửi `app_log_frontend` (SPEC-F06) mức warn.
- **Formatters:** `Intl.NumberFormat`/`DateTimeFormat` cache theo locale (`_meta.json.intl`: `vi-VN`, `en-US`); `formatBytes` base 1024; đơn vị không dịch.
- **Lưu & khởi động:** đọc `settings_get().locale`; null → `vi`, lưu khi người dùng đổi (`settings_set`), phát `settings://changed{keys:["locale"]}` → Rust cập nhật chuỗi native (REQ-F05-22).
- **Font:** `@fontsource/be-vietnam-pro` + `@fontsource/inter` (OFL, BOM #15), `font-display: block` cho UI (tránh FOUT nhảy dòng), line-height 1.4.

### 2.3 Schema key & sinh kiểu
- `contracts/locale.schema.json` (JSON Schema 2020-12) kiểm cấu trúc; rule bổ sung (độ dài theo locale, anchor, placeholder) trong `i18n-check` vì JSON Schema không diễn đạt so sánh liên tệp.
- `tools/gen-i18n-types` → `keys.gen.ts`: `MessageKey` = mọi đường dẫn lá; `ToolKey` = mọi đường dẫn object có đủ 4 trường tool. Commit + CI diff.

### 2.4 `i18n-check` (thuật toán)
1. Parse JSON (giữ vị trí dòng bằng parser có location — `jsonc-parser` MIT hoặc tự viết tokenizer; chọn tự viết tối giản để không thêm dep).
2. Flatten → `Map<key, {value, line}>` cho từng locale; kiểm regex đoạn, độ sâu, tool-leaf đủ 4 trường.
3. Parity: `keys(vi) Δ keys(en)` (và mọi locale trong `_meta.json` có `release: true`; locale demo `zh` mức warn).
4. Giá trị: rỗng/`@todo`/`???`; NFC (`s.normalize('NFC') === s`); độ dài (grapheme count, `Intl.Segmenter`).
5. Placeholder: parser ICU-lite (hỗ trợ `{name}`, `{n, plural, …}`, `{n, number}`, escape `'…'`); so tập tên biến giữa locale.
6. Anchor: index heading của `docs/05-ux/user-guide/<vi>/*.md` (slug theo quy tắc `{#anchor}` hoặc slugify tiếng Việt bỏ dấu) → kiểm tồn tại.
7. ErrorCode: đọc `error-codes.json` (SPEC-F04 gen) → mỗi `messageKey` phải tồn tại.
8. Orphan (warn): quét `ui/src/**/*.{svelte,ts}` lấy literal key (regex `['"]((view|edit|…|common)\.[a-z0-9_.]+)['"]`) + `ToolKey` registry; key không xuất hiện → báo cáo.
9. Glossary (warn/err ở string freeze): `_glossary_rules.json` `{forbid:[{locale:"vi", pattern:"\\bexposure\\b", unless:"\\(Exposure\\)"}]}`.
Đầu ra: text + `--json` (cho CI annotation, định dạng `file:line rule message`).

### 2.5 ESLint rules
- `no-literal-ui-string`: dùng AST `svelte-eslint-parser`: `SvelteText` có `/\p{L}/u` → lỗi (trừ chỉ khoảng trắng/ký hiệu/đơn vị allowlist `["EV","px","MP","ms","K","%","×","→"]`); `SvelteAttribute` tên trong {title, placeholder, aria-label, alt, label} với literal; trong `.ts`: đối số literal của `toast()`, `dialog.*`, `new LiteRawError` cấm. Bỏ qua `*.test.ts`, `*.stories.*`, `keys.gen.ts`.
- `require-help-key`: phần tử `button|input|select|textarea|[role=slider|menuitem|tab]` và component trong danh sách `Slider|IconButton|Toggle|Select` phải có `data-help-key`, `use:help` hoặc nằm trong `<HelpTip>`.
- Quét dấu tiếng Việt (REQ-F05-10): script `tools/i18n-check --scan-source` regex `[À-ỹ]` trên `.rs/.ts/.svelte` ngoài allowlist đường dẫn.

### 2.6 Khung tooltip 3 tầng
State machine (thuần, inject clock):
```mermaid
stateDiagram-v2
  [*] --> Idle
  Idle --> Pending1: pointerenter/focus (mode=on) [ước tính delay]
  Pending1 --> L1: timer(delay=400)
  Idle --> L1: pointerenter trong warmup(600ms)
  L1 --> Pending2: vẫn hover
  Pending2 --> L2: timer(1200) | Shift | F1 | click(?)
  L1 --> L2: Shift | F1
  Idle --> L2: F1/Shift+F1 khi focus (mọi mode) | click(?)
  L1 --> Closing: pointerleave | dragstart | Esc
  L2 --> L2: pointerenter(tooltip) [cầu nối 8px]
  L2 --> Closing: pointerleave(control & tooltip) | Esc | dragstart
  Closing --> Idle: ghi lastClose (warmup)
  L2 --> GuideOpened: click "Xem hướng dẫn" → emit help:open-guide
```
- Singleton `HelpManager` (chỉ 1 tooltip — TT-04), suppression khi `dragging`/`menuOpen` (TT-05) qua store toàn cục do slider/brush/menu báo.
- Nội dung: `label`, `tooltip_short`, `shortcut` (prop), mặc định & "Nhấp đúp để đặt lại" cho slider (TT-07 — nhận `defaultValue` + formatter từ ParamMeta SPEC-P02), `tooltip_long` render **plain text + `**bold**` + `\n`** (không HTML; tự parse, không dùng `{@html}`).
- Vị trí: floating-ui `computePosition` với `placement` mặc định `left` nếu control trong panel phải, `flip`, `shift({padding:8})`, `offset(8)`, `arrow`; `autoUpdate` khi scroll/resize.
- A11y: tooltip id ổn định; control `aria-describedby`; tầng 2 có nút focusable (Esc trả focus về control).

### 2.7 Phía Rust
- `literaw-app::i18n::Catalog` nạp `include_str!("../../../locales/vi.json")` + en (nhúng binary, ~160 KB) → `HashMap<&'static str, String>` flatten lúc khởi động (lazy), `tr(key, &params)` thay `{name}` đơn giản; dùng cho menu native/tray/dialog title. Không dùng Fluent (chưa cần plural ở native).

### 2.8 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| Paraglide JS 3.5.1 (ADR-008 mặc định) | **Đã chốt (đường A, spike T-F05-01 / CHG-010)**: `@inlang/plugin-icu1` + build-time flatten, npm-pinned (không CDN), cấm `plugin-i18next`; bundle tra động 45,5 KB gz |
| i18next + ICU | Đường B (dự phòng — không kích hoạt); bundle 66,3 KB gz |
| Tự viết runtime tối giản (map + ICU-lite) | Dự phòng C nếu cả A/B vướng; cần ADR |
| bits-ui Tooltip | Không đáp ứng 2 tầng trong cùng tooltip + cầu nối; chỉ dùng floating-ui |

## 3. Contracts
- JSON Schema: `contracts/locale.schema.json`, `contracts/locale-meta.schema.json`
- i18n keys: schema + `contracts/i18n-check-rules.md`
- TS API: `contracts/i18n_api.ts`; Rust: `contracts/rust_i18n.rs`
- IPC: dùng `settings_get/settings_set`, `app_log_frontend` (SPEC-F04/F06); không thêm command riêng.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit (tool) | Fixture JSON tốt/xấu cho từng rule i18n-check (parity, rỗng, placeholder, độ dài, NFC, regex, anchor, ErrorCode, orphan, glossary) | TC-UNIT-I18N-001, -002, -003, -008, -009, -011, -012, -013, -016 |
| Unit (ESLint) | RuleTester: valid/invalid cho 2 rule + scan dấu | TC-UNIT-I18N-014, TC-UNIT-I18N-015 |
| Unit (runtime) | setLocale không reload, html lang, persist/default vi, fallback + dedupe warn, Intl formatters, zh demo | TC-UNIT-I18N-004, -005, -006, -007, -010 |
| Unit (tooltip) | State machine fake timers: 400 ms, warm-up 600 ms, 1 200 ms, Shift/F1, drag suppression, singleton, Esc, cầu nối; component: role/aria, đổi locale khi mở, guide event, settings mode | TC-UNIT-TIP-003…009 |
| Integration | Rust nhận `settings://changed` → chuỗi native đổi | TC-INT-I18N-001 |
| E2E | Đổi locale toàn màn hình (đếm text node), timing; screenshot vi/en/vi-XA; tooltip timing thật trên WebView2; vị trí sát mép 1366×768@150% | TC-E2E-I18N-001, TC-E2E-I18N-002, TC-E2E-TIP-001, TC-E2E-TIP-002 |
| Perf | setLocale p95 ≤ 200 ms | TC-PERF-I18N-001 |
| A11y | axe-core trên story HelpTip + màn Develop | TC-UNIT-TIP-005 |

## 5. Rollout
- Không feature flag. Bật lint ở chế độ `error` ngay từ đầu cho thư mục `ui/src/**` (dự án mới, không có nợ).
- Rule anchor cho `en` mức warn đến khi guide en có đủ tệp (Q-F05-06). Rule orphan/glossary mức warn, chuyển error tại string freeze (I18N §10 bước 6).
- Sửa dữ liệu locale hiện có (T-F05-05) trước khi bật rule placeholder ở mức error.

## 6. Rủi ro & spike
| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| Paraglide không hỗ trợ key động/nested/không reload | Đã đóng | Spike T-F05-01 (`spike/f05-paraglide`, CHG-010) đạt 5/5 tiêu chí với `@inlang/plugin-icu1` + build-time flatten, npm-pinned (không CDN), cấm `plugin-i18next` |
| Đổi locale > 200 ms khi nhiều component | TB | rune fine-grained; đo sớm (T-F05-16); tránh re-mount |
| Lint false positive (ký hiệu, tên riêng) | TB | Allowlist + `// eslint-disable-next-line literaw/no-literal-ui-string -- lý do` bắt buộc ghi lý do |
| Slug heading tiếng Việt không ổn định | TB | Ưu tiên `{#anchor}` tường minh trong guide (TT §5) |
| Tài liệu mâu thuẫn schema key | Cao | Q-F05-01 → CHG; spec bám dữ liệu thực tế |
**Spike T-F05-01** (nhánh `spike/f05-paraglide`, không merge — **Done**, CHG-010): chọn **A (Paraglide JS 3.5.1)** với `@inlang/plugin-icu1` (1.3.12) + bước flatten build-time, plugin cài npm ghim phiên bản (không CDN), cấm `plugin-i18next`, escape ICU 2 key `{name}_{seq:3}` trong T-F05-05; bundle tra động 45,5 KB gz vs i18next+ICU 66,3 KB gz; đã ghi chú ADR-008. Xem `verification.md §6`.
