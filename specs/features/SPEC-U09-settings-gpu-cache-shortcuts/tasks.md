---
id: TASKS-U09
spec: SPEC-U09
status: Active
---
# Tasks — SPEC-U09

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết trước và xanh (`cargo nextest`, `pnpm test`); `cargo fmt`, `clippy -D warnings`, ESLint, `svelte-check` sạch; key i18n vi + en cùng PR; mọi control có `ToolKey` 4 trường; command mới đăng ký ở `ipc/mod.rs` và `gen-contracts` diff sạch; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved.

Đồ thị: `01 → 02 → {03, 05, 08, 16}`; `03 → {04, 10}`; `04 → 06`; `05 → 07`; `{04, 07} → 14`; `08 → 09`; `{04, 09} → 15`; `{04, 10} → 11`; `{06, 11, 14, 15, 16} → 12 → 13`. Ngoài spec: T-U01-05 → 04 (T-U01-05 chờ 02); T-P11-14 → 07; {T-U02-06, T-U02-04} → 08; {T-U07-02, T-U07-05} → 13 (CHG-0053).

## T-U09-01 — Kiểu `Settings` v2 + sinh schema + migration v1 → v2
- **Refs:** REQ-U09-01, REQ-U09-02, AC-U09-01, `contracts/settings_types.rs`, `contracts/settings.schema.json`
- **Depends:** T-F04-04
- **Files:** `crates/literaw-core/src/settings/{mod.rs,types.rs,migrate.rs}`, `crates/literaw-core/src/lib.rs`, `crates/literaw-core/tests/settings_migrate.rs`, `crates/literaw-core/tests/fixtures/settings/*.json`, `tools/gen-contracts/**` (sinh schema)
- **Mô tả:** Fixture v1 từ REQ-U09-02; `.v1.bak`; bảng owner theo khối. Khối `ui` chỉ có `canvas_bg` + giữ nguyên trường lạ; `UiSettings` do T-U01-05 thêm.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-SET-001
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #380)

## T-U09-02 — `SettingsStore`: load lenient từng trường, ghi nguyên tử, `settings://changed{paths}`, `settings_reset`
- **Refs:** REQ-U09-01, REQ-U09-03, REQ-U09-05, AC-U09-01, AC-U09-02, `contracts/ipc-settings.md` §1
- **Depends:** T-U09-01, T-F06-01, T-F04-05
- **Files:** `crates/literaw-core/src/settings/store.rs`, `crates/literaw-app/src/ipc/{mod.rs,settings.rs}`, `crates/literaw-app/src/main.rs` (nạp store trước khi bật log), `ui/src/lib/ipc/bindings.ts` (sinh lại), `crates/literaw-core/tests/settings_store.rs`
- **Mô tả:** Fault injection kill 200 lần; log path trường, không giá trị đường dẫn; trường chỉ đọc bị từ chối; `schema_version` mới hơn → default trong bộ nhớ, không ghi đè tệp.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-SET-002, TC-INT-SET-001
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #403)

## T-U09-03 — UI khung: `SettingsPage` + registry mục + tìm kiếm không dấu + chunk lười + `Ctrl+,`
- **Refs:** REQ-U09-04, REQ-U09-06, REQ-U09-07, REQ-U09-26, AC-U09-03, AC-U09-04, AC-U09-05, AC-U09-20, `contracts/settings-sections.md`
- **Depends:** T-U09-02, T-U01-04, T-U01-06, T-U01-08, T-U01-11, T-F05-06
- **Files:** `ui/src/lib/settings/{SettingsPage.svelte,registry.ts,search.ts,store.svelte.ts}`, `ui/src/lib/shell/{AppShell,MenuBar,TopBar}.svelte`, `ui/src/App.svelte`, `ui/tests/settings/{registry,search,page}.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Đăng ký hành động `settings.open` có sẵn trong `shortcuts.default.json`; mục menu `common.menu.file.settings`; dùng lại `fold()` (`ui/src/lib/text/fold.ts`). Store nạp lúc khởi động và gọi `applyLocaleSetting`, `applyTooltipSettings` (đã merge). Mục không có component không hiện; `Esc` trả focus.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-SET-003, TC-UNIT-SET-004
- **DoD:**
  - [x] DoD chung; bundle chính không chứa mã trang Cài đặt (chỉ `store.svelte.ts`)
- **Trạng thái:** Done (PR #416)

## T-U09-04 — Mục Chung + Gợi ý & hướng dẫn (ngôn ngữ, giao diện, cỡ chữ, nền vùng ảnh, tooltip)
- **Refs:** REQ-U09-05, REQ-U09-08, REQ-U09-24, AC-U09-03, AC-U09-06
- **Depends:** T-U09-03, T-F05-13, T-U01-05
- **Files:** `ui/src/lib/settings/sections/{General.svelte,Hints.svelte}`, `ui/src/lib/shell/theme/tokens.css` (token nền canvas), `ui/src/lib/canvas/ImageCanvas.svelte` (đọc token), `ui/tests/settings/general.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Đổi chuỗi `common.settings.theme` (chưa nơi nào dùng) thành tool-leaf; nhãn lựa chọn ở `theme_option.*`, `canvas_bg_option.*`. Nút "Bật lại gợi ý" do U07 thêm khi có (không chặn task này).
- **Routing:** model=haiku · effort=medium · agent=implementer-ui
- **Test trước:** `general.test.ts` (đổi giá trị → `settings_set` + áp ngay); TC-E2E-SET-001, TC-E2E-SET-002 chạy ở T-U09-13
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #442)

## T-U09-05 — Core: `gpu_list_adapters` (wgpu, id ổn định, tier, blocklist, WARP)
- **Refs:** REQ-U09-09, AC-U09-07, `contracts/ipc-settings.md`
- **Depends:** T-U09-02, T-P11-06
- **Files:** `crates/literaw-gpu/src/{lib.rs,adapters.rs}`, `crates/literaw-gpu/tests/adapters.rs`, `crates/literaw-app/src/ipc/{mod.rs,gpu.rs}`, `ui/src/lib/ipc/bindings.ts` (sinh lại)
- **Mô tả:** Tier theo NFR-025/P11 (`GpuTier`); id `<vendor>:<device>:<n>`; adapter bị chặn có `blockedReason` key i18n; gộp cùng một card ở DX12 và Vulkan thành một dòng.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SET-002
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #425)

## T-U09-06 — Mục Hiệu năng (chất lượng preview, luồng, số ảnh mở) + gợi ý RAM/VRAM
- **Refs:** REQ-U09-14, AC-U09-11
- **Depends:** T-U09-04, T-P11-03
- **Files:** `ui/src/lib/settings/sections/Performance.svelte`, `ui/tests/settings/performance.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Thêm `common.settings.performance.{preview_quality,threads,max_sessions}` theo nội dung P11 định nghĩa (chưa có trong `locales/*.json`); gợi ý RAM/VRAM lấy từ `dev_memory_stats`/`app_get_info`.
- **Routing:** model=haiku · effort=low · agent=implementer-ui
- **Test trước:** `performance.test.ts` (kẹp khoảng, gọi `settings_set`)
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #447)

## T-U09-07 — Core: đổi GPU nóng — job `gpu.switch`, rollback, cờ `pending_switch`, AI theo pipeline
- **Refs:** REQ-U09-10, REQ-U09-11, REQ-U09-12, REQ-U09-13, AC-U09-08, AC-U09-09, AC-U09-10, `contracts/ipc-settings.md` §3
- **Depends:** T-U09-05, T-P11-14, T-M02-06, T-F04-06
- **Files:** `crates/literaw-app/src/{gpu_switch.rs,lib.rs,main.rs}`, `crates/literaw-app/src/ipc/{mod.rs,gpu.rs}`, `crates/literaw-app/tests/gpu_switch.rs`, `ui/src/lib/ipc/bindings.ts` (sinh lại)
- **Mô tả:** Timeout 5 s; bộ đếm `failed_starts` không cần crash ledger F06; ngừng nhận việc GPU mới khi đang đổi. Chưa đạt ≤ 5 s/ổn định trên ma trận GPU → dừng, mở CHG (plan §6), không tự đổi hành vi.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-SET-003, TC-INT-SET-004, TC-INT-SET-005
- **DoD:**
  - [ ] DoD chung; số đo TC-PERF-SET-001 vào verification
- **Trạng thái:** Partial (PR #597): job, rollback, khôi phục khi khởi động và `gpu_select` xong; còn render trên GPU mới (chờ T-P11-21) và số đo TC-PERF-SET-001 trên Windows hai GPU

## T-U09-08 — Core: `cache_stats`, `app_clear_cache` (job), giới hạn cache theo DEC-114
- **Refs:** REQ-U09-15, REQ-U09-16, REQ-U09-17, AC-U09-12, AC-U09-13
- **Depends:** T-U09-02, T-U02-04, T-U02-06, T-M02-10, T-F04-06
- **Files:** `crates/literaw-app/src/ipc/{mod.rs,storage.rs}`, `crates/literaw-app/tests/cache_stats.rs`, `ui/src/lib/ipc/bindings.ts` (sinh lại)
- **Mô tả:** Ước tính tức thì + quét nền; hash sidecar/preset/model trước-sau trong test. Dọn LRU vẫn là việc của chủ cache (U02, M02).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SET-007, TC-INT-SET-008
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #556)

## T-U09-09 — Core: `paths_move` (copy → verify → switch → delete, hủy, Unicode/ổ mạng)
- **Refs:** REQ-U09-18, AC-U09-14
- **Depends:** T-U09-08
- **Files:** `crates/literaw-app/src/storage/{mod.rs,move_dir.rs}`, `crates/literaw-app/src/lib.rs`, `crates/literaw-app/src/ipc/{mod.rs,storage.rs}`, `crates/literaw-app/tests/move_dir.rs`, `ui/src/lib/ipc/bindings.ts` (sinh lại)
- **Mô tả:** `cache`/`models`/`presets`; kiểm dung lượng × 1,1; đóng và checkpoint `index.db` (WAL) trước khi chép, băm toàn bộ tệp này; khóa ghi cache trong lúc chuyển; chỉ xóa đúng những tệp đã chép.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-SET-009
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #584)

## T-U09-10 — Phím tắt thuần: "Thay thế", đặt lại, nhập/xuất trên `ShortcutRegistry` U01
- **Refs:** REQ-U09-20, REQ-U09-21, REQ-U09-22, REQ-U09-23, AC-U09-16, AC-U09-17, AC-U09-18, `contracts/shortcuts.lightroom.json`
- **Depends:** T-U09-03, T-U01-CHG9-01
- **Files:** `ui/src/lib/settings/shortcuts/{overrides.ts,io.ts}`, `ui/tests/settings/shortcuts.test.ts`
- **Mô tả:** Dùng lại `applyOverrides`, `findConflicts`, `recordCombo`, `isReserved` đã merge, không viết lại luật xung đột. Ghi đè cho hành động có trong `shortcuts.default.json` nhưng module chưa đăng ký thì giữ trong cài đặt và áp lại khi hành động được đăng ký.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-SET-006, TC-UNIT-SET-007, TC-UNIT-SET-008
- **DoD:**
  - [x] DoD chung; mọi `actionId` của bộ `lightroom` có trong `shortcuts.default.json`
- **Trạng thái:** Done (PR #426)

## T-U09-11 — UI mục Phím tắt: danh sách + tìm, `KeyCapture` IME-safe, hộp xung đột, chọn bộ, đặt lại
- **Refs:** REQ-U09-20, REQ-U09-21, REQ-U09-22, REQ-U09-24, AC-U09-16, AC-U09-17, AC-U09-19
- **Depends:** T-U09-10, T-U09-04, T-U01-11
- **Files:** `ui/src/lib/settings/sections/Shortcuts.svelte`, `ui/src/lib/settings/shortcuts/KeyCapture.svelte`, `ui/src/lib/shell/{AppShell,MenuBar,ModuleTabs,LangToggle}.svelte`, `ui/src/lib/help/HelpTipBody.svelte`, `ui/tests/settings/keycapture.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Bảng tra, menu, tab module và tooltip đang đọc `DEFAULT_SHORTCUTS`; chuyển sang bảng hiệu lực của registry để phím đổi hiện ngay. Hành động mất phím mặc định vì ghi đè của người dùng có dòng ghi chú trong danh sách.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** `keycapture.test.ts` (IME, phím dành riêng, `Esc` hủy); TC-E2E-SET-005, TC-E2E-SET-006 chạy ở T-U09-13
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #452)

## T-U09-12 — Nội dung vi/en + tool-leaf 4 trường + anchor guide 11/12
- **Refs:** REQ-U09-24, AC-U09-19
- **Depends:** T-U09-06, T-U09-11, T-U09-14, T-U09-15, T-U09-16
- **Files:** `locales/vi.json`, `locales/en.json`, `docs/05-ux/user-guide/vi/11-phim-tat.md`, `docs/05-ux/user-guide/vi/12-cau-hoi-thuong-gap.md`
- **Mô tả:** Thêm anchor `#tuy-chinh-phim-tat`, `#bo-nho-dem` rồi trỏ key sang; rà văn phong vi, thuật ngữ en.
- **Routing:** model=haiku · effort=medium · agent=i18n-translator
- **Test trước:** `pnpm i18n:check` (anchor, 4 trường)
- **DoD:**
  - [x] `i18n:check` xanh
- **Trạng thái:** Done (PR #642)

## T-U09-13 — E2E + perf + a11y + verification + RTM
- **Refs:** AC-U09-01…20
- **Depends:** T-U09-12, T-U07-02, T-U07-05
- **Files:** `e2e/settings/{*.spec.ts,playwright.config.ts}`, `tools/bench/settings/**`, `specs/features/SPEC-U09-settings-gpu-cache-shortcuts/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Ma trận GPU (NVIDIA/AMD/Intel + máy 2 GPU), DX12 và Vulkan; đọc phím thật với Telex/VNI; Opus review.
- **Routing:** model=haiku · effort=medium · agent=test-writer + model=opus · effort=high · agent=reviewer
- **Test trước:** TC-E2E-019, TC-E2E-SET-001…007, TC-INT-SET-006, TC-PERF-SET-001…003, TC-E2E-013, TC-E2E-014, TC-E2E-016, TC-E2E-018, TC-E2E-021
- **DoD:**
  - [ ] Ma trận AC đủ bằng chứng; số đo vào verification
- **Trạng thái:** Partial (PR #675; có kiểm thử Chromium và hướng dẫn đo; chờ ma trận, hiệu năng và a11y Windows)

## T-U09-14 — UI chọn GPU (`GpuPicker`) + đăng ký mục AI có sẵn
- **Refs:** REQ-U09-09, REQ-U09-10, REQ-U09-11, REQ-U09-12, REQ-U09-13, AC-U09-07, AC-U09-09, AC-U09-10
- **Depends:** T-U09-04, T-U09-07, T-M02-12
- **Files:** `ui/src/lib/settings/sections/{GpuPicker.svelte,Ai.ts}`, `ui/tests/settings/gpuPicker.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Thay chuỗi `common.settings.gpu` (chưa nơi nào dùng) bằng nhóm `common.settings.gpu.*`; Vulkan chỉ hiện ở `advanced`, nhãn "thử nghiệm". Kết quả và nút kiểm tra GPU chỉ hiện khi U07 đã có `app_gpu_selftest`. Mục AI dùng `AiSettings.svelte`; M02 phải đổi `luidHash` sang id ổn định trước (CHG M02), chưa đổi thì đăng ký mục AI sau.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** `gpuPicker.test.ts` (adapter bị chặn, Vulkan theo chế độ, toast rollback); TC-E2E-SET-003 chạy ở T-U09-13
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #632)

## T-U09-15 — UI mục Bộ nhớ đệm & lưu trữ
- **Refs:** REQ-U09-15, REQ-U09-16, REQ-U09-17, REQ-U09-18, REQ-U09-19, AC-U09-12, AC-U09-14, AC-U09-15
- **Depends:** T-U09-04, T-U09-09
- **Files:** `ui/src/lib/settings/sections/Storage.svelte`, `ui/tests/settings/storage.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Thay chuỗi `common.settings.cache` (chưa nơi nào dùng) bằng nhóm `common.settings.cache.*`; thư mục log chỉ hiển thị; sidecar chỉ đọc; tùy chọn dự phòng chỉ hiện khi T-P13-13 xong; control `common.settings.history_persist` (P13).
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-SET-005; TC-E2E-SET-004 chạy ở T-U09-13
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #599)

## T-U09-16 — Core: nối cài đặt vào chỗ đang dùng hằng số
- **Refs:** REQ-U09-14, REQ-U09-16, REQ-F06-19, REQ-P13-20, AC-U09-11
- **Depends:** T-U09-02, T-P11-06, T-M02-11, T-P13-10
- **Files:** `crates/literaw-app/src/main.rs` (`compute_budget`, `resolve_logs_dir`), `crates/literaw-app/src/ipc/ai.rs` (`CACHE_MAX_BYTES`, `set_air_gapped`), `crates/literaw-app/src/session/open.rs` (`HISTORY_PERSIST_DEFAULT`), `crates/literaw-app/tests/settings_wiring.rs`
- **Mô tả:** `performance.*`, `cache.ai_max_mb`, `privacy.air_gapped`, `sidecar.history_persist` áp nóng theo `settings://changed`; `paths.logs_dir` chỉ đọc lúc khởi động. Giới hạn thumbnail do T-U02-CHG8-01 nối.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SET-006
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #421)
