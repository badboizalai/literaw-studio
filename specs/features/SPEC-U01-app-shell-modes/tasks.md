---
id: TASKS-U01
spec: SPEC-U01
status: Draft
---
# Tasks — SPEC-U01

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết trước và xanh (`pnpm test`, `cargo nextest` nếu có Rust); ESLint (`no-literal-ui-string`, `require-help-key`), `svelte-check`, `cargo fmt`, `clippy -D warnings` sạch; key i18n vi + en cùng PR (`pnpm i18n:check` xanh); mọi control mới có `ToolKey` 4 trường; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved.

Đồ thị: `01 → 02 → {03, 04, 06, 08, 10}`; `03 → 05`; `05 → {07, 09}`; `04 → 11`; `{06, 08} → 12`; `{02, 11} → 13`; tất cả → 14 → 15.
IMP liên quan: IMP-UI-001, IMP-UI-011, IMP-UI-020, IMP-UI-021.

## T-U01-01 — Spike đo nền: RAM/khởi động WebView2 + Svelte shell rỗng (Windows Tier B)
- **Refs:** REQ-U01-23, REQ-U01-26, AC-U01-18, NFR-009, NFR-015
- **Depends:** SPEC-F00, SPEC-F04
- **Files:** `spikes/u01-baseline/**` (trên `main`, CHG-014), `specs/features/SPEC-U01-app-shell-modes/verification.md` (§2 số đo nền)
- **Mô tả:** Timebox 0,5 ngày. Đo working set (app + mọi `msedgewebview2.exe`) sau 60 s idle và first-interactive cold/warm với shell rỗng trên runner `windows-latest` và máy Tier B nếu có. Kết quả quyết định ngân sách còn lại cho các module (ghi vào verification §2).
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** n/a (spike) — script đo `tools/bench/idle_ram` dạng nháp, JSON kết quả
- **DoD:**
  - [ ] Số đo ghi vào verification §2 kèm máy/driver/WebView2 build
  - [ ] Không merge vào `main`
- **Trạng thái:** Todo

## T-U01-02 — `AppShell` 6 vùng + landmark + skeleton + theme token
- **Refs:** REQ-U01-01, REQ-U01-16, REQ-U01-22, AC-U01-01, AC-U01-13, IMP-UI-001
- **Depends:** T-U01-01, SPEC-F05
- **Files:** `ui/src/lib/shell/AppShell.svelte`, `ui/src/lib/shell/theme/{tokens.css,apply.ts}`, `ui/src/app.html`, `ui/tests/shell/appShell.test.ts`, `ui/tests/shell/theme.test.ts`, `locales/vi.json`, `locales/en.json` (`common.shell.region.*`)
- **Mô tả:** Bố cục CSS grid 6 vùng, landmark ARIA nhãn i18n, skeleton tĩnh trước khi store sẵn sàng, token màu/khoảng cách từ design system §2, áp `dark|light|auto` và `font_scale` qua biến CSS gốc không reload.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-SHELL-001 (landmark + nhãn), TC-UNIT-SHELL-010 (theme/font scale đổi token, không mount lại)
- **DoD:**
  - [ ] DoD chung
  - [ ] axe-core trong Vitest (jsdom) 0 lỗi landmark
- **Trạng thái:** Todo

## T-U01-03 — `PanelRegistry` thuần + luật chế độ + đếm control `oneclick`
- **Refs:** REQ-U01-04, REQ-U01-05, REQ-U01-06, AC-U01-04, AC-U01-05, `contracts/panel-registry.md`
- **Depends:** T-U01-02
- **Files:** `ui/src/lib/shell/registry/panels.ts`, `ui/tests/shell/panels.test.ts`
- **Mô tả:** Hiện thực `register`, `visible`, `oneclickControlCount`, hỗ trợ `maxLevel`; assert id duy nhất (dev). Không phụ thuộc Svelte (thuần TS) để test bảng.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-UI-003, TC-UNIT-SHELL-002, TC-UNIT-SHELL-003 (bảng 12 panel × 3 chế độ; registry giả 9 control oneclick → fail)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U01-04 — `ShortcutRegistry` + dispatcher IME-safe + kiểm xung đột + JSON mặc định
- **Refs:** REQ-U01-10, REQ-U01-11, AC-U01-08, AC-U01-09, `contracts/shortcuts.default.json`, IMP-UI-020
- **Depends:** T-U01-02
- **Files:** `ui/src/lib/shell/registry/shortcuts.ts`, `ui/src/lib/shell/registry/shortcuts.default.json`, `ui/tests/shell/shortcuts.test.ts`
- **Mô tả:** Chuẩn hóa `KeyboardEvent.code`, phạm vi global/module, chặn một-phím khi `isComposing`/`keyCode 229`/focus ô nhập, `conflicts()`; test tĩnh đọc JSON.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-SHELL-006 (xung đột), TC-UNIT-SHELL-007 (IME: chuỗi sự kiện ghi từ Unikey/EVKey/Windows IME dạng fixture)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U01-05 — Store shell + `ModeSwitch` (CMP-15) + chấm "chỉnh sửa ẩn" + lưu `settings.ui`
- **Refs:** REQ-U01-05, REQ-U01-07, REQ-U01-08, AC-U01-04, AC-U01-06, AC-U01-07, `contracts/ui-state.schema.json`, IMP-UI-011
- **Depends:** T-U01-03, SPEC-F04, SPEC-P02
- **Files:** `ui/src/lib/shell/stores/shell.svelte.ts`, `ui/src/lib/shell/ModeSwitch.svelte`, `crates/literaw-io/src/settings/ui.rs`, `crates/literaw-io/tests/settings_ui.rs`, `ui/tests/shell/modeSwitch.test.ts`, `locales/vi.json`, `locales/en.json` (`edit.mode.hidden_edits`, `common.shell.hidden_edits_count`)
- **Mô tả:** `UiSettings` (Rust, serde + schemars, default, kẹp width) đọc/ghi qua `settings_*`; store runes; `hiddenEdits` từ params sparse (`dev_get_params`) khi `dev://params-changed`; segmented control `radiogroup`; bấm chấm → `revealLevel`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-SHELL-002 (không command tham số khi đổi chế độ — mock IPC ghi lại), TC-UNIT-SHELL-004, TC-UNIT-SHELL-005 (round-trip settings, default `basic`)
- **DoD:**
  - [ ] DoD chung
  - [ ] Schema sinh từ Rust khớp `contracts/ui-state.schema.json` (hoặc cập nhật contract trong cùng PR nếu Opus review đồng ý)
- **Trạng thái:** Todo

## T-U01-06 — Thanh trên: menu HTML, tab module (keep-alive), VI|EN, nút Trợ giúp
- **Refs:** REQ-U01-03, REQ-U01-17, REQ-U01-21, AC-U01-03, AC-U01-14, AC-U01-17
- **Depends:** T-U01-02, T-U01-04
- **Files:** `ui/src/lib/shell/{TopBar,ModuleTabs,MenuBar,LangToggle}.svelte`, `ui/src/routes/+layout.svelte`, `ui/tests/shell/topBar.test.ts`, `locales/vi.json`, `locales/en.json` (`common.nav.*`, `common.shell.{language,help,menu}`)
- **Mô tả:** Module mount lười + giữ DOM (`hidden` + `inert`), giữ vị trí cuộn; menu dùng `common.menu.*` và hành động từ ShortcutRegistry (hiển thị phím); VI|EN gọi `i18n.setLocale`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-SHELL-013 (mọi control có help key), TC-PERF-SHELL-001 (khung đo chuyển module trong Vitest browser mode — ngưỡng chính thức đo ở T-U01-14)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U01-07 — Panel trái/phải/filmstrip: thu gọn, kéo rộng [240, 480], `Tab`
- **Refs:** REQ-U01-02, REQ-U01-09, AC-U01-07
- **Depends:** T-U01-05
- **Files:** `ui/src/lib/shell/SidePanel.svelte`, `ui/src/lib/shell/FilmstripSlot.svelte`, `ui/tests/shell/sidePanel.test.ts`, `locales/vi.json`, `locales/en.json` (`view.panel.*`)
- **Mô tả:** Splitter có `role="separator"` + phím mũi tên; render panel từ `PanelRegistry.visible`; cuộn dọc trong panel; vùng làm việc min 480 px (thu hẹp panel trước khi ép canvas).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-SHELL-005 (lưu/khôi phục width, kẹp), TC-UNIT-SHELL-007 (`Tab` trong ô nhập không ẩn panel)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U01-08 — Host toast/dialog + ánh xạ `IpcError`
- **Refs:** REQ-U01-20, AC-U01-16, DEC-011
- **Depends:** T-U01-02
- **Files:** `ui/src/lib/shell/hosts/{ToastHost,DialogHost}.svelte`, `ui/src/lib/shell/hosts/showIpcError.ts`, `ui/tests/shell/hosts.test.ts`
- **Mô tả:** Hàng đợi ≤ 3 toast, tự đóng 3 s (fake timers), nút hoàn tác; dialog focus trap, `Esc`; `fatal` → dialog; không render `detail`.
- **Routing:** model=haiku · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-SHELL-012
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U01-09 — Định tuyến Undo/Redo toàn cục
- **Refs:** REQ-U01-13, AC-U01-11, FR-150
- **Depends:** T-U01-05, T-U01-04
- **Files:** `ui/src/lib/shell/actions/undo.ts`, `ui/tests/shell/undo.test.ts`
- **Mô tả:** `edit.undo`/`edit.redo` → `dev_undo/dev_redo(sessionId)` ở module edit/retouch/effects; ở library → `libraryUndo` (interface do U02 cung cấp, mock trong test); không gì để hoàn tác → no-op.
- **Routing:** model=haiku · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-SHELL-009, TC-UNIT-UI-004 (đồng bộ store với mock IPC)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U01-10 — Thanh trạng thái + `app_get_memory` + banner suy giảm
- **Refs:** REQ-U01-18, REQ-U01-19, REQ-U01-26, AC-U01-15, IMP-UI-021
- **Depends:** T-U01-02, SPEC-F04
- **Files:** `ui/src/lib/shell/{StatusBar,DegradedBanner}.svelte`, `crates/literaw-app/src/commands/app_memory.rs`, `crates/literaw-app/tests/app_memory.rs`, `ui/tests/shell/statusBar.test.ts`, `locales/vi.json`, `locales/en.json` (`view.status.*`, `common.shell.degraded.*`)
- **Mô tả:** Command `app_get_memory` (Windows `GetProcessMemoryInfo` + tổng tiến trình con WebView2; Linux `/proc`), poll 1 Hz chỉ khi `document.visibilityState === 'visible'`; job progress từ `job://*` (DEC-030); banner 1 lần/lý do/phiên.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-SHELL-011 (định dạng `Intl` vi/en, throttle 1 Hz, banner dedupe)
- **DoD:**
  - [ ] DoD chung
  - [ ] `unsafe` Windows API (nếu có) có `// SAFETY:`
- **Trạng thái:** Todo

## T-U01-11 — Bảng tra phím tắt (tìm không dấu, in)
- **Refs:** REQ-U01-12, AC-U01-10, FR-171
- **Depends:** T-U01-04
- **Files:** `ui/src/lib/shell/hosts/ShortcutSheet.svelte`, `ui/src/lib/text/fold.ts`, `ui/src/lib/shell/theme/print.css`, `ui/tests/shell/shortcutSheet.test.ts`, `locales/vi.json`, `locales/en.json` (`common.shell.shortcuts_sheet.*`, `common.shell.shortcuts`)
- **Mô tả:** Liệt kê theo phạm vi từ `ShortcutRegistry.list(locale)`; hàm `fold` (NFD, bỏ dấu, `đ→d`) dùng chung với guide (U06); CSS print nền trắng.
- **Routing:** model=haiku · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-SHELL-008 ("hoan tac" → "Hoàn tác"; đổi locale khi đang mở)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U01-12 — Kéo-thả, đối số dòng lệnh, single-instance → `app://open-paths`
- **Refs:** REQ-U01-14, REQ-U01-15, AC-U01-12, FR-004
- **Depends:** T-U01-06, T-U01-08, SPEC-U02 (command `lib_open_path`)
- **Files:** `crates/literaw-app/src/shell/{single_instance.rs,open_paths.rs}`, `crates/literaw-app/src/main.rs` (đăng ký plugin), `crates/literaw-app/tests/open_paths.rs`, `ui/src/lib/shell/openPaths.ts`, `ui/tests/shell/openPaths.test.ts`, `locales/vi.json`, `locales/en.json` (`common.shell.drop.*`)
- **Mô tả:** `tauri-plugin-single-instance` (họ Tauri, BOM #12 — xác nhận `cargo deny check` trước khi thêm); lọc đường dẫn tồn tại, giữ Unicode/UNC/`\\?\`; drop handler phân loại thư mục/tệp hỗ trợ/không hỗ trợ.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-SHELL-014 (phân loại đường dẫn: thư mục, RAF, docx, đường dẫn > 260 ký tự, NFD)
- **DoD:**
  - [ ] DoD chung
  - [ ] `cargo deny check` xanh sau khi thêm plugin
- **Trạng thái:** Todo

## T-U01-13 — Cờ phiên + dialog "Khôi phục phiên" + khôi phục sau reload webview
- **Refs:** REQ-U01-24, REQ-U01-25, AC-U01-19, AC-U01-20
- **Depends:** T-U01-02, T-U01-11, SPEC-P13
- **Files:** `crates/literaw-app/src/shell/session_flag.rs`, `crates/literaw-app/tests/session_flag.rs`, `ui/src/lib/shell/hosts/RestoreSessionDialog.svelte`, `ui/src/lib/shell/stores/resync.ts`, `ui/tests/shell/restore.test.ts`, `locales/vi.json`, `locales/en.json` (`common.shell.restore_session.*`)
- **Mô tả:** Core cập nhật `settings.ui.session` khi `dev_open_image`/`dev_close_image`/thoát sạch (ghi nguyên tử như settings); UI đọc khi khởi động, hiển thị basename qua U02; resync sau reload bằng `app_get_state`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-SHELL-015 (state machine cờ phiên: mở/đóng/thoát sạch/kill), TC-INT-IPC-010
- **DoD:**
  - [ ] DoD chung
  - [ ] Không ghi tên tệp/đường dẫn vào `settings.json`
- **Trạng thái:** Todo

## T-U01-14 — E2E & perf: ma trận layout, a11y, bàn phím, offline, khởi động, RAM idle
- **Refs:** AC-U01-01, AC-U01-02, AC-U01-03, AC-U01-12, AC-U01-18, AC-U01-19, AC-U01-21
- **Depends:** T-U01-06, T-U01-07, T-U01-10, T-U01-12, T-U01-13
- **Files:** `ui/e2e/shell/*.spec.ts`, `tools/bench/shell/*`, `.github/workflows/nightly.yml` (job e2e-shell, nếu chưa có), `specs/features/SPEC-U01-app-shell-modes/verification.md`
- **Mô tả:** Playwright + tauri-driver trên `windows-latest`: ma trận DPI 100/150/200 × font 100/150 × vi/en/vi-XA (phát hiện tràn bằng script), axe, `F6`, IME, drag-drop/argv, kill -9 → restore, chặn mạng; bench khởi động và RAM idle 10 lần.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-E2E-SHELL-001…007, TC-E2E-009, TC-E2E-013, TC-E2E-014, TC-E2E-016, TC-E2E-021, TC-PERF-SHELL-001…004
- **DoD:**
  - [ ] DoD chung
  - [ ] Ngân sách §5 đạt hoặc ghi ngoại lệ trong verification §6
- **Trạng thái:** Todo

## T-U01-15 — Review UX: phân bổ panel/chế độ, phím module, luật đếm ≤ 8
- **Refs:** Q-U01-01, Q-U01-02, Q-U01-03, Q-U01-06, Q-U01-08, `contracts/panel-registry.md`
- **Depends:** T-U01-14
- **Files:** `specs/features/SPEC-U01-app-shell-modes/contracts/panel-registry.md`, `specs/features/SPEC-U01-app-shell-modes/contracts/shortcuts.default.json` (chỉ khi spec còn Draft/Review; sau Approved → CHG)
- **Mô tả:** UX Lead duyệt với ảnh chụp 3 chế độ vi/en; chốt câu hỏi mở; persona test nhanh P6 (≤ 8 control, "không choáng").
- **Routing:** model=human · effort=medium · agent=reviewer
- **Test trước:** n/a (review) — biên bản duyệt đính kèm verification §7
- **DoD:**
  - [ ] Câu hỏi mở liên quan được đóng bằng DEC hoặc sửa spec
- **Trạng thái:** Todo

## T-U01-CHG9-01 — `ShortcutRegistry.applyOverrides`, danh sách phím dành riêng, IME, test (CHG-009)
- **Refs:** REQ-U01-10, REQ-U01-28, REQ-U01-29, AC-U01-08, AC-U01-22
- **Depends:** T-U01-15
- **Files:** `ui/src/lib/shell/shortcuts/**`, `specs/features/SPEC-U01-app-shell-modes/contracts/{shell_types.ts,shortcuts.default.json}`
- **Mô tả:** `applyOverrides`/`listActions`/`resetAction`/`onChange`; từ chối xung đột + phím dành riêng; bỏ `actionId` lạ; ghi phím bỏ qua khi IME soạn; AC-U01-08 chạy lại trên bảng sau ghi đè.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ts
- **Test trước:** TC-UNIT-SHELL-016 (đề xuất, `applyOverrides`)
- **Trạng thái:** Todo
