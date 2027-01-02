---
id: TASKS-L04
spec: SPEC-L04
status: Active
---
# Tasks — SPEC-L04 (Context Profiles + trend pack)

**DoD chung** gồm test trước, fmt/clippy và kiểm tra UI khi có thay đổi tương ứng, sinh lại contract khi đổi IPC/locale, cập nhật verification và RTM theo kết quả thực tế. Hai task ghi hoãn được giữ để truy vết và nằm ngoài đồ thị v1.

```mermaid
flowchart LR
  T01[01] --> T02[02] --> T03[03] --> T04[04] --> T06[06] --> T12[12]
  T02 --> T08[08] --> T09[09] --> T10[10] --> T11[11]
```

## T-L04-01 — Dữ liệu 15 profile, goal/avoid và key vi/en
- **Refs:** REQ-L04-01, REQ-L04-02, REQ-L04-03, contracts/profiles-catalog.md, contracts/i18n-keys.md
- **Depends:** —
- **Files:** `resources/context/profiles.v1.json`, `locales/vi.json`, `locales/en.json`, `crates/literaw-io/tests/context_catalog.rs`
- **Mô tả:** Chuẩn hóa research theo danh mục, ghi ngoại lệ so với nguồn hiện hành, dùng anchor sổ tay đã có.
- **Routing:** model=human · effort=medium · agent=— (Trend Curator + Content)
- **Test trước:** TC-UNIT-CTX-001, snapshot nguồn và R06; 15 id không trùng; kiểm parity vi/en.
- **DoD:** Dữ liệu và snapshot cùng dùng mức 1/1/2; hộp lựa chọn dùng key hợp lệ.
- **Trạng thái:** Done (PR #705)

## T-L04-02 — Loader, kiểu, schema sinh, alias và dự phòng
- **Refs:** REQ-L04-01, REQ-L04-02, REQ-L04-10, REQ-L04-23, contracts/context_profile.schema.json, contracts/context_profile_types.rs
- **Depends:** T-L04-01, T-P02-02, T-R06-01
- **Files:** `crates/literaw-io/src/context/{mod,file}.rs`, `crates/literaw-io/tests/context_catalog.rs`, `tools/gen-contracts/`
- **Mô tả:** Deserialize/validate dữ liệu và giao trường retouch cho R06; dùng schema sinh từ kiểu Rust theo DEC-012.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-CTX-001, TC-UNIT-CTX-002, TC-UNIT-CTX-003, TC-UNIT-CTX-004; thiếu field, id đã gỡ, alias và version.
- **DoD:** Khớp schema/snapshot; nạp trong ngân sách §5; log chỉ mã trường/lý do.
- **Trạng thái:** Done (PR #716)

## T-L04-03 — IPC chọn ngữ cảnh P13 và phân hạng preset L01
- **Refs:** REQ-L04-04, REQ-L04-10, REQ-L04-12, REQ-L04-13, REQ-L04-15, REQ-L04-22, contracts/ipc-context.md
- **Depends:** T-L04-02, T-P13-08, T-P13-15, T-L01-06, T-L01-11, T-U07-04
- **Files:** `crates/literaw-app/src/context/{mod,commands,order}.rs`, `crates/literaw-app/src/session/{edit_session,open}.rs`, `crates/literaw-preset/src/library.rs`, `crates/literaw-app/src/ipc/`, `crates/literaw-app/build.rs`, `crates/literaw-app/capabilities/main.json`, `crates/literaw-app/tests/context_selection.rs`
- **Mô tả:** Ghi `meta.context_id` qua session/writer hoặc P13 cho ảnh đóng; resolve id chuẩn, mục đã cài và mặc định U07.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-CTX-001, TC-INT-CTX-005; reopen, xung đột với autosave, không có sidecar, ghi lô lỗi từng ảnh, không có pack và id preset đổi khi cài.
- **DoD:** Chọn giữ params/hash/History; IPC/bindings sinh và capability đăng ký.
- **Trạng thái:** Done (PR #734)

## T-L04-04 — Áp tone, preset và retouch opt-in trong một entry History
- **Refs:** REQ-L04-05, REQ-L04-06, REQ-L04-07, REQ-L04-08, REQ-L04-09, AC-L04-02, AC-L04-03, AC-L04-04
- **Depends:** T-L04-03, T-L01-05, T-P05-21, T-P11-19, T-P13-10, T-R01-10, T-R02-07, T-R03-09, T-R04-07, T-R06-05
- **Files:** `crates/literaw-app/src/context/{apply,commands}.rs`, `crates/literaw-app/src/session/{edit_session,open}.rs`, `crates/literaw-app/src/preset/plan.rs`, `crates/literaw-app/tests/context_apply.rs`, `crates/literaw-testkit/tests/context_golden.rs`
- **Mô tả:** Mired theo P05/L01, áp theo thứ tự trong plan, dùng đường dựng lớp R01–R04, tôn trọng level 0 và giới hạn R06.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-CTX-002, TC-INT-CTX-003, TC-GOLD-CTX-001; patch rỗng, lỗi trước commit, Undo, áp liên tiếp, WB hiệu dụng, pixel đã lưu khi đổi dữ liệu.
- **DoD:** Một entry nếu có đổi; bản thân thao tác chọn và đổi phiên bản danh mục giữ nguyên pixel đã chỉnh.
- **Trạng thái:** Done (PR #803)

## T-L04-05 — Profile tùy chỉnh (hoãn sau v1)
- **Refs:** REQ-L04-11, AC-L04-05
- **Depends:** T-L04-02
- **Files:** `crates/literaw-io/src/context/custom.rs`, `crates/literaw-app/src/context/custom_commands.rs`, `crates/literaw-io/tests/context_custom.rs` (dự kiến sau v1)
- **Mô tả:** Nhân bản/chỉnh và xuất/nhập profile tùy chỉnh sau v1.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-CTX-004, round-trip và tệp sai cấu trúc/vượt trần.
- **DoD:** Chờ chốt hợp đồng sau v1 trước khi triển khai.
- **Trạng thái:** Todo

## T-L04-06 — Selector, thẻ ngữ cảnh, dialog áp và huy hiệu preset
- **Refs:** REQ-L04-04, REQ-L04-05, REQ-L04-12, REQ-L04-13, REQ-L04-21, REQ-L04-22, AC-L04-06, AC-L04-11
- **Depends:** T-L04-04, T-F05-12, T-L01-12, T-U07-04
- **Files:** `ui/src/lib/context/{ContextSelector,ContextCard,ApplyContextDialog}.svelte`, `ui/src/lib/preset/{PresetBrowser,PresetCard}.svelte`, `ui/e2e/context/context.spec.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Hai opt-in mặc định tắt; lấy mặc định đã có từ U07; tooltip, huy hiệu bằng chữ, toast và bàn phím.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-CTX-001, TC-E2E-CTX-002; không có pack, avoid, thứ tự ổn định, pseudo-locale và focus.
- **DoD:** Axe sạch; +40 % không cắt chữ; dùng help key F05.
- **Trạng thái:** Done (PR #817)

## T-L04-07 — Gợi ý preset theo nội dung ảnh (hoãn sau v1)
- **Refs:** REQ-L04-14, AC-L04-07
- **Depends:** T-L04-06, T-M03-07
- **Files:** `crates/literaw-io/src/context/suggest.rs`, `crates/literaw-io/tests/context_suggest.rs`, `ui/src/lib/preset/SuggestStrip.svelte` (dự kiến sau v1)
- **Mô tả:** Sau v1 mới dùng đặc trưng ảnh và giải thích gợi ý; v1 dùng dữ liệu profile đã chọn.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-CTX-005, cùng đầu vào cho cùng gợi ý có lý do trung tính.
- **DoD:** Chờ chốt hợp đồng sau v1 trước khi triển khai.
- **Trạng thái:** Todo

## T-L04-08 — Chuyển research sang preset L01, đổi tên và ghi nguồn
- **Refs:** REQ-L04-16, REQ-L04-17, REQ-L04-20, contracts/trend-pack-manifest.md
- **Depends:** T-L04-02, T-L01-03, T-L01-07, T-L01-09
- **Files:** `tools/pack-build/`, `content/trend/presets/`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Dùng bảng L01 và schema P02; chuẩn hóa tag/id, kiểm nguồn, Curator tạo dữ liệu nội bộ chưa có research. Recipe đổi tông da opt-in qua R03.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (Trend Curator duyệt nội dung)
- **Test trước:** TC-UNIT-TRD-001, TC-UNIT-CTX-006; đối chiếu schema, mired −3, tên, license, min skin_protect theo context.
- **DoD:** Mọi ứng viên đem đo hợp lệ schema L01 và nguồn kiểm được. Mục chưa có tham số vẫn chờ, chưa vào pack.
- **Trạng thái:** Done (PR #744)

## T-L04-09 — Cổng máy và golden theo nhóm Monk
- **Refs:** REQ-L04-18, AC-L04-09, contracts/bap-lite-protocol.md
- **Depends:** T-L04-08, T-P11-19, T-M03-07, T-M04-06, T-R03-08, T-R03-09
- **Files:** `tools/trend-gate/`, `testdata/trend/{trd_set,gate_report}.json`, `crates/literaw-testkit/tests/trend_golden.rs`, `.github/workflows/nightly.yml`
- **Mô tả:** Dùng chính renderer, đo Lab D50/clip/bias, ghi bằng chứng cho bản ứng viên đã đo. Kiểm kiểu recipe thực sự được áp khi chọn nhóm.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Imaging duyệt)
- **Test trước:** TC-GOLD-TRD-001; hue ngoài dải, cặp có/không intentional_cast, dữ liệu thiếu, hai Amount và đối chiếu nhóm Monk.
- **DoD:** Báo cáo đủ hai Amount và golden có người duyệt; đạt ngân sách §5.
- **Trạng thái:** Partial (PR #804) — cổng máy chạy được và có test TC-GOLD-TRD-001 trên ảnh tổng hợp. Cả 40 ứng viên còn `pending`: thiếu TRD-SET (BLK-002), recipe chờ N15 (T-R03-13), halation chờ cờ `fx-light`. Chưa có golden người duyệt, chưa đo ngân sách §5

## T-L04-10 — BAP rút gọn cho ứng viên qua cổng máy
- **Refs:** REQ-L04-19, AC-L04-10, BLK-002
- **Depends:** T-L04-09
- **Files:** `testdata/trend/gate_report.json`, `docs/08-qa/` (biên bản BAP ẩn danh)
- **Mô tả:** Xác nhận model release và bố trí panel, trình bày mù và ghi đạt/trượt theo giao thức.
- **Routing:** model=human · effort=high · agent=— (UX research + Trend Curator)
- **Test trước:** TC-E2E-TRD-001, dùng rubric và fixture báo cáo thiếu điểm/trượt để kiểm cách tính.
- **DoD:** Ghi đủ điểm/lý do từng ứng viên; pack chỉ tiến tới phát hành khi đủ ≥ 30 đạt.
- **Trạng thái:** Todo

## T-L04-11 — Build, ký và xác minh pack L01
- **Refs:** REQ-L04-16, REQ-L04-17, REQ-L04-23, AC-L04-08
- **Depends:** T-L04-10, T-L01-11
- **Files:** `tools/pack-build/`, `resources/presets/trend-2026-1.literaw-pack`, `crates/literaw-preset/src/pack.rs`, `crates/literaw-preset/tests/trend_pack.rs`
- **Mô tả:** Dùng manifest và chữ ký nhà phát hành L01; cài/gỡ qua luồng hiện có; khóa riêng nằm ngoài repo.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (Release giữ khóa)
- **Test trước:** TC-UNIT-TRD-001; báo cáo cũ/thiếu BAP, thiếu preset hoặc chữ ký thì chặn phát hành; pack hợp lệ cài/gỡ nguyên tử.
- **DoD:** Xác minh chữ ký bằng khóa công khai đã nhúng, §4.4 có đủ bằng chứng và mỗi hồ sơ có 3–5 mục khuyến nghị hợp lệ.
- **Trạng thái:** Todo

## T-L04-12 — Sổ tay, usability và verification selector
- **Refs:** REQ-L04-21, REQ-L04-22, AC-L04-11, AC-L04-12
- **Depends:** T-L04-06
- **Files:** `docs/05-ux/user-guide/vi/09-preset-va-ngu-canh.md`, `docs/05-ux/user-guide/en/09-preset-va-ngu-canh.md`, `ui/e2e/context/context.spec.ts`, `specs/features/SPEC-L04-context-profiles-trend-pack/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Anchor `#ngu-canh`, `#preset`, `#goi-preset`; chạy luồng U07 → chọn preset → xuất; ghi bằng chứng thực tế của selector và trạng thái cổng pack.
- **Routing:** model=haiku · effort=medium · agent=i18n-translator (usability: UX research)
- **Test trước:** TC-E2E-CTX-003; luồng bỏ qua và ảnh có ngữ cảnh đã lưu.
- **DoD:** Ghi trung vị và so với NFR-055; báo cáo từng AC theo bằng chứng.
- **Trạng thái:** Todo
