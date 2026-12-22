---
id: PLAN-U01
spec: SPEC-U01
status: Approved
version: 0.3
---
# Kế hoạch kỹ thuật — SPEC-U01

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1.1 Offline-first | Đạt | Font/icon/script nhúng; không request mạng (REQ-U01-27, AC-U01-21). |
| 1.4 Không lộ đường dẫn | Đạt | Dialog khôi phục phiên chỉ hiển thị basename; store không log đường dẫn (F06 scrub). |
| 2 Không phá hủy | Đạt | Đổi chế độ không đổi tham số (REQ-U01-05); undo định tuyến tới P13. |
| 3.1 / 3.4 Hiệu năng, không treo UI | Đạt | Skeleton trước GPU; mọi việc nặng sau first-interactive; ngân sách §5 spec. |
| 5 i18n | Đạt | Mọi chuỗi qua key; lint `no-literal-ui-string`; pseudo-locale trong E2E. |
| 6.1 Tooltip | Đạt | `ToolKey` cho mọi control shell; `require-help-key`. |
| 11 A11y | Đạt | Landmark, `F6`, focus ring, IME-safe, reduced motion. |
| 12.1 Không crash | Đạt | `IpcError` → toast/dialog; banner suy giảm. |
| 13 SDD | Đạt | Contracts trước code (registry, schema, shortcuts). |

## 2. Thiết kế
### 2.1 Vị trí mã
```
ui/src/lib/shell/
  AppShell.svelte          # 6 vùng + landmark + skeleton
  TopBar.svelte  ModuleTabs.svelte  ModeSwitch.svelte  LangToggle.svelte  MenuBar.svelte
  SidePanel.svelte (resizable, collapsible)  Filmstrip slot  StatusBar.svelte  DegradedBanner.svelte
  registry/panels.ts       # PanelRegistry (thuần, test được)
  registry/shortcuts.ts    # ShortcutRegistry + dispatcher (IME-safe)
  registry/shortcuts.default.json  (copy từ contracts)
  stores/shell.svelte.ts   # $state: module, level, panels, hiddenEdits (derived)
  hosts/ToastHost.svelte  DialogHost.svelte  ShortcutSheet.svelte  RestoreSessionDialog.svelte
  theme/tokens.css  theme/apply.ts
ui/src/routes/{library,develop,retouch,effects,export}/+page.svelte  # component Svelte thường, AppShell mount lười + giữ trong bộ nhớ (keep-alive); KHÔNG SvelteKit router (ADR-003)
ui/src/App.svelte                     # gốc SPA Vite, render AppShell
crates/literaw-app/src/shell/{single_instance.rs, open_paths.rs, session_flag.rs, app_memory.rs}  # command/event đăng ký ở src/ipc/mod.rs
crates/literaw-core/src/settings/ui.rs   # UiSettings, cạnh Settings v2 của SPEC-U09 (Q-U01-09)
```

### 2.2 Điều hướng & giữ trạng thái
- SPA một trang; 5 module là component được mount lười (lần đầu) rồi **giữ trong DOM ẩn** (`hidden` + `inert`) để chuyển ≤ 100 ms và giữ vị trí cuộn (REQ-U01-03). Module chưa dùng tới không mount (giữ RAM).
- `shell` store (Svelte 5 runes) là nguồn sự thật UI: `module`, `level`, `panels{left,right,filmstrip}`, `fontScale`, `theme`; ghi `settings_set({ui: …})` debounce 500 ms; đọc lại từ `settings_get` lúc khởi động.

### 2.3 PanelRegistry & chế độ
```mermaid
flowchart LR
  REG["PanelRegistry.register(desc)"] --> SEL["visible(module, level) = filter(minLevel ≤ level).sort(order)"]
  PARAMS["dev://params-changed → dev_get_params (sparse)"] --> HID["hiddenEdits = desc.paramPaths ∩ nonDefaultPaths, desc ẩn"]
  SEL --> UI["SidePanel render"]
  HID --> DOT["ModeSwitch: chấm + số nhóm"]
```
- `UiLevel` có thứ tự `oneclick < basic < advanced`. Hàm `visible` thuần → unit test bảng (TC-UNIT-SHELL-002).
- `paramPaths` là tiền tố JSON Pointer theo `params.schema.json` P02 / manifest U03 (vd `/curve`, `/hsl`). `hiddenEdits` dựa trên danh sách path khác mặc định do core trả (sparse params của P02 — trường có mặt = khác mặc định), không tự so sánh số thực ở UI.
- Đếm control `oneclick` (REQ-U01-06) chạy trong test trên registry thật: `count = Σ desc.controls` theo luật `contracts/panel-registry.md` §3.

### 2.4 ShortcutRegistry
- Một listener `keydown` ở `window` (capture = false). Bỏ qua khi `event.isComposing`, `keyCode 229`, hoặc `document.activeElement` là `input/textarea/[contenteditable]` (trừ tổ hợp có Ctrl/Alt, `Esc`, `F1`). Chuẩn hóa phím bằng `event.code` cho phím chữ (không phụ thuộc layout) và `event.key` cho ký hiệu (`?`, `\`).
- Redo: `Ctrl+Y` và `Ctrl+Shift+Z`, menu/tooltip hiển thị phím đầu `Ctrl+Y` (DEC-041). Chuyển module: `Ctrl+Alt+1…5` (Q-U01-02; `Ctrl+0`/`Ctrl+1` là zoom của U04).
- Phạm vi: action `global` luôn xét; action module chỉ khi module hiện tại khớp. Xung đột kiểm bằng test tĩnh trên JSON + registry runtime (dev assert).
- Bảng phím tắt: render từ registry; tìm kiếm không dấu bằng chuẩn hóa NFD + bỏ dấu + `đ→d` (dùng chung hàm với guide U06/TC-UNIT-UI-005).

### 2.5 Single-instance & mở đường dẫn
- `tauri-plugin-single-instance` (Tauri, MIT/Apache, trong BOM #12 nhóm Tauri) → callback nhận `argv` → lọc đường dẫn tồn tại → emit `app://open-paths`. Lần chạy đầu: đọc `argv` trong `setup`.
- Kéo-thả: sự kiện `tauri://drag-drop` (Tauri v2) → `paths[]` → cùng handler `openPaths(paths)`: thư mục → `lib_open_path`; tệp → `lib_open_path` rồi `dev_open_image(imageId)`; không hỗ trợ → toast.

### 2.6 Khởi động
1. Rust `setup`: đọc `settings.json` (≤ 5 ms), tạo cửa sổ với màu nền theme (tránh nháy trắng), **không** khởi tạo wgpu/LibRaw đồng bộ.
2. Webview: nạp `vi.json` (hoặc locale đã lưu) + shell → skeleton → `performance.mark('first-interactive')` → gửi `app_log_frontend` span.
3. Sau first-interactive: `app_get_info` (khởi GPU nền), `app_get_state`, mở thư mục gần nhất (U02, ưu tiên thấp), kiểm cờ phiên (REQ-U01-24).

### 2.7 Cờ phiên (khôi phục)
- Core giữ `settings.ui.session = {clean_exit: bool, open_images: [imageId], module}`; `dev_open_image`/`dev_close_image` cập nhật (debounce 1 s); thoát sạch → `clean_exit=true`. Khởi động thấy `clean_exit=false` + `open_images` không rỗng → dialog. Basename lấy qua `lib_get_summary` (U02) — không lưu tên tệp trong settings (giảm PII).

### 2.8 Thanh trạng thái & bộ nhớ
- Bộ nhớ: command mới `app_get_memory` (`crates/literaw-app/src/shell/app_memory.rs`) → `{workingSetMb, webviewMb?}` (Rust: `GetProcessMemoryInfo` + tổng tiến trình con WebView2 qua Job Object/Toolhelp; Linux: `/proc`); UI poll 1 Hz **chỉ khi cửa sổ hiển thị** (Page Visibility); idle không poll nhanh hơn (REQ-U01-26).
- GPU: từ `app_get_info.gpu` + `dev://degraded`.

### 2.9 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| Router đa trang (unmount module khi rời) | Loại: mất vị trí cuộn, chuyển > 100 ms khi mount lại Develop. |
| Menu native Windows (Tauri menu) | Loại cho 1.0: khó tooltip/i18n tức thì, khác Linux dev; giữ menu HTML. |
| Mỗi panel tự xử lý chế độ | Loại: không đếm được ≤ 8 control, không có "chỉnh sửa ẩn" thống nhất. |

## 3. Contracts
- JSON Schema: `contracts/ui-state.schema.json` (sẽ được sinh từ Rust `UiSettings` theo DEC-012; file này là bản phác thảo để review).
- TS: `contracts/shell_types.ts`.
- Luật: `contracts/panel-registry.md`; dữ liệu: `contracts/shortcuts.default.json`.
- IPC (tauri-specta, F04): mới `lib_open_path` (U02, T-U02-04), `app_get_memory`, event `app://open-paths` — đăng ký ở `crates/literaw-app/src/ipc/mod.rs`, ghi `05_API_CONTRACTS` cùng PR (§15, Q-U01-10); dùng lại `settings_*`, `app_get_*`, `dev_undo/redo`.
- i18n keys: spec §6.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit (Vitest) | registry `visible()`, đếm ≤ 8, hiddenEdits, shortcuts conflict, IME guard, toast queue, theme apply, cheat-sheet search, undo routing | TC-UNIT-SHELL-001…013, TC-UNIT-UI-003, TC-UNIT-UI-004 |
| Integration | reload webview giữ session; capability allowlist | TC-INT-IPC-010, TC-INT-IPC-009 |
| E2E (Playwright + tauri-driver, Windows) | layout ma trận DPI/font/locale, module switch, drag-drop/argv, restore session, a11y axe, bàn phím, offline | TC-E2E-SHELL-001…007, TC-E2E-002, TC-E2E-003, TC-E2E-006, TC-E2E-009, TC-E2E-012, TC-E2E-013, TC-E2E-014, TC-E2E-016, TC-E2E-018, TC-E2E-021 |
| Perf | module switch, khởi động cold/warm, RAM/CPU idle, bundle size | TC-PERF-SHELL-001…004, TC-PERF-I18N-001 |
| Golden | Không áp dụng (không xử lý pixel) | — |

## 5. Rollout
- Không feature flag cho shell (nền tảng). Panel của module chưa xong đăng ký với `disabledReasonKey: common.shell.coming_soon` (chuỗi thường) để không có control "chết" không tooltip.
- `settings.ui` là khối mới trong `settings.json` (`schema_version` không đổi: trường thêm có default; settings loader bỏ qua trường lạ — 06 §7).
- Tương thích ngược: không có dữ liệu cũ.

## 6. Rủi ro & spike
- Spike nhỏ (≤ 0,5 ngày, trong T-U01-01): đo RAM WebView2 trống + shell Svelte trên Windows Tier B, để biết còn bao nhiêu cho NFR-015 trước khi viết tiếp.
- Rủi ro bộ gõ tiếng Việt: kiểm `isComposing` trên Unikey/EVKey/Windows IME ở T-U01-05; nếu bộ gõ không phát composition, fallback: chặn phím một-phím khi focus trong ô nhập (đã có).
- Rủi ro Tauri v2 drag-drop đường dẫn UNC/dài: thêm case vào TC-E2E-018.
