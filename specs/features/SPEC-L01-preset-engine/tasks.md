---
id: TASKS-L01
spec: SPEC-L01
status: Draft
---
# Tasks — SPEC-L01 (Preset engine)

Routing SDD §7.2: toán Amount/parser an toàn = Sonnet high (Opus nếu fail 2 lần); CRUD/IPC/UI = Sonnet medium; test từ AC, fixture, i18n = Haiku; duyệt golden/thẩm mỹ = human. **DoD chung:** test "Test trước" viết trước và xanh; `cargo fmt`, `clippy -D warnings`, `pnpm check`; không `unwrap()` trong code sản phẩm; không chuỗi hardcode (vi trước, en cùng PR); cập nhật `tasks.md`, RTM, `verification.md`; không sửa spec Approved; benchmark trong ngân sách khi liên quan. **Chặn bởi:** T-P02-05 (`ParamStore`), T-P02-06 (catalog), T-P06-09 (`lerp_points`), T-P07-12 (`lerp_wheel`), T-P05-05 (mired, as-shot), T-P08-09 (thư viện LUT), T-P13-10 (History), T-P11-15 (`render_thumbnail`).

```mermaid
flowchart LR
  01-->02-->03-->04-->05
  02-->06
  03-->07
  04-->08
  05-->08
  06-->09
  08-->10
  08-->11
  09-->11
  11-->12
  06-->13
  12-->14
  13-->14
  10-->14
```

## T-L01-01 — Kiểu preset, schema sinh, lớp/nhóm lá (contracts → code) + CHG đề xuất P02
- **Refs:** REQ-L01-01, REQ-L01-03, contracts/preset_types.rs, contracts/preset.schema.json, contracts/amount-rules.md, spec §9 Q1
- **Depends:** T-P02-02
- **Files:** `crates/literaw-io/src/preset/{mod,file}.rs`, `crates/literaw-io/tests/preset_types.rs`, `tools/gen-contracts/`, `specs/changes/` (tệp CHG đề xuất mới cho P02 — chỉ tạo, không sửa spec P02)
- **Mô tả:** Kiểu `PresetFile`, `PresetGroup`, `PresetClass`, `AmountKind`, `WbOverlay`, `RetouchRecipe`, `Provenance`; sinh schema bằng schemars và so diff với contract; bảng lớp/nhóm lá tạm trong code + test "mọi lá đã phân lớp" chờ CHG đưa vào `x-literaw`; soạn CHG đề xuất (loại Amount mới, `x-literaw.preset/group`, `look.skin_protect_scope`).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PRESET-001 (round-trip Eq), TC-UNIT-PRESET-021 (mọi lá P02 có lớp + nhóm; path `never` bị từ chối khi lưu)
- **DoD:**
  - [ ] Code + test xanh; `gen-contracts` sạch
  - [ ] fmt, clippy -D warnings
  - [ ] CHG đề xuất đã mở, ghi trong verification §6
- **Trạng thái:** Todo

## T-L01-02 — Fixture PRESET-SET (40 hợp lệ + 60 hỏng) + test đỏ từ AC
- **Refs:** AC-L01-01, AC-L01-02, AC-L01-03, AC-L01-05, AC-L01-07, AC-L01-08
- **Depends:** T-L01-01
- **Files:** `crates/literaw-io/tests/fixtures/presets/`, `crates/literaw-io/tests/preset_*.rs`
- **Mô tả:** Sinh tất định bộ tệp (đủ nhóm, LUT, version cũ, trường lạ, WB tương đối/tuyệt đối) và bộ hỏng (JSON sai, sâu 64, 5 MiB, id sai, path `never`); viết test đỏ cho TC-UNIT-PRESET-003…006, 020…026.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** chính task này (test biên dịch, đỏ đúng lý do)
- **DoD:**
  - [ ] Fixture tất định (hash cố định trong manifest)
  - [ ] Test đỏ đúng lý do, không sửa code sản phẩm
- **Trạng thái:** Todo

## T-L01-03 — Parser + validate + migrate + giới hạn + fuzz `preset_parse`
- **Refs:** REQ-L01-02, REQ-L01-14, REQ-L01-15, AC-L01-01
- **Depends:** T-L01-02, T-P13-03
- **Files:** `crates/literaw-io/src/preset/{file,report}.rs`, `fuzz/fuzz_targets/preset_parse.rs`
- **Mô tả:** Đọc giới hạn byte/độ sâu/số lá trước khi parse đầy đủ; validate overlay theo schema P02 + lớp preset; migrate `params` bằng `migrate_params_vN`; chỉ-đọc khi bản mới hơn; kẹp + `LoadReport`; trường lạ vào `extra`; lỗi `E_PRESET_INVALID{reason, pointer}`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-PRESET-005, TC-UNIT-PRESET-006, TC-UNIT-PRESET-020 (bộ hỏng + fuzz 1 h nightly)
- **DoD:**
  - [ ] Test xanh; fuzz 1 h không crash/OOM
  - [ ] fmt, clippy -D warnings; không `unwrap()`
- **Trạng thái:** Todo

## T-L01-04 — Amount engine `resolve()` (lerp, mired, points, polar, scale, discrete, no_extrapolate) + WB tương đối
- **Refs:** REQ-L01-05, REQ-L01-06, REQ-L01-12, REQ-L01-13, REQ-L01-25, AC-L01-03, AC-L01-07, AC-L01-08
- **Depends:** T-L01-03, T-P06-09, T-P07-12, T-P05-05
- **Files:** `crates/literaw-io/src/preset/resolve.rs`, `crates/literaw-io/tests/preset_resolve.rs`, `crates/literaw-io/benches/preset_resolve.rs`
- **Mô tả:** Hàm thuần tất định theo `contracts/amount-rules.md`; gom cặp wheel; kẹp/làm tròn theo step; giải WB tương đối từ as-shot; bench P(t) ≤ 0,5 ms cho 200 path.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-PRESET-003, TC-UNIT-PRESET-004, TC-UNIT-PRESET-022 (proptest 10 000 ca), TC-UNIT-PRESET-025, TC-UNIT-PRESET-026, TC-PERF-PRESET-003 (phần criterion)
- **DoD:**
  - [ ] Proptest xanh; t = 0 ⇒ canonical bytes = A
  - [ ] Bench trong ngân sách; fmt, clippy
- **Trạng thái:** Todo

## T-L01-05 — `preset_apply` / `preset_set_amount` / `preset_amount_state` + gộp History 3 s + tái dựng A
- **Refs:** REQ-L01-04, REQ-L01-07, REQ-L01-08, REQ-L01-09, REQ-L01-22, AC-L01-04, AC-L01-05
- **Depends:** T-L01-04, T-P02-05, T-P13-10, T-F04-04
- **Files:** `crates/literaw-app/src/preset/commands.rs`, `crates/literaw-app/src/preset/plan.rs`, `src-tauri/src/commands.rs` (đăng ký), `ui/src/lib/bindings.ts` (sinh), tests
- **Mô tả:** `ApplyPlan` trong `EditSession`; nhóm chọn (opt-in mặc định tắt); một patch `source=preset`; `label_params`; gộp ≤ 3 s; quét History để biết "hoạt động"/"đã tách"; `ApplyReport` khi thiếu asset/path.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PRESET-001, TC-INT-PRESET-002, TC-UNIT-PRESET-023
- **DoD:**
  - [ ] Test xanh; contract TS sinh không lệch
  - [ ] fmt, clippy
- **Trạng thái:** Todo

## T-L01-06 — Thư viện: nguồn system/user/pack, index, tìm kiếm không dấu, thứ tự, yêu thích, xóa qua Thùng rác
- **Refs:** REQ-L01-17, REQ-L01-23, AC-L01-10
- **Depends:** T-L01-03
- **Files:** `crates/literaw-io/src/preset/library.rs`, `crates/literaw-app/src/preset/library_commands.rs`, tests, `crates/literaw-io/benches/preset_search.rs`
- **Mô tả:** Quét 3 thư mục ở luồng nền; index tên vi/en (NFC + bỏ dấu) + tag; `order.json` lưu thứ tự/yêu thích (ghi nguyên tử); xóa preset user qua crate `trash` (DEC-053); system/pack chỉ-đọc.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PRESET-004, TC-PERF-PRESET-001
- **DoD:**
  - [ ] Test xanh; tìm 2 000 preset ≤ 100 ms p95
  - [ ] fmt, clippy
- **Trạng thái:** Todo

## T-L01-07 — `skin_protect` → `look.skin_protect` + `presence.skin_protect` (+ `color_stack` sau CHG)
- **Refs:** REQ-L01-10, REQ-L01-11, AC-L01-06, spec §9 Q2
- **Depends:** T-L01-03, T-P08-07
- **Files:** `crates/literaw-io/src/preset/skin.rs`, tests
- **Mô tả:** Ánh xạ khi dựng B; cảnh báo pack khi P = 0 cho nhóm color/look; nhánh `color_stack` sau cờ `preset-skin-scope` chờ CHG P02/P08 (phần N13 do owner P08 làm qua CHG).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PRESET-024
- **DoD:**
  - [ ] Test xanh; cờ mặc định tắt tới khi CHG duyệt
  - [ ] fmt, clippy
- **Trạng thái:** Todo

## T-L01-08 — `preset_save` (snapshot nhóm, lọc never/metadata, ghi nguyên tử) + `preset_import_file`
- **Refs:** REQ-L01-16, REQ-L01-26, AC-L01-09
- **Depends:** T-L01-04, T-L01-05
- **Files:** `crates/literaw-app/src/preset/save.rs`, tests
- **Mô tả:** Ghi mọi lá yes/opt_in của nhóm chọn, `params_schema_version`, provenance `user`, JSON canonical; không path/EXIF/mask; temp + rename; phát sự kiện thư viện.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PRESET-003, TC-UNIT-PRESET-002 (snapshot canonical)
- **DoD:**
  - [ ] Test xanh (gồm kill giữa lúc ghi)
  - [ ] fmt, clippy
- **Trạng thái:** Todo

## T-L01-09 — Asset LUT trong preset (sha256, nhập P08, ghi lại `lut_id`, không tự nhúng LUT user)
- **Refs:** REQ-L01-20, REQ-L01-22, AC-L01-12
- **Depends:** T-L01-06, T-P08-09, T-P08-12
- **Files:** `crates/literaw-io/src/preset/assets.rs`, tests
- **Mô tả:** Kiểm sha256; gọi nhập LUT từ bytes của P08; ánh xạ id; khi export preset hỏi xác nhận nhúng LUT user.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PRESET-006, TC-GOLD-PRESET-002
- **DoD:**
  - [ ] Test xanh; golden duyệt bởi Imaging (PR riêng)
  - [ ] fmt, clippy
- **Trạng thái:** Todo

## T-L01-10 — Hover preview + thumbnail preset (slot overlay, level ≤ L3, job ưu tiên thấp, cache)
- **Refs:** REQ-L01-18, REQ-L01-19, AC-L01-11
- **Depends:** T-L01-05, T-P11-15
- **Files:** `crates/literaw-app/src/preset/preview.rs`, `crates/literaw-app/src/preset/thumb.rs`, tests, `e2e/perf/preset_hover.spec.ts`
- **Mô tả:** Params tạm không qua `ParamStore`; hủy latest-wins; protocol `literaw://preset-thumb`; cache LRU 64 MB; thumbnail mẫu khi chưa mở ảnh.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-PRESET-005, TC-PERF-PRESET-002
- **DoD:**
  - [ ] Test xanh; hover ≤ 150 ms p95 Tier B
  - [ ] fmt, clippy
- **Trạng thái:** Todo

## T-L01-11 — Pack `.literaw-pack`: zip an toàn, manifest sha256, ed25519, cài/gỡ nguyên tử + fuzz `pack_parse`
- **Refs:** REQ-L01-21, AC-L01-13
- **Depends:** T-L01-08, T-L01-06
- **Files:** `crates/literaw-io/src/preset/pack.rs`, `fuzz/fuzz_targets/pack_parse.rs`, `crates/literaw-app/src/preset/pack_commands.rs`, `deny.toml` (thêm crate `zip` sau `cargo deny check`)
- **Mô tả:** Giới hạn mục/bytes/tỉ lệ, chuẩn hóa đường dẫn, chặn symlink, xác minh từng tệp, chữ ký trên `pack.json`, thư mục tạm + rename, `job://prompt` khi không rõ nguồn.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-PRESET-007, TC-UNIT-PRESET-027 (20 pack độc + fuzz 1 h)
- **DoD:**
  - [ ] Test xanh; fuzz sạch; `cargo deny check` xanh
  - [ ] fmt, clippy
- **Trạng thái:** Todo

## T-L01-12 — UI: PresetBrowser, PresetCard (Amount, nhóm, đã tách, cảnh báo > 130 %), SavePresetDialog
- **Refs:** REQ-L01-09, REQ-L01-12, REQ-L01-27, AC-L01-05, AC-L01-07, AC-L01-14, IMP-UI-013
- **Depends:** T-L01-11, T-F05-12
- **Files:** `ui/src/lib/preset/*.svelte`, `ui/src/lib/preset/*.test.ts`, `e2e/preset/*.spec.ts`
- **Mô tả:** Svelte 5 runes; listbox bàn phím; Shift+mũi tên đổi Amount 5 %; GroupPicker với opt-in tắt mặc định; nhãn verified/unverified bằng chữ; thông báo `preset.card.detached`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-PRESET-001, TC-E2E-PRESET-002 (Vitest component + Playwright)
- **DoD:**
  - [ ] Test xanh; không chuỗi hardcode
  - [ ] Tooltip key đủ 4 trường; a11y axe sạch
- **Trạng thái:** Todo

## T-L01-13 — i18n vi/en + tooltip + guide `09-preset-va-ngu-canh`
- **Refs:** REQ-L01-23, REQ-L01-27, AC-L01-14, spec §6
- **Depends:** T-L01-06, T-F05-02
- **Files:** `locales/vi.json`, `locales/en.json`, `docs/05-ux/user-guide/vi/09-preset-va-ngu-canh.md`, `docs/05-ux/user-guide/en/09-preset-va-ngu-canh.md`
- **Mô tả:** Thêm key mới §6 (vi trước, en cùng PR), mục guide `#amount`, `#ap-mot-phan`, `#luu-preset`, `#goi-preset`; Opus review thuật ngữ.
- **Routing:** model=haiku · effort=low · agent=i18n-translator
- **Test trước:** TC-UNIT-PRESET-028 (`pnpm i18n:check`: parity, ≤ 80 ký tự, regex DEC-007)
- **DoD:**
  - [ ] i18n:check xanh
  - [ ] Review thuật ngữ (Opus) ghi trong PR
- **Trạng thái:** Todo

## T-L01-14 — Golden preset đủ chuỗi + E2E a11y/NVDA + perf kéo Amount + verification
- **Refs:** AC-L01-06, AC-L01-14, AC-L01-15, IMP-QA-003
- **Depends:** T-L01-12, T-L01-13, T-L01-10
- **Files:** `crates/literaw-golden/tests/preset.rs`, `testdata/golden/preset/manifest.json`, `e2e/perf/preset_amount.spec.ts`, `specs/features/SPEC-L01-preset-engine/verification.md`
- **Mô tả:** Golden R05_preset (Amount 50/100/150) trên G3/G7, skin_protect với SYN-LOOK; e2e kéo Amount Tier A/B/C; NVDA; điền verification + RTM.
- **Routing:** model=haiku · effort=medium · agent=test-writer (người duyệt golden: Imaging + Trend Curator)
- **Test trước:** TC-GOLD-PRESET-001, TC-E2E-PRESET-003, TC-PERF-PRESET-003
- **DoD:**
  - [ ] Golden duyệt (PR riêng), không regenerate để ép xanh
  - [ ] verification.md + RTM cập nhật
- **Trạng thái:** Todo
