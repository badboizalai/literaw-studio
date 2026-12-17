---
id: SPEC-F05
title: Nền tảng i18n vi/en đổi tức thì (Paraglide JS) + lint chuỗi hardcode + kiểm key + khung tooltip 3 tầng
status: Approved
version: 0.2
owner: Frontend/UX Engineer (A) · BA/Content (R nội dung) · UX Lead (R tooltip)
refs:
  fr: [FR-156, FR-157, FR-158, FR-159, FR-160, FR-161, FR-162, FR-163, FR-164, FR-165]
  us: [US-089, US-090, US-091, US-092, US-093, US-094]
  nfr: [NFR-014, NFR-051, NFR-054, NFR-056, NFR-057, NFR-058, NFR-059]
  adr: [ADR-008, ADR-003]
---
# SPEC-F05 — Nền tảng i18n vi/en + kiểm tra key + khung tooltip 3 tầng

> Nguyên tắc i18n: `docs/03-requirements/03_I18N_L10N_REQUIREMENTS.md` (I18N-P01…P06, I18N-T01…T09). Hành vi tooltip: `docs/05-ux/03_TOOLTIP_SYSTEM_SPEC.md` (TT-01…TT-11, AC-TT-01…05). Hiến chương Điều 5, 6, 11.

## 1. Bối cảnh & mục tiêu
Giá trị cốt lõi "dễ dùng" của LiteRAW dựa vào tiếng Việt chuẩn mặc định, đổi sang English tức thì, và tooltip chi tiết cho mọi control. Nếu nền tảng i18n không chặn chuỗi hardcode và thiếu key ngay từ Sprint 1, nợ dịch sẽ tích tụ theo mỗi panel. Spec này cung cấp: (1) runtime i18n (Paraglide JS theo ADR-008/BOM #13) đổi locale không reload; (2) **schema key duy nhất** cho `locales/*.json` (đã có 766 key thực tế); (3) công cụ `i18n-check` + rule ESLint chặn hardcode; (4) **khung** component tooltip 3 tầng (`HelpTip`/`use:help`) gắn với schema key. Nội dung tooltip đầy đủ và registry mọi control thuộc SPEC-U05; sổ hướng dẫn thuộc SPEC-U06.

## 2. Phạm vi
- Trong phạm vi:
  - Facade `ui/src/lib/i18n` (`t()`, `locale` rune, `setLocale`, fallback, formatters `Intl`), adapter Paraglide; kiểu `MessageKey`/`ToolKey` sinh từ `vi.json`.
  - Schema key `locales/*.json` (contracts/locale.schema.json) + `_meta.json`; chính sách thêm ngôn ngữ (zh) không sửa code.
  - `tools/i18n-check` (parity, rỗng/@todo, placeholder, độ dài, NFC, regex key, guide anchor, orphan, glossary, khóa lỗi `ErrorCode`).
  - ESLint rule `literaw/no-literal-ui-string`, `literaw/require-help-key`; quét ký tự có dấu tiếng Việt trong `.rs/.ts/.svelte` ngoài `locales/`.
  - Khung tooltip: state machine 3 tầng + `HelpTip.svelte` + action `use:help` + định vị floating-ui + a11y + cài đặt bật/tắt/độ trễ.
  - Phía Rust: tra chuỗi cho thành phần native (menu hệ thống, tray, dialog native) từ cùng file locale; sự kiện đổi locale.
  - Pseudo-locale `vi-XA` (+40% độ dài) cho dev/test; demo `zh` 20 key (không phát hành).
  - Sửa lỗi dữ liệu locale hiện có phát hiện khi kiểm (placeholder lệch).
- **Ngoài phạm vi (Out of scope):**
  - Viết nội dung tooltip/guide cho ~160 control (SPEC-U05, IMP-TIP-004) và guide viewer/tìm kiếm (SPEC-U06).
  - Ảnh/GIF trước-sau trong tooltip (TT-08 — chỉ có slot), phân tích mở tooltip (opt-in, SPEC-D06).
  - Bảng phím tắt/registry shortcut (SPEC-U09) — tooltip chỉ nhận prop `shortcut`.
  - Chuỗi installer NSIS (SPEC-D01), tên preset song ngữ (SPEC-L01/IMP-I18N-007).
  - UI tiếng Trung phát hành (Won't 1.0).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-F05-01 | Event | WHEN người dùng chọn ngôn ngữ khác, hệ thống SHALL cập nhật 100% chuỗi hiển thị (kể cả tooltip đang mở, toast, `document.documentElement.lang`) trong ≤ 200 ms, không reload webview, không restart. | FR-156, NFR-014, TT-11, I18N-P01 |
| REQ-F05-02 | Event | WHEN ứng dụng chạy lần đầu (chưa có `settings.locale`), hệ thống SHALL dùng `vi` bất kể ngôn ngữ Windows và lưu lựa chọn người dùng vào `settings.json` khi đổi. | FR-157, TC-UNIT-I18N-006 |
| REQ-F05-03 | Ubiquitous | Mọi chuỗi hiển thị SHALL lấy từ `locales/<locale>.json` theo key; `vi.json` là nguồn sự thật; `en.json` SHALL có cùng tập key trong cùng PR. | Constitution 5.1, FR-158, I18N-P05 |
| REQ-F05-04 | Ubiquitous | Key SHALL tuân theo schema `contracts/locale.schema.json`: JSON lồng nhau; đoạn key khớp `^[a-z][a-z0-9_]*$`; độ sâu 3–5; mục tool (`<module>.<tool>.<field>`) là object có đủ 4 trường `label`, `tooltip_short`, `tooltip_long`, `guide_anchor`; `module` ∈ {view, edit, retouch, effects, preset, context, library, batch, export, common}. | 03_TOOLTIP_SYSTEM_SPEC §5, locales hiện có |
| REQ-F05-05 | Ubiquitous | Giới hạn độ dài SHALL là: `label` ≤ 28 ký tự (vi và en), `tooltip_short` ≤ 80, `tooltip_long` ≤ 600; `guide_anchor` khớp `^[0-9]{2}-[a-z0-9-]+#[a-z0-9-]+$` và trỏ tới heading tồn tại trong `docs/05-ux/user-guide/vi/<file>.md`. | TT §1, §5; I18N §3 |
| REQ-F05-06 | Ubiquitous | Placeholder SHALL dùng cú pháp ICU tên (`{name}`, `{count, plural, …}`); tập biến của cùng key SHALL bằng nhau giữa mọi locale; dấu ngoặc nhọn literal SHALL được escape (`'{'`). | I18N-T03, TC-UNIT-I18N-003 |
| REQ-F05-07 | Unwanted | IF key thiếu ở locale hiện hành THEN hệ thống SHALL hiển thị bản `en` (prod) hoặc `⟦key⟧` (dev), ghi cảnh báo 1 lần/key qua log (F06), và không crash. | FR-162, TC-UNIT-I18N-007 |
| REQ-F05-08 | Event | WHEN CI chạy `pnpm i18n:check`, hệ thống SHALL fail nếu: lệch tập key, giá trị rỗng/`@todo`/`???`, placeholder lệch/ICU sai cú pháp, vượt độ dài, không NFC, key sai regex/độ sâu, `guide_anchor` không tồn tại, hoặc `ErrorCode` thiếu `common.error.*`. | FR-160, I18N-T02…T05, NFR-057 |
| REQ-F05-09 | Event | WHEN mã `.svelte`/`.ts` UI chứa text node hoặc thuộc tính hiển thị (`title`, `placeholder`, `aria-label`, `alt`, `label`) là chuỗi literal có chữ cái, ESLint SHALL báo lỗi `literaw/no-literal-ui-string` (trừ allowlist: đơn vị khoa học, ký hiệu, test, story). | I18N-T01, FR-160 |
| REQ-F05-10 | Event | WHEN tệp `.rs`, `.ts`, `.svelte` ngoài `locales/`, `docs/`, test fixture chứa ký tự tiếng Việt có dấu, CI SHALL fail. | Constitution 5.1, TT §5 kiểm tra 5 |
| REQ-F05-11 | Ubiquitous | Mọi control tương tác (button, input, slider, select, menu item, icon button) SHALL khai báo `data-help-key`/`use:help`/`<HelpTip key>` trỏ tới một `ToolKey` tồn tại; ESLint `literaw/require-help-key` SHALL báo lỗi nếu thiếu. | Constitution 6.1, AC-TT-01 |
| REQ-F05-12 | Event | WHEN con trỏ dừng trên control (hoặc control nhận focus bàn phím) trong `delay` (mặc định 400 ms, cấu hình 0–1500), hệ thống SHALL hiện tooltip tầng 1 (`label` + `tooltip_short` + phím tắt nếu có); WHEN chuyển sang control kề trong ≤ 600 ms sau khi tooltip đóng, tooltip mới SHALL hiện ngay (warm-up). | TT-01, TT-02, FR-164 |
| REQ-F05-13 | Event | WHEN tooltip tầng 1 đang hiện và người dùng giữ thêm 1 200 ms, nhấn Shift, F1, hoặc bấm icon `?`, hệ thống SHALL hiện tầng 2 (`tooltip_long` + nút "Xem hướng dẫn") trong ≤ 100 ms sau trigger. | TT §1, FR-165 |
| REQ-F05-14 | Event | WHEN người dùng chọn "Xem hướng dẫn", hệ thống SHALL phát sự kiện ứng dụng `help:open-guide {anchor}` (tầng 3) để guide viewer (SPEC-U06) mở đúng anchor. | TT §1 tầng 3 |
| REQ-F05-15 | State | WHILE đang kéo slider/vẽ cọ hoặc menu đang mở, hệ thống SHALL không hiện tooltip; chỉ một tooltip tồn tại tại một thời điểm; tooltip tầng 2 SHALL giữ nguyên khi con trỏ đi vào nó (vùng cầu nối 8 px) và đóng bằng Esc. | TT-03, TT-04, TT-05 |
| REQ-F05-16 | Ubiquitous | Tooltip SHALL có `role="tooltip"`, control liên kết `aria-describedby`; vị trí collision-aware (ưu tiên trái khi control ở panel phải), tự lật khi sát mép; tôn trọng `prefers-reduced-motion`. | TT §3–4, NFR-051, NFR-054, AC-TT-03 |
| REQ-F05-17 | Ubiquitous | Control bị vô hiệu hóa SHALL vẫn có tooltip kèm lý do khóa (`disabledReasonKey`). | TT-06 |
| REQ-F05-18 | Event | WHEN người dùng đổi cài đặt "Gợi ý khi di chuột" (Bật / Chỉ khi nhấn Shift / Tắt) hoặc độ trễ, hành vi SHALL áp dụng ngay; khi Tắt, icon `?` và F1 vẫn hoạt động. | TT-10, AC-TT-05 |
| REQ-F05-19 | Ubiquitous | Số, ngày, kích thước tệp SHALL định dạng bằng `Intl` theo locale (`vi-VN`: `1.234,5`, `dd/MM/yyyy`, 24 giờ; `en-US`: `1,234.5`, `MM/dd/yyyy`); đơn vị khoa học (EV, px, MP, ms, K) không dịch. | FR-159, I18N §5 |
| REQ-F05-20 | Ubiquitous | Mọi chuỗi locale SHALL ở dạng Unicode NFC; font UI SHALL là Be Vietnam Pro/Inter nhúng cục bộ (không CDN), line-height ≥ 1,4 cho nhãn. | FR-161, NFR-059, I18N §6 |
| REQ-F05-21 | Ubiquitous | Thêm ngôn ngữ mới SHALL chỉ cần thêm `locales/<id>.json` + mục `_meta.json` (+ font nếu cần), không sửa mã logic. | Constitution 5.3, TC-UNIT-I18N-010 |
| REQ-F05-22 | Event | WHEN locale đổi, core Rust SHALL nhận `settings://changed` và cập nhật chuỗi native (menu hệ thống/tray/dialog native) từ cùng file locale nhúng. | I18N §2 |
| REQ-F05-23 | Optional | WHERE build dev hoặc test, hệ thống SHALL cung cấp pseudo-locale `vi-XA` (+40% độ dài, giữ dấu) để kiểm tràn layout. | NFR-058, I18N §7 |
| REQ-F05-24 | Event | WHEN `i18n-check` chạy, hệ thống SHALL báo cáo key orphan (không được tham chiếu trong mã) và vi phạm danh sách thuật ngữ cấm của glossary (cảnh báo; chặn ở string freeze). | TC-UNIT-I18N-008, FR-163, I18N-T06 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-F05-01** (REQ-F05-01) — Given màn Develop mở với panel Cơ bản và 1 tooltip tầng 2 đang hiện, When chọn English, Then mọi text node (đếm bằng DOM walker) đổi sang en, `html[lang]="en"`, không có sự kiện `beforeunload`, thời gian từ `setLocale` tới khi DOM yên (MutationObserver 50 ms không đổi) ≤ 200 ms p95 trên Tier B.
  - Kiểm chứng: TC-UNIT-I18N-005, TC-E2E-I18N-001, TC-PERF-I18N-001, TC-UNIT-TIP-004
- **AC-F05-02** (REQ-F05-02) — Given Windows locale en-US và không có settings, When khởi động, Then UI tiếng Việt; When đổi sang en và khởi động lại, Then UI en.
  - Kiểm chứng: TC-UNIT-I18N-006
- **AC-F05-03** (REQ-F05-03, -08) — Given PR thêm key vào `vi.json` mà không thêm vào `en.json`, When CI, Then `i18n-check` fail với thông báo liệt kê key; Given giá trị `@todo`, Then fail.
  - Kiểm chứng: TC-UNIT-I18N-001, TC-UNIT-I18N-002
- **AC-F05-04** (REQ-F05-04, -05) — Given `locales/*.json` hiện có (766 key), When kiểm bằng `locale.schema.json` + rule độ dài/anchor, Then 0 lỗi; Given key `edit.Basic.exposure` hoặc `tooltip_short` 81 ký tự hoặc anchor `03-chinh-sua-co-ban#khong-ton-tai`, Then fail chỉ rõ vị trí.
  - Kiểm chứng: TC-UNIT-I18N-011, TC-UNIT-I18N-012, TC-UNIT-I18N-013
- **AC-F05-05** (REQ-F05-06) — Given vi `"{ten}_{so:3}"` và en `"{name}_{seq:3}"` (dữ liệu hiện tại ở `batch.rename.pattern.tooltip_long`), When kiểm, Then fail (biến lệch + cú pháp ICU không hợp lệ); sau sửa (escape `'{name}'`) Then pass.
  - Kiểm chứng: TC-UNIT-I18N-003
- **AC-F05-06** (REQ-F05-07) — Given locale `zh` demo thiếu 1 key, When render, Then hiện chuỗi en, console/log có đúng 1 cảnh báo cho key đó, không exception.
  - Kiểm chứng: TC-UNIT-I18N-007, TC-UNIT-I18N-010
- **AC-F05-07** (REQ-F05-09, -10) — Given file `.svelte` có `<button>Lưu</button>` hoặc `title="Save"`, When ESLint, Then lỗi `literaw/no-literal-ui-string`; Given `.rs` chứa `"Không đọc được"`, Then CI fail; Given `<span>EV</span>` (allowlist), Then pass.
  - Kiểm chứng: TC-UNIT-I18N-014
- **AC-F05-08** (REQ-F05-11) — Given `<button on:click=…>` không có help key, When ESLint, Then lỗi `literaw/require-help-key`; Given `use:help={"edit.basic.exposure"}` không tồn tại trong vi.json, Then lỗi kiểu TS (`ToolKey`).
  - Kiểm chứng: TC-UNIT-TIP-001 (điều chỉnh theo schema key mới, xem Q-F05-01), TC-UNIT-I18N-015
- **AC-F05-09** (REQ-F05-12) — Given slider Phơi sáng, When hover 400 ms, Then tầng 1 hiện (400 ± 50 ms); When rời rồi hover slider kề trong 600 ms, Then hiện ≤ 16 ms; When focus bằng Tab, Then hiện sau 400 ms.
  - Kiểm chứng: TC-UNIT-TIP-003, TC-E2E-TIP-001
- **AC-F05-10** (REQ-F05-13, -14) — Given tầng 1 đang hiện, When giữ thêm 1 200 ms / Shift / F1 / bấm `?`, Then tầng 2 hiện ≤ 100 ms sau trigger; When bấm "Xem hướng dẫn", Then phát `help:open-guide{anchor:"03-chinh-sua-co-ban#…"}` đúng giá trị `guide_anchor`.
  - Kiểm chứng: TC-UNIT-TIP-006, TC-UNIT-TIP-007
- **AC-F05-11** (REQ-F05-15) — Given đang kéo slider (pointerdown giữ), When hover control khác, Then không có tooltip; Given tầng 2 đang hiện, When di chuột vào tooltip, Then tooltip giữ nguyên; Esc đóng.
  - Kiểm chứng: TC-UNIT-TIP-008
- **AC-F05-12** (REQ-F05-16, -17) — Given control ở mép phải cửa sổ 1366×768 @150% DPI, When tooltip hiện, Then không tràn khỏi viewport (lật vị trí); axe-core: 0 vi phạm `aria-*`; control disabled hiển thị lý do.
  - Kiểm chứng: TC-UNIT-TIP-005, TC-E2E-TIP-002
- **AC-F05-13** (REQ-F05-18) — Given cài đặt Tắt, When hover 2 s, Then không tooltip; When F1 trên control đang focus, Then tầng 2 hiện.
  - Kiểm chứng: TC-UNIT-TIP-009
- **AC-F05-14** (REQ-F05-19) — Given số 1234.5 và ngày 2026-03-01, When locale vi, Then "1.234,5" và "01/03/2026"; en: "1,234.5", "03/01/2026".
  - Kiểm chứng: TC-UNIT-I18N-004
- **AC-F05-15** (REQ-F05-20) — Given chuỗi chứa `ắằẳẵặấầẩẫậếềểễệốồổỗộớờởỡợứừửữự` ở 11–16 px, When chụp màn hình vi, Then không dấu bị cắt (so sánh visual); mọi giá trị locale NFC.
  - Kiểm chứng: TC-UNIT-I18N-009, TC-E2E-I18N-002
- **AC-F05-16** (REQ-F05-21, -23) — Given thêm `locales/zh.json` (20 key) + `_meta.json`, When chạy app dev, Then chọn được 中文 mà không sửa mã; Given `vi-XA`, Then screenshot màn chính không có text bị cắt/ellipsis ngoài nhãn slider.
  - Kiểm chứng: TC-UNIT-I18N-010, TC-E2E-I18N-002
- **AC-F05-17** (REQ-F05-22) — Given đổi locale sang en, When mở menu native (nếu có) hoặc dialog native "Mở thư mục", Then tiêu đề hiển thị en.
  - Kiểm chứng: TC-INT-I18N-001
- **AC-F05-18** (REQ-F05-24) — Given key không được tham chiếu, When `i18n-check --report`, Then xuất trong báo cáo orphan; Given vi chứa từ cấm "exposure" ngoài ngoặc, Then cảnh báo glossary.
  - Kiểm chứng: TC-UNIT-I18N-008, TC-UNIT-I18N-016

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Đổi locale (setLocale → DOM yên) | p95 ≤ 200 ms (Tier B, màn Develop) | Playwright/tauri-driver + MutationObserver | TC-PERF-I18N-001 |
| Tooltip tầng 1 | 400 ± 50 ms sau dừng chuột | E2E timing (AC-TT-02) | TC-E2E-TIP-001 |
| Tooltip tầng 2 | ≤ 100 ms sau trigger | E2E timing | TC-UNIT-TIP-007 |
| Kích thước messages (vi+en, gzip) trong bundle | ≤ 120 KB ở 1.0 (≈ 2.000 key) | build report | — |
| Chi phí `t()` (tra động) | ≤ 2 µs/lời gọi | Vitest bench | — |
| `pnpm i18n:check` | ≤ 10 s CI | thời gian job | — |
| RAM tăng do i18n | ≤ 10 MB webview | DevTools heap | — |
| Độ chính xác màu | Không áp dụng | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- Key i18n dùng lại (đã có): `common.tooltip.{shortcut,more,typical,pitfall,guide_link,double_click_reset}` (khung chữ của tooltip), `common.settings.language.{title,vi,en}`.
- Key i18n mới (prefix): `common.tooltip.{disabled_reason,explain}`; `common.error.*` (từ SPEC-F04). Không tạo module mới ngoài danh sách REQ-F05-04.
- Tooltip key (tool-leaf mới, đủ 4 trường): `common.settings.language_picker`, `common.settings.tooltip_mode`, `common.settings.tooltip_delay`. **Lưu ý dữ liệu hiện có:** `common.settings.tooltips` và `common.settings.tooltip_delay` đang là chuỗi đơn (không có tooltip) — vi phạm Hiến chương 6.1; T-F05-05 chuyển chúng thành tool-leaf (đổi key, cập nhật tham chiếu). Tool-leaf trong `common` được phép ở độ sâu 3–4; ở module khác đúng độ sâu 3 (khớp 159 tool-leaf hiện có).
- Mục sổ hướng dẫn: `01-bat-dau-nhanh#doi-ngon-ngu`, `01-bat-dau-nhanh#goi-y-khi-di-chuot` (heading cần thêm — Content).
- Rào chắn thẩm mỹ: không áp dụng. Văn phong: TT §6 (thân thiện, trung lập thẩm mỹ).
- A11y: role/aria (REQ-F05-16), bàn phím (Tab focus → tầng 1, F1/Shift+F1 → tầng 2, Esc), tương phản nền tooltip ≥ 4,5:1 (NFR-052), giảm chuyển động.

## 7. Dữ liệu & hợp đồng
- `contracts/locale.schema.json` — JSON Schema 2020-12 cho `locales/<id>.json`.
- `contracts/locale-meta.schema.json` — schema `locales/_meta.json`.
- `contracts/i18n-check-rules.md` — danh sách rule, mức (error/warn), mã rule, ví dụ.
- `contracts/i18n_api.ts` — facade TS (`t`, `locale`, `setLocale`, formatters), kiểu sinh `MessageKey`/`ToolKey`, API `HelpTip`/`use:help`, state machine tooltip.
- `contracts/rust_i18n.rs` — API Rust tra chuỗi native.
- Settings (SPEC-U09 sở hữu file; spec này dùng các trường): `locale`, `tooltip.enabled` → đổi thành `tooltip.mode: "on"|"shift"|"off"`, `tooltip.delay_ms` (mặc định 400, DEC-010; `06_DATA_MODEL §7` schema v2 đã sửa theo CHG-009 — Q-F05-04 đã đóng).

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: SPEC-F00 (pnpm, ESLint, CI), SPEC-F04 (`settings_set`, `ErrorCode` list), SPEC-F06 (log cảnh báo key thiếu), SPEC-U05/U06 (nội dung + guide viewer tiêu thụ khung này).
- Rủi ro chính: Paraglide JS được thiết kế quanh hàm message tĩnh tree-shake; tooltip cần **tra key động** từ registry, và `setLocale` mặc định của Paraglide có thể reload trang → spike T-F05-01; phương án lui i18next (ADR-008) giữ nguyên cấu trúc key + facade.
- Rủi ro: 4 phiên bản schema key mâu thuẫn trong tài liệu (Q-F05-01) → chọn schema của tooltip spec (khớp 766 key thực tế); cần CHG cập nhật tài liệu khác.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-F05-01 — Schema key mâu thuẫn: (a) `06_DATA_MODEL §8` `tool.<id>.tooltip.{short,detail,tip,shortcut_note}`, `param.<path>.label`; (b) `03_TOOLTIP_SYSTEM_SPEC §5` + `locales/*.json` thực tế `<module>.<tool>.<field>.{label,tooltip_short,tooltip_long,guide_anchor}`; (c) `03_I18N §3`/I18N-T04 `<module>.<section>.<name>.{label,tooltip.short,tooltip.long,guide}` camelCase (regex loại `_`); (d) TC-UNIT-TIP-001 `tooltip.<id>.{title,desc}`. Spec chọn (b). Cần CHG sửa (a)(c)(d). — UX Lead + Tech Lead — trước Review → **Chốt 2026-12-17:** Chọn (b) `<module>.<tool>.<field>.{label,tooltip_short,tooltip_long,guide_anchor}`; sửa (a)(c)(d) qua CHG.
- [x] Q-F05-02 — Giới hạn `tooltip_short`: 80 (TT §1, 06 §8) vs 90 (I18N-T05) → chọn 80. Module list: I18N §3 (`develop`, `mask`, `liquify`, `error`, `history`…) vs TT §5 (`edit`, `view`…, `common`) → chọn TT §5. — BA — trước Review → **Chốt 2026-12-17:** Giới hạn `tooltip_short` 80 ký tự; danh sách module theo TT §5.
- [x] Q-F05-03 — Paraglide JS (phiên bản BOM) có hỗ trợ: JSON lồng nhau, tra key động, ICU plural, `setLocale` không reload? Nếu ≥ 1 "không" mà không có workaround sạch → kích hoạt phương án B i18next (cập nhật ADR-008). — Frontend (spike T-F05-01) — S1 tuần 1 → **Chốt 2026-12-17:** Mặc định Paraglide JS (ADR-008); nếu spike T-F05-01 có ≥ 1 'không' không workaround sạch thì kích hoạt i18next và cập nhật ADR-008.
- [x] Q-F05-04 — Độ trễ tooltip 400 ms (FR-164, TT-01) vs 450 ms (IMP-TIP-002, `06_DATA_MODEL §7 tooltip.delay_ms`) → chọn 400; 06 §7 đã sửa (CHG-009); IMP-TIP-002 cần sửa theo. — UX Lead — S1
- [x] Q-F05-05 — Quy trình dịch `03_I18N §10` cho phép `en.json` = `"@todo"` vs Hiến chương 5.1 + TC-UNIT-I18N-002 (cấm `@todo`). Đề xuất: `@todo` chỉ được trên nhánh tính năng, main luôn sạch. — PM — trước Review → **Chốt 2026-12-17:** `@todo` chỉ được trên nhánh tính năng; main luôn sạch (TC-UNIT-I18N-002).
- [x] Q-F05-06 — `guide_anchor` dùng slug tệp tiếng Việt cho cả en; `user-guide/en/` hiện chỉ có `01-quick-start.md` (tên khác vi). Quy ước: guide en dùng **cùng tên tệp/anchor** với vi? Trước khi có, rule anchor cho en ở mức warn. — Content/UX — S2 → **Chốt 2026-12-17:** Guide en dùng cùng tên tệp/anchor với vi; rule anchor cho en ở mức warn tới khi đủ guide en (S2).
- [x] Q-F05-07 — Mở rộng văn bản +30% (ADR-008) vs +40% (Hiến chương 5.2, NFR-058) → chọn +40%; sửa ADR-008 bằng ghi chú. — Tech Lead — S1 → **Chốt 2026-12-17:** Mở rộng văn bản +40% (Hiến chương 5.2, NFR-058); ghi chú sửa ADR-008.
- [x] Q-F05-08 — ESLint, `eslint-plugin-svelte`, `typescript-eslint` (MIT, dev-only) chưa có trong BOM §16 → bổ sung mục dev-tool. — Tech Lead — S1 → **Chốt 2026-12-17:** Bổ sung ESLint, `eslint-plugin-svelte`, `typescript-eslint` (MIT, dev-only) vào BOM §16 mục dev-tool.
- [x] Q-F05-09 — Namespace lịch sử (`history.*` trong 06 §2) không thuộc danh sách module → SPEC-P13 dùng `common.history.*`; xác nhận. — UX Lead — S2 → **Chốt 2026-12-17:** SPEC-P13 dùng `common.history.*`.
