---
id: TASKS-R03
spec: SPEC-R03
status: Active
approval_status: Approved
---
# Tasks — SPEC-R03 (Đều màu da, khử đỏ, tông da)

Routing SDD §7.2: toán màu/WGSL = Sonnet high (Opus nếu fail 2 lần); IPC/sidecar/UI = Sonnet medium; fixture/test từ AC, i18n = Haiku; BAP, duyệt golden và duyệt nội dung = human. **DoD chung:** như SPEC-R01 tasks (test trước, fmt/clippy, không `unwrap()`, CPU tham chiếu, không log thống kê màu da, không ảnh chưa release, cập nhật RTM/verification). Phụ thuộc ngoài R03 ghi ở từng task.

## T-R03-01 — Kiểu lớp, schema, bảng preset, mặc định level/ngữ cảnh
- **Refs:** REQ-R03-06, REQ-R03-13, REQ-R03-21, contracts/skin_tone_types.rs, contracts/skin_tone.schema.json, contracts/tone-presets.md
- **Depends:** T-R01-01, T-P02-02, T-P13-01
- **Files:** `crates/literaw-retouch/src/{lib.rs,tone/}`, `crates/literaw-retouch/tests/tone_params.rs`, `crates/literaw-io/tests/sidecar_migrate.rs`, `tools/gen-contracts/`, `contracts/skin_tone.schema.json` (sinh)
- **Mô tả:** Kiểu `SkinEvenParams`, `SkinRednessParams`, `SkinToneParams`, `TonePreset`, `ApplyTo`, `PresetDef`, `ToneCaps`; bảng v1 có `impl_version`; mặc định level/ngữ cảnh theo spec §6.1. Dùng phong bì P02/P13 và migration số hiện có; dữ liệu R03 legacy thiếu liên kết hoặc params vẫn round-trip.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-071 (round-trip snapshot/sidecar, trường bắt buộc và 0–100, schema sinh khớp, lớp legacy giữ nguyên, mặc định `keep`)
- **DoD:**
  - [x] Code + test xanh; gen-contracts sạch
  - [x] fmt, clippy -D warnings
- **Trạng thái:** Done (PR #535)

## T-R03-02 — Fixture SYN-TONE (4 nhóm Monk) + test từ AC
- **Refs:** AC-R03-02, AC-R03-03, AC-R03-04, AC-R03-05, AC-R03-06, plan §4
- **Depends:** T-R03-01
- **Files:** `crates/literaw-testkit/src/` (fixture tổng hợp), `crates/literaw-retouch/tests/tone_*.rs`
- **Mô tả:** Sinh tất định SYN-TONE với bốn mức L* 75/62/48/32, loang a/b, mảng đỏ, mạch mảnh, lệch vùng và mặt–cổ ΔE 7. Dùng fixture này để viết test toán đỏ trước.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-UNIT-SKIN-070, TC-UNIT-SKIN-072, TC-UNIT-SKIN-073, TC-UNIT-SKIN-074, TC-UNIT-SKIN-075 (identity, giữ ửng, giảm đỏ, preset, trần)
- **DoD:**
  - [x] Fixture tất định (hash cố định)
  - [x] Test biên dịch, đỏ đúng lý do
- **Trạng thái:** Done (PR #560)

## T-R03-03 — Preset LCh, trần và Amount hiệu lực (CPU)
- **Refs:** REQ-R03-06, REQ-R03-07, REQ-R03-08, REQ-R03-10, AC-R03-05, AC-R03-06, Q1, Q8
- **Depends:** T-R03-02, T-P04-05, T-P04-06
- **Files:** `crates/literaw-retouch/src/tone/{preset,caps}.rs`, `crates/literaw-retouch/tests/tone_*.rs`, `docs/08-qa/reports/tone-presets-r03.md`
- **Mô tả:** Ứng viên `apply_tone_lch`, làm dịu highlight và sàn C; đo lại Δh_ab, chroma và ΔL* theo hợp đồng. Đo bảng v1 trên 30 mặt G3 + SYN-TONE; báo cáo trước phát hành, giữ số đã khóa trừ khi có CHG.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-074, TC-UNIT-SKIN-075
- **DoD:**
  - [ ] Công thức ứng viên ± 1e-5; trần Lab đạt mọi Amount (proptest)
  - [ ] Có báo cáo số đo của Imaging và Trend Curator
- **Trạng thái:** In Progress (PR #566) — CPU và SYN-TONE đã kiểm; chờ bộ G3 có quyền sử dụng (BLK-002) và xác nhận Imaging/Trend Curator.

## T-R03-04 — Áp `skin_tone` với `protect_weight`, `apply_to`, ΔE mặt–cổ
- **Refs:** REQ-R03-01, REQ-R03-09, REQ-R03-20, AC-R03-01, AC-R03-03
- **Depends:** T-R03-03, T-R01-02, T-P08-05, T-M04-06
- **Files:** `crates/literaw-retouch/src/tone/apply.rs`, `crates/literaw-retouch/tests/tone_apply.rs`
- **Mô tả:** Gọi `protect_weight(x_working, Some(alpha))` một lần, giữ identity khi hiệu chỉnh 0; hạ Amount khi preset làm tăng ΔE00 mặt–cổ > +0,5. Người dùng có thể chọn mặt; mask thân toàn cục chỉ áp trong ảnh một mặt, fallback theo spec.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-070 (kể cả alpha bán trong và opacity 0), TC-GOLD-SKIN-071 (preset và trần ΔE mặt–cổ)
- **DoD:**
  - [x] Test xanh; dùng `protect_weight` của P08, không định nghĩa lại
- **Trạng thái:** Done (PR #581)

## T-R03-05 — Thống kê màu da theo mặt + `skin_even` (CPU)
- **Refs:** REQ-R03-02, REQ-R03-03, REQ-R03-04, REQ-R03-11, REQ-R03-18, AC-R03-02, AC-R03-03
- **Depends:** T-R03-02, T-R01-02, T-M03-03, T-M04-06, T-P08-05
- **Files:** `crates/literaw-retouch/src/tone/{stats,even}.rs`, `crates/literaw-retouch/tests/tone_even.rs`
- **Mô tả:** Tính `SkinColorStats` trên ROI giảm mẫu bằng vùng landmark đã có; NG 0,02/0,08·W_f, giữ ửng. Dùng plane `Neck` theo mặt làm chuẩn `body_match` trên thân với suy giảm và kẹp ΔL ±0,04.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-072, TC-GOLD-SKIN-070, TC-GOLD-SKIN-071
- **DoD:**
  - [x] L không đổi (≤ 1e-6) ngoài `body_match`; giảm chênh vùng ≥ 30 % ở 70
- **Trạng thái:** Done (PR #592) — CPU theo [CHG-0084](../../changes/CHG-0084-r03-body-match-target/proposal.md); AC-R03-03 chưa đạt, chờ `IMP-COL-008` và G3.

## T-R03-06 — `skin_redness` (CPU)
- **Refs:** REQ-R03-05, REQ-R03-12, AC-R03-04, CHG-0088
- **Depends:** T-R03-05
- **Files:** `crates/literaw-retouch/src/tone/redness.rs`, `crates/literaw-retouch/tests/tone_redness.rs`
- **Mô tả:** Nền loại điểm đỏ (ν), chi tiết là cặp đỏ hơn giữa 0,004·W_f và 0,001·W_f, đỏ dư, cổng hue và `keep_flush`. Giữ nguyên nếu a ≤ a_b; khi giảm, kẹp ở a_b và giữ độ chói (CHG-0088).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-073, TC-GOLD-SKIN-072
- **DoD:**
  - [x] Giảm 50–90 % ở 100; ΔL* ≤ 0,5; ω = 0 hoặc a ≤ a_b thì bit-identical
- **Trạng thái:** Done (PR #605) — CPU theo [CHG-0088](../../changes/CHG-0088-r03-thin-vessel-redness/proposal.md); phần mạch mảnh của AC-R03-04 chưa đạt ở nhóm L* 32 (37,8 %, mục tiêu ≥ 50 %), chờ `IMP-COL-008` và G3.

## T-R03-07 — Kernel WGSL (even, redness, tone) + parity CPU
- **Refs:** REQ-R03-18, REQ-R03-19, AC-R03-12
- **Depends:** T-R03-04, T-R03-05, T-R03-06
- **Files:** `crates/literaw-gpu/shaders/retouch/{even,redness,tone}.wgsl`, `crates/literaw-gpu/src/nodes/retouch_tone.rs`, `crates/literaw-gpu/tests/tone_parity.rs`
- **Mô tả:** Kernel f32 chạy theo thứ tự lớp, dùng shader trọng số P08 và thống kê đã chuẩn hóa. Đối chiếu WGSL/Rust và layout buffer theo mỗi pass; gộp pass hoãn sau v1.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-SKIN-072 (GPU vs CPU p99 ≤ 0,05; bỏ qua hiệu chỉnh 0)
- **DoD:**
  - [ ] Parity đạt trên Tier A/B/C (WARP cho CI)
- **Trạng thái:** Done (PR #616)

## T-R03-08 — Tích hợp N15: thứ tự lớp, cache thống kê, tile export, SkinMetrics
- **Refs:** REQ-R03-15, REQ-R03-18, REQ-R03-20, AC-R03-09, AC-R03-12, AC-R03-13
- **Depends:** T-R03-07, T-R01-03, T-R01-09, T-M04-09, T-P07-13
- **Files:** `crates/literaw-core/src/nodes/retouch/{mod,tone}.rs`, `crates/literaw-core/tests/retouch_tone_node.rs`, `crates/literaw-testkit/tests/retouch_tone_metrics.rs`
- **Mô tả:** N15 nhận N14 và A04, giữ thứ tự DEC-074. Cache theo đầu vào lớp/mask/ROI; preview và tile dùng chung thống kê. Tính SkinMetrics Lab D50 theo R01/R06; đối chiếu `skin_shift` ở testkit. Bỏ qua mặt không đủ điều kiện, giữ fallback Basic, nhiều mặt và lớp legacy.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-SKIN-071 (số đo đúng phiên bản), TC-INT-SKIN-072 (thứ tự/cache/parity/tile), TC-INT-SKIN-073 (mask, khả năng, nhiều mặt và legacy)
- **DoD:**
  - [x] tile vs full ≤ 0,1; preview vs export p95 ≤ 1,0
- **Trạng thái:** Done (PR #757)

## T-R03-09 — IPC: `ret_apply_auto{skinTone}`, `ret_layer_upsert`, ngữ cảnh
- **Refs:** REQ-R03-13, REQ-R03-14, AC-R03-08, Q6
- **Depends:** T-R03-08, T-R01-10, T-R06-01
- **Files:** `crates/literaw-app/src/ipc/{retouch_skin,version,mod}.rs`, `crates/literaw-app/src/session/`, `crates/literaw-app/tests/ret_tone.rs`, `tools/gen-contracts/`, `ui/src/lib/ipc/`, fixtures API version và IPC schema sinh, `docs/07-engineering/05_API_CONTRACTS.md` (đồng bộ khi hiện thực)
- **Mô tả:** Thực hiện `contracts/ipc-retouch-tone.md`: giữ level wire và giá trị tông cũ, thêm cream/honey; ánh xạ L01, quyền chọn tường minh, chặn theo ngữ cảnh, số đo và info. Tăng minor trên phiên bản main, đồng bộ API_VERSION/UI_API_VERSION/SNAPSHOT và fixtures.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SKIN-070 (wire cũ/mới, level, context, info, lỗi xác thực, upsert/undo nguyên tử)
- **DoD:**
  - [x] Bindings và contract sinh theo F04; capability-audit và test IPC xanh
- **Trạng thái:** Done (PR #791)

## T-R03-10 — UI nhóm Màu da + i18n vi/en + tooltip + a11y
- **Refs:** REQ-R03-22, AC-R03-14, Q3
- **Depends:** T-R03-09, T-R01-11, T-F05-17
- **Files:** `ui/src/lib/panels/retouch/{SkinPanel.svelte,SkinTone.svelte,SkinTone.test.ts}`, `ui/e2e/retouch/skin-tone.spec.ts`, `locales/{vi,en}.json`, `docs/05-ux/user-guide/{vi,en}/06-retouch-da.md`, catalog và i18n sinh
- **Mô tả:** Control §6.2, bàn phím/aria-label, so sánh/undo theo R01. Đổi nhãn/tooltip vi/en theo DEC-076 và thêm anchor hướng dẫn; chỉ cho chọn tông đã qua gate.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-SKIN-071 (bàn phím, aria, anchor, tooltip vi/en, nhãn trung tính và preset chưa qua gate bị ẩn)
- **DoD:**
  - [ ] `pnpm i18n:check` xanh; bàn phím đủ; Content ký duyệt văn bản
- **Trạng thái:** Done (PR #796)

## T-R03-11 — Golden + benchmark + riêng tư
- **Refs:** REQ-R03-10, REQ-R03-19, REQ-R03-23, AC-R03-07, AC-R03-12, AC-R03-15
- **Depends:** T-R03-08
- **Files:** `crates/literaw-testkit/tests/retouch_tone.rs`, `testdata/golden/tone/`, `crates/literaw-retouch/benches/tone.rs`
- **Mô tả:** Golden G3 (mỗi lớp + preset), dải DEC-037, ngân sách Tier A/B/C và CPU 24MP; kiểm tra không gửi mạng và không log số đo da.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-GOLD-SKIN-070…074, TC-PERF-SKIN-070, TC-INT-SKIN-074
- **DoD:**
  - [ ] Golden do người duyệt ký; không regenerate để ép xanh
- **Trạng thái:** Partial (PR #782) — kiểm thử SYN-TONE và riêng tư tại N15; G3 chờ BLK-002 và người duyệt golden. Gate DEC-037 và đo Tier A/B/C còn mở.

## T-R03-12 — Công bằng Monk + BAP rút gọn mỗi preset
- **Refs:** REQ-R03-16, REQ-R03-17, AC-R03-10, AC-R03-11
- **Depends:** T-R03-10, T-R03-11
- **Files:** `docs/08-qa/reports/{bias-r03,bap-r03}.md`, `verification.md` của R03
- **Mô tả:** Đo bốn nhóm Monk (n ≥ 30 mặt hợp lệ/nhóm, CI95, báo số loại); BAP rút gọn ≥ 10 người xem và ≥ 10 ảnh mỗi preset khác keep. Giữ gate ≤ 1°/≤ 5 điểm %, mục tiêu ≤ 3 điểm %. Thiếu dữ liệu hoặc trượt gate thì ẩn preset liên quan.
- **Routing:** model=human · effort=high · agent=QA + Trend Curator
- **Test trước:** TC-GOLD-SKIN-075, TC-E2E-SKIN-070 (quy tắc phát hành và báo cáo từng preset)
- **DoD:**
  - [ ] Báo cáo + quyết định phát hành từng preset trong `verification.md` §4
- **Trạng thái:** Todo

## T-R03-13 — Chạy skin even, redness và tone trong N15
- **Refs:** [CHG-0095](../../changes/CHG-0095-v1-executor-full-chain/proposal.md), REQ-P11-17, REQ-P11-18, contracts/skin_tone_types.rs, contracts/tone-presets.md
- **Depends:** T-R02-15, T-R03-08, T-R03-09
- **Files:** `crates/literaw-core/src/{graph/develop.rs,nodes/retouch/**}`, `crates/literaw-app/src/export/develop.rs`, `crates/literaw-gpu/src/develop.rs`, `crates/literaw-core/tests/develop_chain.rs`, `crates/literaw-app/tests/{open_image_ipc,export_job}.rs`
- **Mô tả:** Nối dispatch và dữ liệu theo lớp từ T-R03-08 vào N15. Dùng cùng face_ref, mask mặt/cổ/thân theo capability, protect weight, thống kê và trần hiệu lực giữa preview và export, tính trên đầu vào lớp đúng thứ tự. Giữ điều kiện phát hành của CHG-0084 với body_match.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SKIN-072, TC-INT-SKIN-073 và TC-INT-PIPE-010 qua executor preview + export. Thử riêng và ghép ba lớp, hai mặt với opacity/mask khác nhau và ca thiếu mask thân. Kiểm phạm vi và trần màu hiện có, so preview với export tile và export lại từ sidecar.
- **DoD:** Các test đỏ trước khi nối và xanh sau khi nối. Đạt mục Nghiệm thu chung của CHG-0095, fmt/clippy/test xanh và ghi kết quả thực đo vào verification.
- **Trạng thái:** Todo
