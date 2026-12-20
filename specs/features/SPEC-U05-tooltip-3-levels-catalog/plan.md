---
id: PLAN-U05
spec: SPEC-U05
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-U05

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | Đạt | Nội dung + media đóng gói; `HELP-NO-URL`; không đo đếm lượt mở ở MVP. |
| 3.4 Không treo UI | Đạt | Media giải mã bất đồng bộ (`img.decode()`), ≤ 1 media sống. |
| 5 i18n | Đạt | Mọi chuỗi qua `t()`/`tTool()`; nhãn phần là key `common.tooltip.*`; media không chứa chữ. |
| 6.1 Tooltip | Đạt | Mục tiêu chính của spec; phủ đo trên UI thật (`HelpRegistry`) + tĩnh (`help-keys.json`). |
| 6.2 Hướng dẫn | Đạt | Anchor vi/en cùng tên; tầng 3 sang U06. |
| 11 A11y | Đạt | WCAG 1.4.13, 1.1.1, 2.2.2; tầng 2 truy cập bằng bàn phím. |
| 12.1 Không crash | Đạt | Thiếu media/anchor → suy giảm êm (REQ-U05-17/-18). |
| 13 SDD | Đạt | Contract rule + schema trước code. |

## 2. Thiết kế
### 2.1 Vị trí mã
```
ui/src/lib/help/
  content.ts              # getHelpEntry(key, locale) = tTool() + parseLong() + media lookup (memo theo locale)
  parseLong.ts            # hàm thuần (contracts/help-lint-rules.md §2), dùng chung với tools/i18n-check
  registry.svelte.ts      # HelpRegistry (Map<key, Set<WeakRef<Element>>>), hook vào use:help của F05
  HelpTipBody.svelte      # thân tầng 1/2 (F05 HelpTip render slot này)
  HelpMedia.svelte        # <img> lazy + poster + play/pause + loop control
  DevHelpOverlay.svelte   # chỉ import.meta.env.DEV — viền đỏ key thiếu (Ctrl+Alt+H)
ui/public/assets/help/*.webp   # Vite publicDir → URL assets/help/…
build/help-keys.json      # sinh: eslint --emit-help-keys + registries
build/help-media.json     # sinh: pnpm help:media
tools/i18n-check/src/rules/help/*.ts   # HELP-* (TS, cùng runtime với F05 i18n-check)
tools/help-catalog/       # pnpm help:catalog (locales → 04_TOOLTIP_CONTENT_CATALOG.md)
tools/help-media/         # encode.sh + manifest builder (đọc header WebP: VP8X/ANIM/ANMF)
```
### 2.2 Luồng tầng 1→2→3
F05 controller quyết định *khi nào* (delay, warmup, level); U05 cung cấp *cái gì*: `HelpTip` của F05 gọi `HelpTipBody` với `{key, level, target}`. `content.ts` dựng `HelpEntry` (memo theo `(key, locale)`, xóa memo khi `setLocale`). Phím tắt lấy từ `ShortcutRegistry.listActions()` (U01) — action có `toolKey === key` → `keys` — thay vì từ chữ. Tầng 3: nút gọi `emit('help:open-guide', {anchor, sourceKey})`; F1 lần hai (DEC-101, CHG-0030): `controller.ts` (F05) `keyDown("F1")` khi `phase === "l2"` → `openGuide()` (emit + đóng); F1 ở các trạng thái khác giữ hành vi F05 (→ tầng 2).
### 2.3 Media
`help-media.json` import tĩnh (vài KB) → biết trước có media → giữ chỗ 240×150 (CLS 0). `<img loading="lazy" decoding="async">` + `img.decode()`; vòng lặp do chính WebP (loop=2) quyết định, không JS timer; reduced-motion → hiển thị `.poster.webp`, nút phát đổi `src` sang tệp động. Đóng tooltip → gỡ `<img>` (giải phóng bộ nhớ giải mã).
### 2.4 Trích key UI tĩnh
ESLint `require-help-key` (F05) thêm tùy chọn `emitHelpKeys: path` để ghi mọi literal key gặp được (`data-help-key="…"`, `use:help={'…'}`, prop `helpKey="…"`). Key động (từ `ParamMeta.i18n`, `PanelDescriptor.toolKey`, `ShortcutAction.toolKey` — U01 `shell_types.ts`) lấy từ dump registry khi chạy `pnpm build:registries` (chạy module đăng ký ở Node với mock IPC catalog từ fixture `catalog.raw.json`). Hợp nhất → `help-keys.json`.
### 2.5 Phủ runtime
`HelpRegistry.snapshot()` + DOM walker (`button, input, select, textarea, [role=slider|menuitem|tab|switch|checkbox]` không `aria-hidden`) → `interactiveWithoutKey`. E2E đi qua ma trận route × UiLevel (U01) và gom kết quả.

## 3. Contracts
- `contracts/help_types.ts`, `contracts/help-media.schema.json`, `contracts/help-lint-rules.md`, `contracts/content-workflow.md`.
- Thay đổi F05 cần thiết (thêm tùy chọn, không đổi hành vi): ESLint `emitHelpKeys`; slot thân `HelpTip`. F05 đã Approved → CHG cộng thêm do T-U05-02 tạo, chờ duyệt trước khi sửa mã F05 tương ứng.
- Nguồn/license media: `tools/help-media/sources.json` (`{file: {source, license: "CC0-1.0" | "internal-model-release", releaseRef?}}`), kiểm bởi `HELP-MEDIA-SOURCE`.
- Không IPC mới.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit (Vitest) | `parseLong` (vi/en, thiếu nhãn, thứ tự sai), registry mount/unmount/leak, content memo + đổi locale, phím tắt registry, media lookup/fallback | TC-UNIT-HELP-001, -003, -004, -005, -006, -008, -011 |
| Unit (lint) | Mỗi rule HELP-* với fixture tốt/xấu; catalog sync; báo cáo + ngưỡng | TC-UNIT-HELP-002, -007, -009, -010, -012, -013 |
| E2E (Playwright + tauri-driver) | ma trận phủ route × level, khóa + lý do, media + reduced motion, đổi locale khi mở, NVDA/axe, anchor fallback | TC-E2E-HELP-001…006, TC-E2E-003, TC-E2E-004, TC-E2E-021 |
| Perf | decode media, CLS, heap | TC-PERF-HELP-001 |
| Golden | Không áp dụng | — |

## 5. Rollout
- S4: binding + lint chạy ở mức theo bảng §3 `help-lint-rules.md`; sửa anchor sai; catalog sinh tự động (DEC-101).
- S5–S7: nội dung theo module khi module Done; media ưu tiên 20 control Tier 1 (WB, Phơi sáng, Vùng sáng/tối, Độ rõ, Làm mịn da…).
- S8 (string freeze): rule "→E@S8" chuyển lỗi; 100 % phủ; en anchor đủ.
- Không migration dữ liệu người dùng.

## 6. Rủi ro
- WebP động trong WebView2: loop count được tôn trọng (Chromium) — kiểm ở T-U05-06; nếu không, fallback JS dừng sau `durationMs×2` bằng đổi sang poster.
- `emitHelpKeys` bỏ sót key động → bổ sung từ dump registry; E2E phủ runtime là lưới an toàn cuối.
- Khối lượng nội dung — xem spec §8.
