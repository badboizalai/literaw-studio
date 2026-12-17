---
id: TASKS-L04
spec: SPEC-L04
status: Draft
---
# Tasks — SPEC-L04 (Context Profiles + trend pack)

Routing SDD §7.2: dữ liệu/IPC = Sonnet medium; luật gợi ý + cổng máy = Sonnet high; schema/snapshot/i18n = Haiku; nội dung profile, đổi tên, BAP = human (Trend Curator, UX research, Content). **DoD chung:** test "Test trước" xanh; fmt, clippy -D warnings, `pnpm check`; không `unwrap()`; không chuỗi hardcode; cập nhật `tasks.md`, RTM, `verification.md`. **Chặn bởi:** T-L01-11 (pack), T-L01-05 (áp preset), T-P13-10 (History), T-R01-10 (`ret_apply_auto`), T-R03-09; R06 `resolve` (task R06 tương ứng — đề xuất, chưa liên kết vì R06 đang viết).

```mermaid
flowchart LR
  01-->02-->03-->04
  02-->05
  03-->06
  05-->06
  04-->07
  02-->08
  08-->09-->10-->11
  06-->12
  07-->12
  11-->12
```

## T-L04-01 — Nội dung 15 profile (`profiles.v1.json`) + ngoại lệ BR + key vi/en mẫu
- **Refs:** REQ-L04-01, REQ-L04-02, REQ-L04-03, contracts/profiles-catalog.md, contracts/i18n-keys.md
- **Depends:** —
- **Files:** `resources/context/profiles.v1.json`, `locales/vi.json`, `locales/en.json` (khối `context.*`)
- **Mô tả:** Curator chuyển `context_profiles.json` sang schema v1, ghi `provenance.overrides`, viết goal/avoid/tooltip vi (en cùng PR).
- **Routing:** model=human · effort=medium · agent=— (Trend Curator + Content; Haiku hỗ trợ dịch en)
- **Test trước:** TC-UNIT-CTX-001 (snapshot)
- **DoD:**
  - [ ] Duyệt PO cho ngoại lệ (Q2, Q3)
- **Trạng thái:** Todo

## T-L04-02 — Kiểu + loader + validate + alias + kẹp/dự phòng
- **Refs:** REQ-L04-01, REQ-L04-02, REQ-L04-10, REQ-L04-23, contracts/context_profile.schema.json, contracts/context_profile_types.rs
- **Depends:** T-L04-01, T-P02-02
- **Files:** `crates/literaw-io/src/context/{mod,file}.rs`, `crates/literaw-io/tests/context_*.rs`, `tools/gen-contracts/`
- **Mô tả:** schemars sinh schema so với contract; alias; kẹp theo R06 §4 cho phần retouch, quy tắc L04 cho tone/presets; `ContextProvider` trait cho R06.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-CTX-001, TC-UNIT-CTX-002, TC-UNIT-CTX-003, TC-UNIT-CTX-004
- **DoD:**
  - [ ] Test xanh; nạp ≤ 10 ms; fmt, clippy
- **Trạng thái:** Todo

## T-L04-03 — IPC `ctx_set_for_images` + `meta.context_id` (CHG P13 đề xuất) + thứ tự preset
- **Refs:** REQ-L04-04, REQ-L04-12, REQ-L04-13, AC-L04-02, AC-L04-06
- **Depends:** T-L04-02, T-L01-06
- **Files:** `crates/literaw-app/src/context/commands.rs`, `crates/literaw-io/src/context/order.rs`, `specs/changes/` (CHG đề xuất P13 — chỉ tạo), tests
- **Mô tả:** Ghi ngữ cảnh không đổi params; sắp preset; huy hiệu; toast avoid.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-CTX-001
- **DoD:**
  - [ ] params bit-identical khi chọn ngữ cảnh; bindings sinh
- **Trạng thái:** Todo

## T-L04-04 — `ctx_apply` (tone delta + preset + retouch tự động, 1 entry History)
- **Refs:** REQ-L04-05, REQ-L04-06, REQ-L04-07, REQ-L04-08, REQ-L04-09, AC-L04-02, AC-L04-03
- **Depends:** T-L04-03, T-L01-05, T-P13-10, T-R01-10
- **Files:** `crates/literaw-app/src/context/apply.rs`, tests
- **Mô tả:** Patch compound; level 0 không retouch; corporate tắt `skin_tone` tự động; truyền tag `intentional_cast` cho R06.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-CTX-002, TC-INT-CTX-003
- **DoD:**
  - [ ] Undo một lần hoàn tác toàn bộ; test xanh
- **Trạng thái:** Todo

## T-L04-05 — Profile tùy chỉnh (nhân bản, chỉnh trong giới hạn, lưu/xuất/nhập)
- **Refs:** REQ-L04-11, AC-L04-05
- **Depends:** T-L04-02
- **Files:** `crates/literaw-io/src/context/custom.rs`, `crates/literaw-app/src/context/custom_commands.rs`, tests
- **Mô tả:** id `u_`, ghi nguyên tử, ≤ 64 KiB, kẹp trần tuyệt đối R05, Thùng rác khi xóa.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-CTX-004
- **DoD:**
  - [ ] Test xanh; fmt, clippy
- **Trạng thái:** Todo

## T-L04-06 — UI ContextSelector/Card/ApplyContextDialog/CustomProfileEditor + Onboarding
- **Refs:** REQ-L04-04, REQ-L04-05, REQ-L04-11, REQ-L04-21, REQ-L04-22, AC-L04-06, AC-L04-12
- **Depends:** T-L04-03, T-L04-05, T-F05-12
- **Files:** `ui/src/lib/context/*.svelte`, `ui/src/lib/context/*.test.ts`, `e2e/context/*.spec.ts`
- **Mô tả:** Svelte 5 runes; tooltip "chọn không đổi ảnh"; ô tích mặc định tắt; onboarding bỏ qua được.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-CTX-001, TC-E2E-CTX-002
- **DoD:**
  - [ ] axe sạch; pseudo-locale +40 % không cắt
- **Trạng thái:** Todo

## T-L04-07 — Gợi ý preset (luật, lý do, tất định) + SuggestStrip
- **Refs:** REQ-L04-14, REQ-L04-15, AC-L04-07
- **Depends:** T-L04-04, T-M03-05
- **Files:** `crates/literaw-io/src/context/suggest.rs`, `resources/context/suggest_rules.toml`, `ui/src/lib/preset/SuggestStrip.svelte`, tests
- **Mô tả:** Theo plan §2.3; không lưu đặc trưng; câu lý do duyệt Content.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-CTX-005, TC-INT-CTX-005
- **DoD:**
  - [ ] ≤ 50 ms; cùng ảnh ⇒ cùng gợi ý
- **Trạng thái:** Todo

## T-L04-08 — Chuyển research → preset L01 + đổi tên + provenance (`pack-build convert`)
- **Refs:** REQ-L04-16, REQ-L04-17, REQ-L04-20, contracts/trend-pack-manifest.md
- **Depends:** T-L04-02, T-L01-03
- **Files:** `tools/pack-build/`, `content/trend/presets/*.json`, `locales/vi.json`, `locales/en.json` (khối `preset.builtin.*`, `preset.tag.*`)
- **Mô tả:** 40 ứng viên; tag research → `tags`; WB tương đối; skin_tone recipe cho #5, #26, #27; Curator tạo tham số #32–#40.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (nội dung: Trend Curator)
- **Test trước:** TC-UNIT-TRD-001, TC-UNIT-CTX-006 (từ cấm)
- **DoD:**
  - [ ] 40 tệp hợp lệ schema L01; quét từ cấm 0 vi phạm
- **Trạng thái:** Todo

## T-L04-09 — Cổng máy `trend-gate` (TRD-SET, Δh/ΔL\*/Monk) + golden preset đạt
- **Refs:** REQ-L04-18, AC-L04-09, contracts/bap-lite-protocol.md
- **Depends:** T-L04-08, T-P11-15, T-R03-09
- **Files:** `tools/trend-gate/`, `testdata/trend/trd_set.json`, `testdata/trend/gate_report.json`, `crates/literaw-golden/tests/trend.rs`
- **Mô tả:** Render headless, đo SkinMetrics theo mặt, báo cáo theo nhóm Monk; CI chạy khi `content/trend/` đổi.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (người duyệt: Imaging)
- **Test trước:** TC-GOLD-TRD-001
- **DoD:**
  - [ ] ≤ 5 phút/preset CI; báo cáo snapshot
- **Trạng thái:** Todo

## T-L04-10 — BAP rút gọn cho ứng viên qua cổng máy
- **Refs:** REQ-L04-19, AC-L04-10, BLK-002
- **Depends:** T-L04-09
- **Files:** `testdata/trend/gate_report.json` (mục `bap`), `docs/08-qa/` (biên bản BAP — PR riêng do QA)
- **Mô tả:** Tuyển ≥ 10 người, chạy giao thức, ghi điểm ẩn danh, quyết định đạt/trượt.
- **Routing:** model=human · effort=high · agent=— (UX research + Trend Curator)
- **Test trước:** TC-E2E-TRD-001
- **DoD:**
  - [ ] ≥ 30 preset đạt; preset trượt có lý do
- **Trạng thái:** Todo

## T-L04-11 — Build + ký pack `trend-2026-1`, cài/gỡ qua L01
- **Refs:** REQ-L04-16, REQ-L04-17, REQ-L04-23, AC-L04-08
- **Depends:** T-L04-10, T-L01-11
- **Files:** `tools/pack-build/`, `resources/presets/trend-2026-1.literaw-pack`
- **Mô tả:** Chỉ preset pass/pass; ed25519; recommended trong profile chỉ trỏ preset đạt.
- **Routing:** model=haiku · effort=low · agent=test-writer
- **Test trước:** TC-UNIT-TRD-001
- **DoD:**
  - [ ] Pack cài/gỡ được (US-041); kiểm §4.4 xanh
- **Trạng thái:** Todo

## T-L04-12 — Guide + usability (NFR-055) + verification
- **Refs:** REQ-L04-21, REQ-L04-22, AC-L04-11, AC-L04-12
- **Depends:** T-L04-06, T-L04-07, T-L04-11
- **Files:** `docs/05-ux/user-guide/vi/09-preset-va-ngu-canh.md`, `docs/05-ux/user-guide/en/09-preset-va-ngu-canh.md`, `specs/features/SPEC-L04-context-profiles-trend-pack/verification.md`
- **Mô tả:** Mục `#ngu-canh`, `#ngu-canh-<id>`, `#trend-pack`, `#goi-y`, `#ngu-canh-tuy-chinh`; usability n ≥ 10; điền verification + RTM.
- **Routing:** model=haiku · effort=medium · agent=i18n-translator (usability: UX research)
- **Test trước:** TC-E2E-CTX-003
- **DoD:**
  - [ ] Trung vị ≤ 3 phút; verification ký
- **Trạng thái:** Todo
