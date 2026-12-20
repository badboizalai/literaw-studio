---
id: SPEC-U05
title: Hệ tooltip 3 tầng — gắn nội dung, media minh họa, deep link hướng dẫn và lint catalog nội dung
status: Approved
version: 0.2
owner: Frontend/UX Engineer (A, R) · UX Lead + Content/Trend Curator (R — nội dung) · i18n Translator (C) · QA (C)
refs:
  fr: [FR-164, FR-165, FR-166, FR-167, FR-168, FR-156, FR-157]
  us: [US-093, US-094, US-095, US-096]
  nfr: [NFR-046, NFR-051, NFR-052, NFR-054, NFR-056, NFR-057]
  adr: [ADR-003]
---
# SPEC-U05 — Hệ tooltip 3 tầng: gắn nội dung, media, deep link và lint catalog

> Nguồn: `docs/05-ux/03_TOOLTIP_SYSTEM_SPEC.md` (TT-01…11, §5 schema, §6 văn phong, §7 media, AC-TT-01…05), `04_TOOLTIP_CONTENT_CATALOG.md` (159 mục), `06_USER_GUIDE_STRUCTURE.md` (anchor). Hiến chương Điều 5, 6.1, 6.2, 11. Nền tảng: **SPEC-F05** (facade `t()/tTool()`, help controller, `HelpTip`/`use:help`, `i18n-check`, ESLint `require-help-key`) — spec này **không** viết lại state machine hay rule F05 mà dựng tầng **nội dung + media + phủ + lint catalog** lên trên. Đích tầng 3 là SPEC-U06. Quyết định áp dụng: DEC-007, DEC-010, DEC-011, DEC-041, DEC-101, DEC-102, DEC-104 (đóng câu hỏi mở: CHG-0030).

## 1. Bối cảnh & mục tiêu
F05 cung cấp "đường ống" tooltip (trễ 400 ms, tầng 1→2, phát `help:open-guide`). Người dùng mới (persona "Lan", US-093/094) chỉ được lợi khi **mọi** control có nội dung đúng, ngắn, nhất quán, có ví dụ trực quan và dẫn tới đúng bài hướng dẫn. Hiện trạng: 159 mục catalog Markdown song song với `locales/*.json` (hai nguồn dễ lệch), nhiều `guide_anchor` trỏ sai bài (14 key về `#can-bang-trang`), file guide đề xuất bởi P06/P09/P10 không tồn tại, chưa có media, chưa có cách đo "100 % control có tooltip" (NFR-056) trên UI thật. Mục tiêu: (1) ba tầng hiển thị hoàn chỉnh với nội dung có cấu trúc và media; (2) **registry trợ giúp** biết mọi control đang mount để đo phủ; (3) **lint catalog nội dung** chạy trong CI (độ dài, thiếu vi/en, anchor gãy, media, đồng bộ catalog); (4) quy trình nội dung để đạt 100 % phủ ở S8.

## 2. Phạm vi
- Trong phạm vi:
  - Bố cục tầng 1 (nhãn + `tooltip_short` + phím tắt từ `ShortcutRegistry` + mặc định/“Nhấp đúp để đặt lại” cho slider + lý do khóa).
  - Bố cục tầng 2: `tooltip_long` tách 4 phần (Là gì / Khi nào dùng / Giá trị thường dùng / Lưu ý) bằng quy ước đánh dấu nội dung; media ví dụ trước/sau (`assets/help/<key>.webp`), lazy, lặp 2 lần rồi dừng, tôn trọng giảm chuyển động; nút "Xem hướng dẫn".
  - Tầng 3: ánh xạ `guide_anchor` → sự kiện `help:open-guide{anchor, sourceKey}` (F05) và F1 lần hai; hành vi khi anchor không có ở locale hiện tại.
  - `HelpRegistry` runtime: đếm control đang mount có `data-help-key`, báo phủ (dev overlay + E2E), phát hiện key thiếu nội dung ở runtime (dev assert).
  - Manifest media được sinh lúc build (`help-media.json`) để UI biết key nào có media mà không thăm dò file.
  - **`help-lint`** (mở rộng `pnpm i18n:check` bằng nhóm rule `HELP-*`): phủ key UI ↔ locale, cấu trúc `tooltip_long`, anchor en, phím tắt trong chữ ↔ registry, media (kích thước, định dạng, khung hình, lặp, mồ côi), catalog Markdown đồng bộ, báo cáo phủ NFR-056.
  - Bộ sinh `04_TOOLTIP_CONTENT_CATALOG.md` từ locales (một nguồn sự thật = locales).
  - Kế hoạch nội dung: sửa anchor sai, bổ sung key còn thiếu cho control của U01–U04, U06, U07 và module có sẵn; quy trình duyệt nội dung (UX Lead + Trend Curator + translator).
- **Ngoài phạm vi (Out of scope):**
  - State machine, thời gian, định vị, ARIA cơ bản của tooltip; cài đặt Bật/Chỉ Shift/Tắt và độ trễ (F05 T-F05-11…13).
  - Rule i18n chung (PARITY, EMPTY, NFC, LEN, PLACEHOLDER, ANCHOR vi) — F05 sở hữu; U05 chỉ thêm rule `HELP-*`.
  - Trình xem hướng dẫn, chỉ mục tìm kiếm, nội dung bài viết (U06); tour/coach mark (U07).
  - Từ điển thuật ngữ hover (FR-169, C, v1); Ctrl+K tìm lệnh (FR-170, v1) — chỉ để chỗ nối.
  - Đo đếm lượt mở tooltip (TT §7 "phân tích opt-in") — thuộc telemetry opt-in (D06), không bật ở MVP.
  - Nội dung tham số của P05–P10/R0x/M0x (spec đó sở hữu chữ; U05 sở hữu lint, bố cục và việc vá anchor/catalog chung).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-U05-01 | Ubiquitous | Mọi control tương tác (theo phạm vi ESLint `require-help-key` của F05) SHALL tham chiếu một tool-leaf có đủ 4 trường `label`, `tooltip_short`, `tooltip_long`, `guide_anchor` ở **mọi** locale phát hành (vi, en). | FR-164, FR-165, NFR-056, DEC-007, BR-023 |
| REQ-U05-02 | Ubiquitous | Nguồn sự thật nội dung tooltip SHALL là `locales/<locale>.json`; `docs/05-ux/04_TOOLTIP_CONTENT_CATALOG.md` SHALL được sinh từ locales bằng `pnpm help:catalog` và CI SHALL fail khi tệp catalog lệch với bản sinh. | DEC-012 (tinh thần một nguồn), FR-156 |
| REQ-U05-03 | Event | WHEN tầng 1 hiện, hệ thống SHALL hiển thị `label` (đậm), `tooltip_short`, và nếu có: phím tắt lấy từ `ShortcutRegistry` theo locale/bàn phím hiện tại, với slider dòng "Mặc định: {value} · Nhấp đúp để đặt lại" (`value` định dạng `Intl`), với control bị khóa dòng lý do từ `disabledReasonKey` (bọc bằng `common.tooltip.disabled_reason`, ICU `{reason}`). | FR-164, TT-06, TT-07, REQ-U01-10 |
| REQ-U05-04 | Ubiquitous | `tooltip_long` SHALL theo cấu trúc *Là gì → Khi nào dùng → Giá trị thường dùng → Lưu ý*; ba phần sau SHALL bắt đầu bằng nhãn phần chuẩn của locale (`common.tooltip.when`, `common.tooltip.typical`, `common.tooltip.pitfall` + dấu `:`) để UI tách và trình bày thành 4 khối có tiêu đề. | FR-165, TT §6.12 |
| REQ-U05-05 | Event | WHEN tầng 2 hiện, hệ thống SHALL hiển thị văn bản ngay (≤ 100 ms sau trigger, F05) và, nếu `help-media.json` có mục cho key, tải media cục bộ không chặn văn bản, giữ chỗ khung 240×150 CSS px để không dịch bố cục. | FR-168, TT-08, NFR-054 |
| REQ-U05-06 | State | WHILE người dùng bật "Giảm chuyển động" (OS hoặc cài đặt), media động SHALL hiển thị khung đầu tĩnh với nút phát; ngược lại SHALL tự phát đúng 2 vòng rồi dừng ở khung cuối. | TT-08, WCAG 2.2.2, NFR-051 |
| REQ-U05-07 | Ubiquitous | Mỗi media SHALL là WebP (tĩnh hoặc động) 240×150 px (hoặc 480×300 cho DPI cao), ≤ 80 KB, ≤ 3 s, số vòng lặp mã hóa = 2, nằm trong gói cài đặt, không tải mạng; tổng media ≤ 8 MB; mỗi media SHALL có mục nguồn trong `tools/help-media/sources.json` với license `CC0-1.0` hoặc `internal-model-release` (ảnh nội bộ có giấy đồng ý chân dung). | FR-168, NFR-046, TT §7, DEC-101, Hiến chương 8.1 |
| REQ-U05-08 | Ubiquitous | Media SHALL có văn bản thay thế sinh từ `common.tooltip.example_alt` (ICU `{label}`) và SHALL không là kênh thông tin duy nhất (văn bản tầng 2 tự đủ nghĩa). | NFR-051, WCAG 1.1.1 |
| REQ-U05-09 | Event | WHEN người dùng chọn "Xem hướng dẫn" ở tầng 2, hoặc nhấn F1 lần nữa khi tầng 2 đang hiện (DEC-101), hệ thống SHALL phát `help:open-guide{anchor: guide_anchor, sourceKey}` (tầng 3) và đóng tooltip. | FR-167, REQ-F05-14 |
| REQ-U05-10 | Ubiquitous | `guide_anchor` SHALL có dạng `<file-không-đuôi>#<anchor>` và SHALL trỏ tới heading có `{#anchor}` tồn tại trong `docs/05-ux/user-guide/vi/<file>.md`; tệp và anchor SHALL giống nhau giữa vi và en (cùng tên tệp, cùng anchor). | FR-167, Q-F05-06, AC-GD-02 |
| REQ-U05-11 | Ubiquitous | Ánh xạ control → bài hướng dẫn SHALL đúng ngữ nghĩa: anchor của một tool-leaf SHALL thuộc mục có tiêu đề hoặc từ khóa chứa nhãn của control (kiểm bằng lint mức cảnh báo + duyệt nội dung); tỷ lệ đúng ≥ 95 %. | FR-167 |
| REQ-U05-12 | Ubiquitous | `HelpRegistry` SHALL ghi nhận mọi phần tử mang `data-help-key` khi mount/unmount (qua `use:help`/`HelpTip`), và ở bản dev SHALL hiển thị cảnh báo console + viền đỏ (tùy chọn overlay `Ctrl+Alt+H`) cho key không tồn tại hoặc thiếu trường ở locale hiện tại. | AC-TT-01, NFR-056 |
| REQ-U05-13 | Ubiquitous | CI SHALL chạy `pnpm i18n:check` gồm nhóm rule `HELP-*` (`contracts/help-lint-rules.md`); rule mức E SHALL fail PR: key UI không có trong locale, thiếu vi/en, `tooltip_short` > 80 grapheme (F05 LEN), anchor vi gãy, anchor en gãy (từ string freeze S8), media vi phạm REQ-U05-07 (kể cả thiếu nguồn/license), catalog Markdown lệch. | FR-164, NFR-056, AC-TT-01, DEC-010 |
| REQ-U05-14 | Ubiquitous | Tập key UI tĩnh SHALL được trích bởi ESLint `require-help-key` (chế độ xuất `--emit-help-keys`) cùng `PanelRegistry`/`ShortcutRegistry`/`ParamMeta.i18n` vào `build/help-keys.json`; `help-lint` SHALL dùng tệp này làm tập "control phải có nội dung". | NFR-056, REQ-U03-02 |
| REQ-U05-15 | Ubiquitous | Phím tắt nhắc trong `tooltip_short`/`tooltip_long` (mẫu `Phím: X`, `Key: X`, `Phím tắt: X`) SHALL khớp phím của action trong `ShortcutRegistry` có `toolKey` = key của tooltip (U01 `ShortcutAction.toolKey`); nếu lệch, lint SHALL cảnh báo (W) và UI SHALL ưu tiên dòng phím tắt từ registry. | FR-171, TT §6.10 |
| REQ-U05-16 | Event | WHEN đổi ngôn ngữ trong khi tooltip đang hiện, nội dung tầng 1/2 kể cả nhãn phần và alt media SHALL cập nhật tại chỗ, không đóng tooltip. | TT-11, AC-TT-04, FR-156 |
| REQ-U05-17 | If…then | IF `guide_anchor` không tồn tại ở locale hiện tại lúc chạy (bản dev hoặc guide en chưa đủ), THEN hệ thống SHALL vẫn mở U06 với bài vi tương ứng kèm nhãn "Chưa dịch" (U06) và SHALL không hiển thị lỗi kỹ thuật. | AC-GD-04, Điều 12.1 |
| REQ-U05-18 | If…then | IF media lỗi giải mã hoặc thiếu tệp, THEN tầng 2 SHALL ẩn khung media (không chừa ô trống) và SHALL ghi log `warn` một lần cho key đó. | Điều 12.1 |
| REQ-U05-19 | Ubiquitous | Nội dung SHALL tuân văn phong TT §6 (thân thiện, có con số, nói hậu quả, trung lập thẩm mỹ, không đổ lỗi); bản en dùng thuật ngữ Lightroom; thuật ngữ theo `_glossary_rules.json`. | TT §6, FR-163, BR-024 |
| REQ-U05-20 | Ubiquitous | Tầng tooltip SHALL đạt WCAG 2.2 AA: tương phản ≥ 4,5:1, media có alt, tầng 2 đọc được bằng trình đọc màn hình (vùng `role="tooltip"` gắn `aria-describedby`; nội dung tầng 2 mở bằng phím thành vùng có thể focus với nút "Xem hướng dẫn" truy cập bằng Tab), không che con trỏ quá ô control (WCAG 1.4.13: có thể đóng, có thể hover, bền vững). | NFR-051, NFR-052, WCAG 1.4.13 |
| REQ-U05-21 | Ubiquitous | Tooltip SHALL hoạt động hoàn toàn offline; không có tài nguyên mạng trong nội dung (lint cấm `http(s)://` trong `tooltip_*` trừ allowlist trang chủ dự án). | NFR-046, Điều 1 |
| REQ-U05-22 | Ubiquitous | `help-lint --report` SHALL xuất báo cáo phủ (JSON + Markdown): % tool-leaf có đủ 4 trường theo locale, % có media, % anchor hợp lệ vi/en, danh sách key thiếu theo module; CI SHALL đính báo cáo làm artifact và đặt ngưỡng tăng dần theo sprint (`contracts/help-lint-rules.md` §3). | NFR-056 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-U05-01** (REQ-U05-01, -12, -14) — Given bản build có đủ module MVP, When E2E duyệt mọi module/chế độ (`oneclick/basic/advanced`) và đọc `HelpRegistry`, Then 100 % phần tử tương tác có `data-help-key`, 100 % key đó có 4 trường không rỗng ở vi và en; khác biệt so với `build/help-keys.json` = 0.
  - Kiểm chứng: TC-E2E-HELP-001, TC-UNIT-HELP-001
- **AC-U05-02** (REQ-U05-02) — Given sửa một `tooltip_short` trong `locales/vi.json` mà không chạy `pnpm help:catalog`, When CI chạy, Then rule `HELP-CATALOG-SYNC` fail chỉ rõ key; sau khi chạy lệnh sinh, diff catalog chỉ chứa dòng của key đó.
  - Kiểm chứng: TC-UNIT-HELP-002
- **AC-U05-03** (REQ-U05-03, -15) — Given slider Phơi sáng (mặc định 0, phím không có) và nút Cảnh báo cháy/tối (phím `J`), When hover 400 ms, Then tầng 1 slider có dòng "Mặc định: 0,00 EV · Nhấp đúp để đặt lại"; tầng 1 nút có "Phím tắt: J" lấy từ registry; đổi phím trong registry giả lập thành `K` → hiển thị `K` và lint báo `HELP-SHORTCUT` (W).
  - Kiểm chứng: TC-UNIT-HELP-003, TC-UNIT-HELP-004
- **AC-U05-04** (REQ-U05-03) — Given nút "Làm mịn da" bị khóa vì không có khuôn mặt (`disabledReasonKey`), When focus bằng Tab, Then tầng 1 hiện lý do khóa và trình đọc màn hình đọc nhãn + lý do.
  - Kiểm chứng: TC-E2E-HELP-002
- **AC-U05-05** (REQ-U05-04) — Given `tooltip_long` vi của `edit.basic.highlights`, When tầng 2 hiện, Then có 4 khối với tiêu đề "Là gì", "Khi nào dùng", "Giá trị thường dùng", "Lưu ý" (en: "What it is", "When to use", "Typical values", "Watch out"); một `tooltip_long` thiếu nhãn phần → hiển thị nguyên khối văn bản (không vỡ) và lint `HELP-LONG-STRUCT` báo W (E từ S8 cho tool-leaf Tier 1–2).
  - Kiểm chứng: TC-UNIT-HELP-005
- **AC-U05-06** (REQ-U05-05, -06, -08) — Given key có media 60 KB, When tầng 2 hiện, Then văn bản hiện ≤ 100 ms sau trigger, khung 240×150 giữ chỗ (CLS = 0), media phát 2 vòng rồi dừng; với `prefers-reduced-motion: reduce` → khung đầu tĩnh + nút phát có nhãn; `img.alt` = `t('common.tooltip.example_alt', {label})`.
  - Kiểm chứng: TC-UNIT-HELP-006, TC-E2E-HELP-003, TC-PERF-HELP-001
- **AC-U05-07** (REQ-U05-07, -13) — Given thư mục `assets/help/` có tệp 95 KB, tệp PNG, tệp 320×200, tệp không có key tương ứng, tệp WebP lặp vô hạn, tệp không có mục trong `tools/help-media/sources.json`, When `pnpm i18n:check`, Then lần lượt lỗi `HELP-MEDIA-SIZE`, `HELP-MEDIA-FORMAT`, `HELP-MEDIA-DIM`, cảnh báo `HELP-MEDIA-ORPHAN`, lỗi `HELP-MEDIA-LOOP`, lỗi `HELP-MEDIA-SOURCE`; tổng > 8 MB → `HELP-MEDIA-BUDGET`.
  - Kiểm chứng: TC-UNIT-HELP-007
- **AC-U05-08** (REQ-U05-09, -10) — Given tầng 2 của Vùng sáng đang hiện, When bấm "Xem hướng dẫn" (hoặc nhấn F1 lần nữa khi đang focus), Then phát đúng 1 `help:open-guide{anchor:"03-chinh-sua-co-ban#tong", sourceKey:"edit.basic.highlights"}`, tooltip đóng, U06 mở đúng heading.
  - Kiểm chứng: TC-UNIT-HELP-008, TC-E2E-004
- **AC-U05-09** (REQ-U05-10, -13) — Given locale có anchor trỏ tệp không tồn tại (`06-chi-tiet#sharpen`) và một anchor có ở vi nhưng thiếu ở en, When `i18n:check`, Then lỗi `I18N-ANCHOR` (F05, vi) và `HELP-ANCHOR-EN` (W trước S8, E từ S8) chỉ rõ key, tệp, anchor.
  - Kiểm chứng: TC-UNIT-I18N-013, TC-UNIT-HELP-009
- **AC-U05-10** (REQ-U05-11) — Given 159+ tool-leaf, When chạy `help-lint --report`, Then rule `HELP-ANCHOR-SEMANTIC` (W) liệt kê key mà tiêu đề/`keywords` của mục đích không chứa nhãn control (đã bỏ dấu); sau đợt sửa nội dung S8 danh sách cảnh báo ≤ 5 % số key và mỗi mục còn lại có ghi chú duyệt.
  - Kiểm chứng: TC-UNIT-HELP-010
- **AC-U05-11** (REQ-U05-16) — Given tầng 2 tiếng Việt đang hiện (kèm media), When đổi sang English, Then nội dung, tiêu đề 4 khối và alt đổi sang en trong ≤ 200 ms, tooltip không đóng.
  - Kiểm chứng: TC-E2E-003, TC-E2E-HELP-004
- **AC-U05-12** (REQ-U05-17, -18) — Given locale en và anchor chỉ có ở vi, When mở tầng 3, Then U06 mở bài vi kèm nhãn "Chưa dịch", không có hộp lỗi; Given media bị xóa khỏi gói, When mở tầng 2, Then không có khung trống, log `warn` đúng 1 lần.
  - Kiểm chứng: TC-UNIT-HELP-011, TC-E2E-HELP-005
- **AC-U05-13** (REQ-U05-20) — Given NVDA bật, When Tab tới slider Độ rõ và nhấn F1, Then NVDA đọc nhãn, giá trị, `tooltip_short` (mô tả), rồi nội dung tầng 2; Tab vào được nút "Xem hướng dẫn"; Esc đóng và trả focus về slider; axe 0 vi phạm nghiêm trọng; tooltip đạt 3 điều kiện WCAG 1.4.13.
  - Kiểm chứng: TC-E2E-HELP-006, TC-E2E-021
- **AC-U05-14** (REQ-U05-19, -21) — Given locale có `tooltip_long` chứa `https://example.com` và thuật ngữ cấm theo glossary, When `i18n:check`, Then lỗi `HELP-NO-URL` và cảnh báo `I18N-GLOSSARY` (F05).
  - Kiểm chứng: TC-UNIT-HELP-012
- **AC-U05-15** (REQ-U05-22) — Given CI chạy trên nhánh main, When job `web` của `pr.yml` (bước `pnpm i18n:check`) xong, Then artifact `help-coverage.{json,md}` có % phủ 4 trường vi/en, % media, % anchor; ngưỡng sprint hiện tại (bảng §3 `help-lint-rules.md`) không đạt → job fail.
  - Kiểm chứng: TC-UNIT-HELP-013

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Tầng 1 sau hover | 400 ms ± 50 ms (F05) | E2E timing | TC-E2E-TIP-001 |
| Tầng 2 văn bản sau trigger | ≤ 100 ms (F05) | E2E timing | TC-UNIT-TIP-007 |
| Media khung đầu tiên sau tầng 2 hiện | p95 ≤ 150 ms Tier B (tệp cục bộ) | `img.decode()` timestamp | TC-PERF-HELP-001 |
| Dịch bố cục do media | CLS = 0 | PerformanceObserver `layout-shift` | TC-E2E-HELP-003 |
| Kích thước media | ≤ 80 KB/tệp; tổng ≤ 8 MB | `help-lint` | TC-UNIT-HELP-007 |
| Bộ nhớ media đang giải mã | ≤ 1 media tại một thời điểm; giải phóng khi đóng | heap snapshot | TC-PERF-HELP-001 |
| `HelpRegistry` overhead | ≤ 0,05 ms/mount; ≤ 200 KB heap cho ~400 control | Vitest bench | TC-UNIT-HELP-001 |
| `pnpm i18n:check` (gồm HELP-*) | ≤ 10 s trên CI runner | thời gian job | TC-UNIT-HELP-013 |
| Phủ nội dung (NFR-056) | 100 % tool-leaf đủ 4 trường vi/en tại S8; ≥ 95 % anchor đúng ngữ nghĩa | `help-coverage.json` | TC-UNIT-HELP-013 |
| Độ chính xác màu | Không áp dụng (media minh họa sRGB, không dùng để đánh giá màu) | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- **Chuỗi thường mới** (`common.tooltip.*`): `when` ("Khi nào dùng" / "When to use"), `what` ("Là gì" / "What it is"), `default_value` (ICU `{value}`: "Mặc định: {value}"), `example_alt` (ICU `{label}`: "Ví dụ trước/sau cho {label}"), `example_play`, `example_pause`, `dev_missing_key` (chỉ bản dev — vẫn qua i18n). Dùng lại: `common.tooltip.{shortcut,more,typical,pitfall,guide_link,double_click_reset,disabled_reason}` (lý do khóa dùng `disabled_reason` ICU `{reason}` sẵn có, không thêm key tiền tố); nhãn "Chưa dịch" là `common.guide.untranslated` của U06.
- **Nhãn phần có sẵn:** `common.tooltip.typical`/`pitfall` đã là "Giá trị thường dùng"/"Lưu ý" (vi) và "Typical values"/"Watch out" (en) — khớp chữ trong `tooltip_long` hiện có (170/190 tool-leaf vi và en tách được đủ 4 phần lúc duyệt); không đổi chữ.
- **Không có tool-leaf mới cho chính hệ tooltip** ngoài overlay dev (không hiển thị cho người dùng cuối).
- **Sửa anchor** (danh sách đầu vào cho T-U05-10; chỉ dùng anchor đã có theo Q-U03-05/CHG-0022): 11 key `edit.basic.{exposure,contrast,highlights,shadows,whites,blacks,texture,clarity,dehaze,vibrance,saturation}` đang trỏ `#can-bang-trang` → `03-chinh-sua-co-ban#tong`; `edit.basic.auto` → `03-chinh-sua-co-ban#phoi-sang-va-tone`; key WB (`edit.basic.{temperature,tint,wb_mode}`, `edit.wb.*`) giữ `#can-bang-trang`. Anchor tệp không tồn tại của P06/P09/P10 đã được T-F05-05 sửa (`I18N-ANCHOR` vi xanh); U05 chỉ rà ngữ nghĩa (`HELP-ANCHOR-SEMANTIC`).
- **Hướng dẫn:** mục mới đề xuất `00-gioi-thieu#goi-y-va-tro-giup` (cách dùng 3 tầng tooltip, F1, tắt gợi ý) — U06 viết bài.
- **A11y:** REQ-U05-20; media không tự phát khi giảm chuyển động; nhãn phần là `<h4>` trong tầng 2 để trình đọc màn hình điều hướng.
- **Văn phong:** TT §6; lint chỉ kiểm điều đo được (độ dài, URL, glossary, cấu trúc); phần còn lại qua duyệt nội dung (checklist T-U05-11).

## 7. Dữ liệu & hợp đồng
- `contracts/help_types.ts` — `HelpEntry` (đã tách 4 phần), `HelpMediaManifest`, `HelpRegistry` API, `HelpCoverageReport`, `parseLong()`.
- `contracts/help-lint-rules.md` — nhóm rule `HELP-*` (mức, kiểm tra, TC) + ngưỡng phủ theo sprint + định dạng báo cáo.
- `contracts/help-media.schema.json` — schema `help-media.json` sinh lúc build.
- `contracts/content-workflow.md` — quy trình viết/duyệt/dịch nội dung và media (định dạng nguồn, công cụ mã hóa, checklist).
- IPC: **không** dùng `tooltip_get` (05_API_CONTRACTS §11) — nội dung đã đóng gói trong UI qua Paraglide; `tooltip_get` bị bỏ theo DEC-104 (đồng bộ 05_API_CONTRACTS thuộc đợt sync tài liệu, không thuộc task U05).
- Không đổi sidecar/schema dữ liệu người dùng.

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** F05 (T-F05-02/03 i18n-check, T-F05-10 require-help-key, T-F05-11 controller, T-F05-12 HelpTip), U01 (T-U01-03 PanelRegistry, T-U01-04 ShortcutRegistry), U03 (`ParamMeta.i18n`), U06 (đích tầng 3, nhãn "Chưa dịch"), nội dung từ P05–P10, R01–R06, M01, L01–L04, P12.
- **Rủi ro:** khối lượng nội dung (~200+ tool-leaf × 2 locale + ≥ 60 media) → chia theo module, ngưỡng phủ tăng dần (S4 40 % → S8 100 %), Haiku nháp bản en, người duyệt bắt buộc.
- **Rủi ro:** media động WebP nặng/mờ → quy trình mã hóa chuẩn (`contracts/content-workflow.md` §3), ưu tiên ảnh tĩnh chia đôi trước/sau khi động không thêm giá trị.
- **Rủi ro:** anchor sai ngữ nghĩa khó lint tự động → rule W + duyệt; RISK-012 (nội dung trend không chính xác) áp dụng cho "Giá trị thường dùng".

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-U05-01 — Giới hạn media: TT §7 ≤ 80 KB, FR-168 ≤ 150 KB, IMP-TIP-006 ≤ 40 KB. — UX Lead + PM — S4 → **Chốt 2026-12-20 (CHG-0030):** ≤ 80 KB/tệp (81 920 byte), tổng ≤ 8 MiB — đã là DEC-101; không cần DEC mới. FR-168/IMP-TIP-006 cập nhật ở đợt sync tài liệu.
- [x] Q-U05-02 — FR-165 nói tooltip dài cho Tier 1–2; DEC-007 yêu cầu 4 trường cho mọi tool-leaf. — UX Lead — S4 → **Chốt 2026-12-20 (CHG-0030):** theo đề xuất và DEC-101 ("đủ 4 trường cho mọi control lá"): `HELP-UI-KEY` (E) cho mọi tool-leaf; cấu trúc 4 phần `HELP-LONG-STRUCT` là W, chuyển E từ S8 chỉ cho tool-leaf hiện ở `oneclick`/`basic` (Tier 1–2).
- [x] Q-U05-03 — BR-023 ghi tooltip ngắn ≤ 90 ký tự; DEC-010 ≤ 80. — BA — S4 → **Chốt 2026-12-20 (CHG-0030):** ≤ 80 grapheme (DEC-010, DEC-101 đã ghi "sửa BR-023"); rule `I18N-LEN` của F05 (đã merge) giữ nguyên; sửa chữ BR-023 thuộc đợt sync tài liệu.
- [x] Q-U05-04 — `tooltip_get`/`onboarding_*` trong 05_API_CONTRACTS §11 trả trường kiểu cũ (`title/body`). — Tech Lead — S4 → **Chốt 2026-12-20 (CHG-0030):** DEC-104 đã bỏ `tooltip_get` (và `guide_*`); U05 không thêm IPC; payload `onboarding_*` thuộc U07.
- [x] Q-U05-05 — F1 lần 2 → tầng 3 hay `Shift+F1`. — UX Lead — S4 → **Chốt 2026-12-20 (CHG-0030):** theo DEC-101: F1 lần 1 = tầng 2, F1 khi tầng 2 đang hiện = tầng 3 (không có `Shift+F1`, không cờ cấu hình). Cài trong `controller.ts` của F05 (`keyDown("F1")` ở `l2` → `openGuide()`), giữ nguyên hành vi F1 ở các trạng thái khác (T-U05-05).
- [x] Q-U05-06 — Đảo chiều catalog: locales là nguồn, catalog sinh tự động (ghi chú ở `_notes`). — PM + UX Lead — S4 → **Chốt 2026-12-20 (CHG-0030):** theo đề xuất, đã là DEC-101 (`locales/*.json` là nguồn; `04_TOOLTIP_CONTENT_CATALOG.md` sinh, CI kiểm đồng bộ). Ghi chú nguồn trend ở `locales/_notes/vi.notes.json` (không đóng gói). T-U05-09 không còn điều kiện chờ.
- [x] Q-U05-07 — Nhãn phần trong `tooltip_long` vs 4 trường con `tooltip_long.what/when/...`. — Content Lead — S4 → **Chốt 2026-12-20 (CHG-0030):** giữ schema 4 trường DEC-007 và tách theo nhãn phần (phương án không đổi schema/`ToolKey`/rule F05). Không viết lại toàn bộ catalog: lúc duyệt 170/190 tool-leaf vi và en đã đúng mẫu nhãn; T-U05-10 chỉ sửa mục `HELP-LONG-STRUCT` báo.
- [x] Q-U05-08 — Chủ sở hữu media và license ảnh nguồn. — PM + Legal — S5 → **Chốt 2026-12-20 (CHG-0030):** PM chịu trách nhiệm (A), Content/Trend Curator tạo (R), UX Lead duyệt. Nguồn chỉ được: ảnh CC0-1.0 hoặc ảnh nội bộ có giấy đồng ý chân dung (model release) lưu ngoài repo; cấm ảnh khách hàng/người dùng và ảnh tải từ web không rõ license. Mỗi tệp có mục `{source, license, releaseRef?}` trong `tools/help-media/sources.json`; rule `HELP-MEDIA-SOURCE` (E) chặn tệp thiếu mục (Hiến chương 8.1).
