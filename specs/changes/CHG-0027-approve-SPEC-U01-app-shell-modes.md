---
id: CHG-0027
title: Duyệt SPEC-U01-app-shell-modes (đóng câu hỏi mở Q-U01-01..10, đồng bộ hợp đồng, Draft→Approved)
spec: SPEC-U01-app-shell-modes
status: Approved
owner: Tech Lead
---
# CHG-0027 — Duyệt SPEC-U01-app-shell-modes (Gate S1/S2)

> Thực hiện theo ủy quyền duyệt của chủ dự án (tiền lệ `8dd2b61` / `CHG-0001`). Toàn bộ câu hỏi mở `Q-U01-01`…`Q-U01-10` trong `specs/features/SPEC-U01-app-shell-modes/spec.md` được đóng, đối chiếu với mã đã merge (`crates/literaw-app/src/ipc/`, `ui/src/`, `locales/`) và các spec đã `Approved` (`SPEC-F04`, `SPEC-F05`, `SPEC-P02`, `SPEC-P11`, `SPEC-P13`, `SPEC-U02`, `SPEC-U03`), rồi chuyển `SPEC-U01` sang `Approved` (`spec.md` v0.3, `plan.md` v0.3, `tasks.md` `Active`). Không sửa spec `Approved` nào, không sửa `specs/README.md` hay `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md` (để đợt đồng bộ sau).

## 1. Quyết định đóng câu hỏi mở

| Câu hỏi | Quyết định | Căn cứ & tác động |
|---|---|---|
| **Q-U01-01** (phím Redo) | Hỗ trợ **cả hai** `Ctrl+Y` và `Ctrl+Shift+Z`; menu/tooltip hiển thị `Ctrl+Y` (phím đầu trong `keys`). | Đã chốt bởi `DEC-041`; REQ-U01-13, `shortcuts.default.json` sửa theo. |
| **Q-U01-02** (phím chuyển module) | Bộ mặc định `literaw`: **`Ctrl+Alt+1…5`** (Thư viện, Chỉnh sửa, Retouch, Hiệu ứng, Xuất), `allowInTextInput`. **Không** dùng `Ctrl+1…5`; `G`/`D` chỉ trong bộ `lightroom` (U09). Bỏ cờ `proposed`. | `Ctrl+0`/`Ctrl+1` là zoom (SPEC-P11 §6 Approved, REQ-U04-04) → xung đột global↔module theo REQ-U01-10; phím một-chữ global dễ kích hoạt nhầm. |
| **Q-U01-03** (luật đếm ≤ 8 control) | Đếm **panel trái + phải** của module Chỉnh sửa; danh sách preset = 1; Tự động, Mức độ, Retouch nhanh, Ngữ cảnh **tính**; Trước/Sau, zoom, tab module, chọn chế độ, Hoàn tác/Làm lại **không tính**. | Theo `panel-registry.md` §3 (chặt hơn "chỉ panel phải" vì `preset.browser` ở panel trái); REQ-U01-06 sửa theo; ước tính hiện tại 6. |
| **Q-U01-04** (ngân sách khởi động) | Cổng chấp nhận giữ **NFR-009** (≤ 3 s cold, ≤ 1,5 s warm, p95 Tier B); PERF-08 (< 2,5 s cold) ghi là **mục tiêu nội bộ** ở §5, không làm fail AC-U01-18. | NFR-009 là yêu cầu SRS; đồng bộ PERF-08 vẫn chờ PO — nếu PO chọn 2,5 s ⇒ CHG. |
| **Q-U01-05** (giá trị `ui_level`) | `settings.ui.level` ∈ `oneclick \| basic \| advanced`, mặc định `basic`. | Khớp key `edit.mode.*` (locales đã merge), SPEC-U07 REQ-U07-12, SPEC-U09 `settings.schema.json` (`ui` `x-owner: SPEC-U01`). |
| **Q-U01-06** (phím `C`) | Cho phép `C` = So sánh (phạm vi `library`) và Clone (phạm vi `retouch`). | Khác phạm vi module, hợp lệ theo REQ-U01-10; 01_UX §6. |
| **Q-U01-07** (key placeholder) | T-F05-05 đã đổi thành `common.shell.placeholder.label`; **T-U01-02** thay `ui/src/App.svelte`, xóa key (vi/en), sinh lại `keys.gen.ts`, thay `ui/tests/app.test.ts`. | Files của T-U01-02 bổ sung tương ứng. |
| **Q-U01-08** (150 % chữ ở 1366×768) | Chấp nhận REQ-U01-02 như viết: panel cuộn dọc, không cắt chữ/chồng control, vùng làm việc ≥ 480 px. | Kiểm bằng ma trận AC-U01-02 (T-U01-14). |
| **Q-U01-09** (nơi lưu cờ phiên) | Core ghi `settings.ui.session = {clean_exit, open_images: [imageId] ≤ 3, module}` qua `SettingsStore` (U09, ghi nguyên tử); **không** lưu tên tệp/đường dẫn. `UiSettings` ở `crates/literaw-core/src/settings/ui.rs`. | Theo plan §2.7; vị trí cạnh `Settings` v2 của SPEC-U09 (`crates/literaw-core/src/settings/`), thay cho `literaw-io` ghi sai trong tasks. |
| **Q-U01-10** (contract IPC mới) | `lib_open_path` do SPEC-U02 (T-U02-04) hiện thực; `app_get_memory` (T-U01-10) và event `app://open-paths` (T-U01-12, ≤ 16 KB/event, chia lô) đăng ký ở `crates/literaw-app/src/ipc/mod.rs`, sinh lại `bindings.ts`, cập nhật `05_API_CONTRACTS` trong cùng PR (§15). | Theo thủ tục contract §15; Files của T-U01-10/12 bổ sung tương ứng. |

## 2. Đồng bộ với mã đã merge & spec Approved

- **Degraded banner:** `common.shell.degraded.*` phủ đủ `DegradeReason` đã merge (`gpu_lost, cpu_fallback, low_memory, gpu_switch, lut_missing, ai_unavailable` — `crates/literaw-app/src/ipc/events.rs`) + `no_gpu` (từ `app_get_info`).
- **toolKey:** `edit.auto` trỏ `edit.basic.auto` (key có trong locales) thay vì `edit.mode.oneclick`.
- **`paramPaths`:** là tiền tố JSON Pointer theo `params.schema.json` P02 (vd `/curve`, `/hsl`); AC-U01-06 dùng `/curve/rgb`, `/hsl/red/s`; chú thích `shell_types.ts` sửa theo.
- **`PanelDescriptor.maxLevel`:** thêm vào `shell_types.ts` (panel `edit.oneclick`), trước chỉ ghi "bổ sung khi hiện thực". Panel id khớp `panel-manifest.develop.json` (SPEC-U03).
- **Không SvelteKit router (ADR-003):** `ui/src/routes/<module>/+page.svelte` (đường dẫn dùng chung với SPEC-U02 Approved) là component thường do `AppShell` mount keep-alive; T-U01-02 sửa `ui/src/app.html` → `ui/index.html` + `ui/src/App.svelte`; T-U01-06 bỏ `+layout.svelte`.
- **Vị trí Rust:** `app_memory.rs` ở `crates/literaw-app/src/shell/` (crate chưa có `commands/`; IPC đăng ký ở `src/ipc/mod.rs`).
- **`batch.autosync.toggle`** (`Ctrl+Alt+Shift+S`) bỏ cờ `proposed`, khớp SPEC-U08. `shortcuts.default.json` lên `0.2.0`.
- `panel-registry.md` trạng thái → Approved; TC-UNIT-SHELL-016 bỏ nhãn "đề xuất" (đã có ở `docs/08-qa/02_UNIT_TEST_PLAN.md`).

## 3. tasks.md

- `Depends` đổi từ tên spec sang task id có thật: T-F00-03, T-F04-04/06/10, T-F05-06/12, T-P02-05/15, T-P13-08/11, T-U02-04, T-U09-02.
- T-U01-13 phụ thuộc **T-U01-08** (DialogHost) thay vì T-U01-11 (bảng phím tắt — nhầm); đồ thị sửa `{02, 08} → 13`.
- T-U01-15 chỉ còn review UX bản hiện thực (ghi verification §7); không sửa contract — thay đổi ⇒ CHG mới.
- T-U01-CHG9-01: `Depends` T-U01-04; Files trong `ui/src/lib/shell/registry/` (không sửa contract Approved); agent `implementer-ui` (không tồn tại `implementer-ts`); thêm DoD.
- Mọi task giữ `Trạng thái: Todo`, có Routing (model/effort/agent) và mục Test trước.

## 4. Rủi ro còn lại
- `Ctrl+Alt+<số>` trùng AltGr trên một số bố cục bàn phím châu Âu (AltGr = Ctrl+Alt) — chấp nhận vì người dùng mục tiêu dùng bố cục US/VN; người dùng đổi được qua U09.
- PERF-08 vs NFR-009 vẫn chờ PO.
- SPEC-U04/U09 còn Draft: quyết định phím zoom (`Ctrl+0/1`) và nơi đặt `settings/` dựa trên bản Draft của chúng + SPEC-P11 Approved.
