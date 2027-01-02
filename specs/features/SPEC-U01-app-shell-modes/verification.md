---
id: VER-U01
spec: SPEC-U01
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-U01

> Skeleton — điền khi các task Done. Ô trống = chưa chạy; không điền ước lượng.

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-U01-01 | REQ-U01-01, -22 | TC-E2E-021, TC-E2E-013, TC-UNIT-SHELL-001 | TC-UNIT-SHELL-001 đạt (jsdom: 6 landmark vi/en, F6, axe; không đo tương phản/focus ring thật); TC-E2E chưa chạy T-U01-14 (Chromium): kiểm 6 landmark, F6/Shift+F6 và axe vi/en trên 5 tab; ghi nhận lỗi axe không ổn định khi tooltip của tab đang hiện. Chưa kiểm focus ring của mọi control và bàn phím-only trên Windows. | T-U01-02, `ui/tests/shell/appShell.test.ts` |
| AC-U01-02 | REQ-U01-02 | TC-E2E-014, TC-E2E-SHELL-001 | Chưa chạy T-U01-14 (Chromium): 15/18 tổ hợp đạt. Tổ hợp font 150% + nhãn tab giả lập vi-XA tràn thanh trên ở cả 3 DPI giả lập. Chưa kiểm DPI hệ điều hành, đa màn hình hoặc toàn bộ nội dung module. | `ui/e2e/shell/` |
| AC-U01-03 | REQ-U01-03 | TC-PERF-SHELL-001, TC-E2E-SHELL-002 | Một phần (jsdom): giữ DOM, hidden+inert, khung đo TC-PERF-SHELL-001 đạt; chưa chạy browser mode, chưa đo layout/paint, sessionId và vị trí cuộn thật (T-U01-14) T-U01-14 (Chromium): 40 lượt chuyển panel đã nạp, giữ DOM và scrollTop=300 với nội dung kiểm thử, không phát beforeunload. Chưa có session ảnh thật để so sessionId. | T-U01-06, `ui/tests/shell/topBar.test.ts` |
| AC-U01-04 | REQ-U01-04, -05 | TC-UNIT-UI-003, TC-UNIT-SHELL-002 | Một phần: bảng hiển thị 3 chế độ đạt (`panels.test.ts`); TC-UNIT-SHELL-002 đạt (mock IPC: đổi chế độ chỉ gọi `settings_set`); chưa đo ≤ 100 ms | T-U01-03; T-U01-05, `ui/tests/shell/modeSwitch.test.ts` |
| AC-U01-05 | REQ-U01-06 | TC-UNIT-SHELL-003, TC-E2E-009 | TC-UNIT-SHELL-003 đạt ở mức registry (6 ≤ 8; 9 control được đếm đúng); đếm trên registry thật và E2E chưa chạy T-U01-14: TC-E2E-009 chờ chế độ Một chạm có control thật trong shell. | T-U01-03 |
| AC-U01-06 | REQ-U01-07 | TC-UNIT-SHELL-004, TC-E2E-009 | TC-UNIT-SHELL-004 đạt (đếm 2 panel ẩn, bấm chấm → `advanced`, không command tham số); chưa so hash khung preview, `ModeSwitch` chưa mount trong `AppShell`, TC-E2E-009 chưa chạy T-U01-14: TC-E2E-009 chờ chế độ và preview có tham số thật. | T-U01-05, `ui/tests/shell/modeSwitch.test.ts` |
| AC-U01-07 | REQ-U01-08, -09 | TC-UNIT-SHELL-005, TC-E2E-SHELL-003 | Một phần: TC-UNIT-SHELL-005 đạt (round-trip level/module/panel/width, kẹp 240–480, mặc định `basic`). Test thành phần xác nhận kéo đến hai giới hạn và bỏ thay đổi khi hủy kéo. Test shell xác nhận gộp thay đổi chiều rộng/trạng thái thu gọn vào bản ghi cài đặt, khôi phục sau khi mount lại và bỏ qua Tab trong ô nhập. Chromium xác nhận chiều rộng đổi khi kéo và vùng làm việc giữ tối thiểu 480 px khi thu hẹp cửa sổ. Chưa chạy TC-E2E-SHELL-003 trên Windows. T-U01-14: thêm ca kéo panel và kiểm settings IPC trước khi reload; chưa chạy Windows. | T-U01-05, `ui/tests/shell/modeSwitch.test.ts`, `crates/literaw-core/tests/settings_ui.rs`; T-U01-07, `ui/tests/shell/sidePanel.test.ts` |
| AC-U01-08 | REQ-U01-10 | TC-UNIT-SHELL-006 | Đạt (bảng mặc định 0 xung đột; cặp trùng giả lập bị chỉ rõ `actionId`); bảng sau ghi đè 0 cặp trùng (TC-UNIT-SHELL-016) | T-U01-04, `ui/tests/shell/shortcuts.test.ts`; T-U01-CHG9-01, `ui/tests/shell/shortcutOverrides.test.ts` |
| AC-U01-09 | REQ-U01-11 | TC-UNIT-SHELL-007, TC-E2E-013 | TC-UNIT-SHELL-007 đạt ở dispatcher và listener `keydown` của shell: Tab ẩn/hiện hai panel, giữ nguyên filmstrip và bỏ qua ô nhập số, ô nhập chữ và sự kiện IME đang soạn. Chưa chạy TC-E2E-013 với Unikey/EVKey/Windows IME thật T-U01-14 (Chromium): chuỗi sự kiện composition giả lập và Tab trong ô tìm kiếm không đổi panel; Tab ngoài ô nhập đổi panel. Bộ gõ thật còn chờ. | T-U01-04, `ui/tests/shell/shortcuts.test.ts`; T-U01-07, `ui/tests/shell/sidePanel.test.ts` |
| AC-U01-10 | REQ-U01-12 | TC-UNIT-SHELL-008, TC-E2E-SHELL-004 | TC-UNIT-SHELL-008 đạt (`ShortcutSheet` với registry giả: "hoan tac" → "Hoàn tác", đổi locale khi đang mở; `fold` đã kiểm); chưa gắn sổ vào AppShell, in thật và E2E chưa chạy T-U01-14 (Chromium): Ctrl+/ mở bảng đã mount, “chinh sua” tìm đúng mục, Escape đóng từ ô tìm kiếm. Chưa kiểm bản in. | T-U01-11, `ui/tests/shell/shortcutSheet.test.ts` |
| AC-U01-11 | REQ-U01-13 | TC-UNIT-SHELL-009, TC-UNIT-UI-004 | Đạt (vitest, mock IPC + `ShortcutRegistry` + `ShellStore`: `Ctrl+Z`×2/`Ctrl+Y`/`Ctrl+Shift+Z` → `dev_undo`/`dev_redo` ở edit/retouch/effects; `libraryUndo` ở library; no-op khi rỗng/export/không session; không chặn trong ô nhập; `hiddenEdits` đồng bộ theo `dev://params-changed`). Kiểm thử mount AppShell xác nhận cả ba phím tắt được xử lý và hai mục Hoàn tác/Làm lại trong menu Sửa được bật; Thư viện giữ no-op khi chưa có hàm UI. | T-U01-09, `ui/tests/shell/undo.test.ts`, `ui/tests/shell/appShell.test.ts`, PR #525 |
| AC-U01-12 | REQ-U01-14, -15 | TC-E2E-SHELL-005, TC-E2E-018, TC-UNIT-SHELL-014 | Một phần: TC-UNIT-SHELL-014 đạt (lọc/phân loại đường dẫn, chia lô, toast). Chưa mở ảnh vào develop session (chưa có command `dev_open_image`), Thư viện chưa có UI hiển thị thư mục; single-instance/drag-drop thật, ≤ 2 s và ≤ 1 s chưa chạy E2E T-U01-14: thêm ca argv instance thứ hai với tệp không hỗ trợ có tên Unicode; chưa chạy Windows. Kéo-thả Explorer và preview RAW còn chờ. | T-U01-12, `crates/literaw-app/tests/open_paths.rs`, `ui/tests/shell/openPaths.test.ts` |
| AC-U01-13 | REQ-U01-16 | TC-UNIT-SHELL-010, TC-E2E-SHELL-001 | TC-UNIT-SHELL-010 đạt (áp token; `settings_set` chưa có, E2E chưa chạy) | T-U01-02, `ui/tests/shell/theme.test.ts` |
| AC-U01-14 | REQ-U01-17 | TC-E2E-002, TC-PERF-I18N-001 | Một phần (jsdom): Ctrl+Alt+L đổi chuỗi thanh trên khi menu đang mở; bảng phím tắt, đo ≤ 200 ms, TC-E2E-002 chưa chạy | T-U01-06, `ui/tests/shell/topBar.test.ts` |
| AC-U01-15 | REQ-U01-18, -19 | TC-UNIT-SHELL-011, TC-E2E-012 | TC-UNIT-SHELL-011 đạt (jsdom, mock IPC/event, fake timers; `app_get_memory` đọc thật trên Linux, nhánh Windows chỉ type-check MSVC); T-U01-06 gắn `StatusBar` và `DegradedBanner` vào shell. Chromium giả lập IPC xác nhận GPU, zoom 100%, trạng thái AI và banner suy giảm có thể đóng. Máy mất GPU thật và luồng vàng của TC-E2E-012 còn chờ. | T-U01-10 (PR #225), `ui/tests/shell/statusBar.test.ts`, `ui/e2e/develop/open-edit.spec.ts` |
| AC-U01-16 | REQ-U01-20 | TC-UNIT-SHELL-012 | TC-UNIT-SHELL-012 đạt (jsdom, fake timers); host chưa mount trong `AppShell` | T-U01-08 (PR #218), `ui/tests/shell/hosts.test.ts` |
| AC-U01-17 | REQ-U01-21 | TC-UNIT-SHELL-013, TC-E2E-003 | TC-UNIT-SHELL-013 đạt cho thanh trên (help key đủ 4 trường vi/en, i18n:check 0 lỗi, lint require-help-key); TC-E2E-003 chưa chạy | T-U01-06, `ui/tests/shell/topBar.test.ts` |
| AC-U01-18 | REQ-U01-23, -26 | TC-PERF-SHELL-002, TC-PERF-SHELL-003 | Nightly Windows hết thời gian chờ CDP khi mở app trực tiếp, trước phiên WebDriver đầu tiên. Kiểm tra với tiến trình giả lập trên Linux xác nhận benchmark báo ngay mã thoát và đính kèm stderr. Chờ chạy lại trên Windows và đo first-interactive cùng cold launch trên Tier B. | `ui/e2e/shell/perf.spec.ts` |
| AC-U01-19 | REQ-U01-24 | TC-E2E-006, TC-E2E-SHELL-006, TC-UNIT-SHELL-015 | TC-UNIT-SHELL-015 đạt (state machine cờ phiên mở/đóng/thoát sạch/kill + từ chối đường dẫn trong `settings.json`; `RestoreSessionDialog` hiển thị basename qua `lib_get_summary`, bẫy focus, mở lại/bỏ qua); `dev_open_image` đã có từ T-U04-13. Hộp thoại và TC-E2E-SHELL-006 chờ nối `SessionFlagStore` vào luồng mở/đóng ảnh và thoát ứng dụng của T-U01-13. | T-U01-13, `crates/literaw-app/tests/session_flag.rs`, `ui/tests/shell/restore.test.ts` |
| AC-U01-20 | REQ-U01-25 | TC-INT-IPC-010, TC-E2E-SHELL-007 | TC-INT-IPC-010 đạt ở mức đơn vị/tích hợp (core `app_state` giữ session/jobs; UI `resyncAfterReload` khôi phục module, level, `sessionId` và params qua `app_get_state` + `dev_get_params`); reload webview thật (TC-E2E-SHELL-007) chưa chạy T-U01-14: TC-E2E-SHELL-007 chờ develop session thật qua IPC. | T-U01-13, `crates/literaw-app/src/ipc/version.rs`, `ui/tests/shell/restore.test.ts` |
| AC-U01-21 | REQ-U01-27 | TC-E2E-016, TC-INT-IPC-009 | Đạt TC-E2E-016 trên Chromium với HTTP(S)/WS bên ngoài bị chặn. Đã duyệt 5 tab, mở cài đặt, mở hộp thoại xuất lần đầu bằng Ctrl+E và trả focus bằng Esc. Tường lửa Windows và luồng vàng chưa được kiểm tra. | `ui/e2e/shell/shell.spec.ts` |
| AC-U01-22 | REQ-U01-10, -28, -29 | TC-UNIT-SHELL-016 (`applyOverrides`) | TC-UNIT-SHELL-016 đạt (vitest, mức registry). Bộ ghi phím thật (U09 `KeyCapture`) chưa có, mới kiểm `recordCombo`; menu chưa đọc bảng sau ghi đè | T-U01-CHG9-01, `ui/tests/shell/shortcutOverrides.test.ts` |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-SHELL-001…015, TC-E2E-SHELL-001…007, TC-PERF-SHELL-001…004.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Nền (T-U01-01): WebView2 + shell rỗng, RAM idle | (tham khảo) | Working set tổng (app + 6 `msedgewebview2`) sau 60 s idle: 354–361 MB (4 lần: cold 360,3 / 354,3; warm 360,1 / 361,5). Số liệu: `spikes/u01-baseline/idle_ram.result.json` | Máy dev Windows: Ryzen 9 9950X3D, 31,1 GB, Win 11 26300, WebView2 159.0.4402.72, `literaw-app` release (sha256 E4DD…3988), LibRaw `LIBRAW_NO_EXTERNAL=1`. Không phải Tier B, không phải `windows-latest`; driver GPU chưa ghi | Tham khảo |
| Khởi động cold / warm p95 | ≤ 3 s / ≤ 1,5 s | Proxy "cửa sổ có tiêu đề hiện": cold 37–72 ms, warm 29–35 ms (n=2 mỗi loại). **Chưa đo first-interactive/first-paint thật** — cần tín hiệu từ phía UI | Máy dev Windows (như trên); chưa có Tier B | Chưa đo đủ |
| Đổi module / chế độ p95 | ≤ 100 ms | 33,5–34,5 ms p95 cho 40 lượt chuyển module (2 requestAnimationFrame sau click); chưa đo đổi chế độ | Chromium/Linux | Một phần (TC-PERF-SHELL-001) |
| Đổi ngôn ngữ (shell) | ≤ 200 ms | | Tier B | |
| RAM idle toàn app | < 400 MB | | Tier B | |
| CPU idle | < 1 % | Nightly 2026-12-30/31 và 2027-01-01: mỗi đêm đúng 1/10 mẫu vượt (1,38 / 1,23 / 1,38 %, ở lần mở thứ 9 hoặc 10), 9 mẫu còn lại 0–0,77 %. Run đạt 52603012108: cao nhất 0,77 %. Chưa tìm được nguyên nhân; `idle.ps1` nay ghi CPU theo từng tiến trình (`cpuByProcess`). | CI `windows-latest`, mẫu 5 s sau 60 s | Chưa đạt ổn định (TC-PERF-SHELL-003) |
| Bundle shell gzip | ≤ 250 KB | 249.275 → 224.545 byte gzip, gồm locale nhúng. Tải trễ `ExportDialog`, `GuideDrawer` và `Grid`. T-U01-06 (gắn UI): 249.849 byte gzip sau khi thêm các mount tải trễ. Bảo trì nightly: 286.957 → 194.521 byte gzip (Linux, Node 22.22) nhờ tách `tooltip_long` sang chunk `import()` sau khởi động; PR workflow chạy cùng phép kiểm. | Linux, Node 22.24, `pnpm -C ui exec vite build --manifest` | Đạt TC-PERF-SHELL-004 |

Trên `origin/main` (`156cd050`), toàn bộ 249.275 byte gzip nằm trong chunk entry. Các nhóm mô-đun lớn nhất theo kích thước Rollup/Rolldown báo trước khi nén gồm locale (1.683 kB), Svelte runtime (200 kB), TanStack (71 kB), shell (61 kB), guide và library (36 kB mỗi nhóm), export (30 kB).

## 3. Golden/Ảnh
- Không áp dụng. Ảnh chụp màn hình 5 module × 3 chế độ × vi/en (Playwright) đính kèm: ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key `common.nav.*`, `common.shell.*`, `view.panel.*`, `view.status.*`, `edit.mode.hidden_edits`  - [ ] tooltip 4 trường mọi control shell  - [ ] guide anchor hợp lệ  - [ ] axe 0 serious/critical, `F6`, IME Telex/VNI

## 5. Hiến chương
- [ ] Điều 1.1, 1.4, 2, 3.1, 3.4, 5, 6.1, 11, 12.1, 13

## 6. Vấn đề tồn đọng & ngoại lệ
- T-U01-14: lỗi tràn tái hiện ở cỡ chữ 150% với nhãn tab kéo dài 40% bằng hàm pseudo của F05. Thanh trên tràn tới nhóm ngôn ngữ, nút cài đặt và trợ giúp. Giữ assertion và ảnh chụp ở `build/e2e-shell`. Sửa layout cần thay đổi mã sản phẩm ngoài phạm vi task.
- T-U01-14: job `e2e-shell` chạy bản release trên `windows-latest`. Mẫu ấm là thời gian đến click đầu được xác nhận qua CDP, gồm chi phí kết nối driver; bộ nhớ là working set của cây tiến trình ở mốc idle 60 s, CPU lấy mẫu thêm 5 s. Kết quả runner là dữ liệu CI, chưa có số đo Tier B, chưa duyệt ngoại lệ ngân sách.
- T-U01-14: log nightly cho thấy 26 phiên hết thời gian chờ ở `POST /session`. Job đặt `libraw.dll` cạnh EXE và truyền đường dẫn EdgeDriver đã tải cho Tauri. Artifact `shell-windows-*` chứa đầu ra driver và nhật ký app nếu app ghi được. Kiểm tra lỗi giả lập trên Linux xác nhận reporter giữ cả hai bản ghi. Chưa xác định được nguyên nhân khởi động Windows từ log cũ.
- T-U01-01: đã tìm ra nguyên nhân của các phiên hết thời gian chờ. Runner `windows-latest` chạy ở quyền quản trị (High integrity) và WebView2 158.0.4370.61 bỏ `--remote-debugging-port` khỏi dòng lệnh `msedgewebview2.exe`; app vẫn khởi động bình thường (run 52589236741). Ở Medium integrity cổng 9222 mở sau 5,2 s (run 52593969038), nên job chạy Playwright qua `tools/bench/shell/run-unelevated.ps1`.
- Q-U01-01…10 (spec §9).
- T-U01-CHG9-01, câu hỏi mở (REQ-U01-28): API không phân biệt được "phím mặc định mới" với ghi đè trùng phím sẵn có. Hiện tại: `applyOverrides` từ chối ghi đè trùng (AC-U01-22); chỉ hành động **đăng ký sau** mới mất phím trước ghi đè; chưa có thông báo cho người dùng.
- T-U01-CHG9-01: `actionId` trong `shortcuts.lightroom.json` (U09) lệch với `shortcuts.default.json` (U01), vd `batch.sync`/`edit.sync`, `library.flag_none`/`library.flag_clear`, `batch.auto_sync_toggle`/`batch.autosync.toggle` → mục lệch chưa có tác dụng; cần thống nhất ID (CHG).

- T-U01-06 (gắn UI): `FacePicker` chờ panel T-R01-11 hoặc T-R05-09. `AiSettings` chờ định danh adapter bền vững theo T-U09-14 và tồn đọng T-M02-12.
- T-U01-06 (gắn UI): `Histogram` thuộc T-U03-06. SPEC-U03 §8 ghi rõ hai lệnh core `dev_get_histogram` và `dev_get_pixel_info` chưa có task nhận; panel chờ nguồn dữ liệu phiên thật.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  UX Lead: ___
