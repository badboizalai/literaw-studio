---
id: TASKS-R02
spec: SPEC-R02
status: Active
approval_status: Approved
---
# Tasks — SPEC-R02 (Khuyết điểm và quầng thâm)

Routing SDD §7.2: toán ảnh/LoG/WGSL = Sonnet high (Opus nếu fail 2 lần); IPC/sidecar/UI = Sonnet medium; fixture/test từ AC, i18n = Haiku; gán nhãn, BAP, duyệt golden = human. **DoD chung:** như SPEC-R01 tasks (test trước, fmt/clippy, không `unwrap()`, CPU tham chiếu, không log tọa độ, không ảnh chưa release, cập nhật RTM/verification). Số task 09 và 11 hoãn sau v1, xem cuối tệp; không dùng lại hai số này.

```mermaid
flowchart LR
  01-->02-->03-->04-->06-->07-->08
  02-->05-->06
  01-->10-->07
  03-->14
  08-->12-->13
  14-->13
```

## T-R02-01 — Kiểu lớp, schema, mặc định level/ngữ cảnh
- **Refs:** REQ-R02-07, REQ-R02-12, REQ-R02-15, REQ-R02-22, contracts/blemish_types.rs, contracts/blemish.schema.json
- **Depends:** T-R01-01
- **Files:** `crates/literaw-retouch/src/blemish/{mod,params,defaults}.rs`, `crates/literaw-retouch/tests/blemish_params.rs`, `tools/gen-contracts/src/`, `specs/features/SPEC-R02-blemish-wrinkle-dark-circle/contracts/blemish.schema.json` (sinh)
- **Mô tả:** `BlemishLayerParams`, `BlemishSpot`, `DarkCircleParams`, `BlemishProposal`; `level_defaults` theo §6.1 với alias `male` → `mens`; hàm sinh ID theo blemish-rules §2.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-BLM-005 (round-trip; schema sinh khớp; `selected = true` thiếu `src` bị từ chối; ID giống nhau với cùng đầu vào và khác nhau ở hai pixel kề; `newborn` → None, `elderly` level 3 → quầng 20, `mens`/`corporate` → chỉ `acne`)
- **DoD:**
  - [ ] Code + test xanh; `cargo run -p gen-contracts && git diff --exit-code` sạch
  - [ ] fmt, clippy -D warnings
- **Trạng thái:** Done (PR #538)

## T-R02-02 — Bộ dò heuristic (CPU): miền Ω, LoG đa thang L/a*, lọc, gộp + spike nhãn sớm
- **Refs:** REQ-R02-01, REQ-R02-02, REQ-R02-03, AC-R02-01, contracts/blemish-rules.md §1–2, Q1
- **Depends:** T-R02-01, T-R01-02
- **Files:** `crates/literaw-retouch/src/blemish/detect.rs`, `crates/literaw-retouch/tests/blemish_detect.rs`, `crates/literaw-retouch/benches/blemish.rs`, `crates/literaw-testkit/tests/fixtures/syn_blem/`
- **Mô tả:** Sinh SYN-BLEM tất định; dò, lọc, gộp, sắp thứ tự. Spike đo recall/precision trên nhãn sớm khi có ảnh release; chưa có thì ghi rõ trong báo cáo.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-BLM-001 (recall 100 % với c ≥ 2,6; 0 điểm trong protect/tóc/dưới mắt; chạy được khi thiếu plane `hair`; hai lần chạy cùng danh sách)
- **DoD:**
  - [ ] Code + test xanh; bench dò trong budget CPU §5
  - [ ] Báo cáo spike trong verification.md
- **Trạng thái:** Done (PR #550)

## T-R02-03 — Kind + freckle field
- **Refs:** REQ-R02-04, REQ-R02-05, AC-R02-02, contracts/blemish-rules.md §3–4
- **Depends:** T-R02-02
- **Files:** `crates/literaw-retouch/src/blemish/{kinds,freckle}.rs`, `crates/literaw-retouch/tests/blemish_kinds.rs`
- **Mô tả:** Đo Δ CIELAB đĩa/vành, quy tắc ưu tiên, độ tròn, gradient biên; cụm mật độ; score và gợi ý chọn.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-BLM-003 (kind đúng ≥ 95 % SYN; bất biến phơi sáng ×0,5/×2; cụm 30 chấm → `freckle_field` và giữ mặc định)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
- **Trạng thái:** Done (PR #565)

## T-R02-04 — Chọn nguồn patch, gọi `HealEngine` và khớp năng lượng P
- **Refs:** REQ-R02-09, REQ-R02-10, REQ-R02-11, AC-R02-05, contracts/blemish-rules.md §4.1, Q2
- **Depends:** T-R02-03, T-M06-08
- **Files:** `crates/literaw-retouch/src/blemish/{source,apply}.rs`, `crates/literaw-retouch/tests/blemish_heal.rs`
- **Mô tả:** `choose_source` thuần và tất định; dựng ROI, alpha đĩa 1,6r feather 0,4r và offset cho `HealEngine::heal`; khớp năng lượng P; thiếu nguồn thì bỏ điểm.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-BLM-004 (nguồn trong da cùng mặt, ngoài protect, không chồng ứng viên; tie theo góc; E(P) ∈ [0,7; 1,3]; không có nguồn → pixel giữ nguyên bit)
- **DoD:**
  - [x] Code + test xanh
  - [x] fmt, clippy -D warnings
- **Trạng thái:** Done (PR #671)

## T-R02-05 — Kernel WGSL LoG + parity
- **Refs:** REQ-R02-02, REQ-R02-21, AC-R02-01
- **Depends:** T-R02-02, T-R01-08
- **Files:** `crates/literaw-gpu/shaders/retouch/blemish_log.wgsl`, `crates/literaw-gpu/src/nodes/{mod,retouch_blemish}.rs`, `crates/literaw-gpu/tests/blemish_parity.rs`
- **Mô tả:** Tháp LoG chuẩn hóa thang và cực trị 3×3×3 trên GPU; danh sách đọc về CPU để đo tương phản và kind.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-BLM-002 (danh sách GPU = CPU cùng ID và thứ tự trên SYN-BLEM; đáp ứng |Δ| ≤ 1e-4)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] Benchmark dò theo §5
- **Trạng thái:** Done (PR #602)

## T-R02-06 — Lớp `blemish` trong N15 (amount, feather, bật/tắt điểm, cache vá)
- **Refs:** REQ-R02-08, REQ-R02-12, REQ-R02-18, AC-R02-04, AC-R02-05, CHG-0106
- **Depends:** T-R02-04, T-R02-05, T-R01-09
- **Files:** `crates/literaw-core/src/nodes/retouch/{mod,blemish}.rs`, `crates/literaw-core/tests/retouch_blemish_node.rs`, `crates/literaw-testkit/tests/blemish_golden.rs`
- **Mô tả:** Áp vá theo nguồn đã lưu, ghép theo thứ tự ID, render lại vùng ảnh hưởng, cache theo plan §2.2; đường tile khớp toàn khung.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-GOLD-BLM-001 (biên ΔE00 ≤ 1,5 và |ΔL| ≤ 0,02 trên SYN-BLEM, các ngưỡng TRS trên SYN-BLEM theo AC-R02-05, TRS ≥ 0,95 ở mọi level của cảnh 3–5 đốm tại W_f = 384 và 560 px), TC-INT-BLM-002 phần node (tắt điểm ΔE00 max ≤ 0,1; tile vs full ≤ 0,1; render lại sau khi mở cho cùng pixel)
- **DoD:**
  - [x] Code + test xanh
  - [x] fmt, clippy -D warnings
- **Trạng thái:** Done (PR #729)

## T-R02-07 — IPC detect/apply + phần R02 của `ret_apply_auto` + SkinMetrics
- **Refs:** REQ-R02-01, REQ-R02-08, REQ-R02-09, REQ-R02-15, REQ-R02-19, REQ-R02-20, REQ-R02-22, REQ-R02-23, REQ-R02-25, AC-R02-04, AC-R02-06, AC-R02-11, AC-R02-13, AC-R02-15, contracts/ipc-blemish.md
- **Depends:** T-R02-06, T-R02-10, T-R01-10, T-F04-06
- **Files:** `crates/literaw-app/src/ipc/{mod,retouch_blemish,retouch_skin,version}.rs`, `crates/literaw-app/{build.rs,capabilities/main.json,permissions/autogenerated/}`, `crates/literaw-app/tests/retouch_blemish_ipc.rs`, `tools/gen-contracts/`, `ui/src/lib/ipc/{bindings.ts,client.ts,bootstrap.test.ts}`, `specs/features/SPEC-F04-typed-ipc/contracts/ipc-schema.json` (sinh), fixtures API version liên quan
- **Mô tả:** Thực hiện `ipc-blemish.md`: job nền hủy được, `detectionId`, hợp nhất với điểm đã lưu, một bước History, mặc định level/ngữ cảnh, metrics R02. Đăng ký Tauri/ACL và đồng bộ version theo F04.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-BLM-002 (lưu, mở lại, dò lại), TC-INT-BLM-003, TC-INT-BLM-004 (gồm kết quả dò cũ, hủy và giới hạn đối số), TC-INT-BLM-005, TC-INT-BLM-006 (0 byte mạng, log sạch)
- **DoD:**
  - [x] Code + test xanh; bindings khớp; capability-audit xanh
  - [x] RTM + verification.md cập nhật
- **Trạng thái:** Done (PR #775)

## T-R02-08 — UI duyệt đề xuất (overlay, danh sách, phím), quầng thâm + i18n + tooltip
- **Refs:** REQ-R02-08, REQ-R02-14, REQ-R02-24, AC-R02-04, AC-R02-14, spec §6.2
- **Depends:** T-R02-07, T-R01-11, T-U04-09, T-F05-12
- **Files:** `ui/src/lib/panels/retouch/{BlemishReview.svelte,BlemishReview.test.ts,SkinPanel.svelte}`, `ui/e2e/retouch/blemish.spec.ts`, `locales/{vi,en}.json`, `docs/05-ux/user-guide/{vi,en}/06-retouch-da.md`, catalog/i18n sinh
- **Mô tả:** Overlay hình theo trạng thái, Tab/Space, xác nhận Áp dụng, Amount và quầng thâm. Sửa tooltip `retouch.heal.auto_detect` (hiện ghi "AI phát hiện") cho đúng heuristic; thêm key §6.2.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui; i18n: model=haiku · effort=low · agent=i18n-translator
- **Test trước:** TC-E2E-BLM-001, TC-E2E-BLM-002
- **DoD:**
  - [x] `pnpm check`, `pnpm test`, `pnpm i18n:check` xanh
  - [x] i18n vi+en, tooltip key
- **Trạng thái:** Done (PR #786)

## T-R02-10 — Lớp `dark_circle` (tham chiếu má, kẹp, chroma)
- **Refs:** REQ-R02-14, AC-R02-08, contracts/blemish-rules.md §7
- **Depends:** T-R02-01, T-R01-09
- **Files:** `crates/literaw-retouch/src/skin/dark_circle.rs`, `crates/literaw-core/src/nodes/retouch/{mod,dark_circle}.rs`, `crates/literaw-gpu/shaders/retouch/dark_circle.wgsl`, `crates/literaw-gpu/src/nodes/{mod,retouch_dark_circle}.rs`, `crates/literaw-retouch/tests/skin_dark_circle.rs`, `crates/literaw-gpu/tests/dark_circle_parity.rs`
- **Mô tả:** Tham chiếu cùng bên, bên kia, rồi `no_reference`; ΔL có trần; hồi (a, b) dải thấp; nối vào N15 sau `blemish`, trước lớp R03/R01.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-041 (B1 sau ≤ L_ref + 0,01; pixel sáng hơn không tăng; ΔL ≤ 0,10; C* ≥ 0,8·C* má; P ≤ 3 %; hai má hỏng → bit-identical; GPU khớp CPU)
- **DoD:**
  - [x] Code + test xanh
  - [x] fmt, clippy -D warnings
- **Trạng thái:** Done (PR #736)

## T-R02-12 — Golden + perf
- **Refs:** AC-R02-05, AC-R02-06, AC-R02-08, AC-R02-12
- **Depends:** T-R02-08, T-R02-10
- **Files:** `crates/literaw-testkit/tests/blemish_golden.rs`, `testdata/golden/blemish/` (PR riêng, người duyệt), `crates/literaw-retouch/benches/blemish.rs`
- **Mô tả:** Golden G3 heal và dark_circle theo level; bench §5 cho 24 MP một mặt và 45 MP sáu mặt.
- **Routing:** model=haiku · effort=medium · agent=test-writer; human: Imaging duyệt golden
- **Test trước:** TC-GOLD-BLM-002, TC-GOLD-SKIN-041, TC-PERF-BLM-001, TC-PERF-BLM-002
- **DoD:**
  - [ ] Golden được người duyệt (không regenerate để ép xanh)
  - [ ] Benchmark trong budget
- **Trạng thái:** Done (PR #797) — phần tổng hợp/CPU; còn mở: golden G3 trong `testdata/golden/blemish/` và người duyệt, benchmark Tier A/B/C

## T-R02-13 — Đánh giá precision/recall + bias Monk + BAP
- **Refs:** REQ-R02-16, REQ-R02-17, AC-R02-09, AC-R02-10, Q3
- **Depends:** T-R02-12, T-R02-14, T-R01-13
- **Files:** `tools/beauty-eval/src/blemish_eval.rs`, `reports/bias-r02-<date>.md`, `specs/features/SPEC-R02-blemish-wrinkle-dark-circle/verification.md`
- **Mô tả:** Hiệu chỉnh trên split 60 %, đóng băng `impl_version`, rồi đo một lần trên phần giữ kín; khớp theo blemish-rules §5, CI95 theo nhóm Monk; BAP cùng đợt R01.
- **Routing:** model=sonnet · effort=low · agent=test-writer; human: QA chạy đánh giá và BAP
- **Test trước:** TC-GOLD-BLM-003, TC-GOLD-BLM-004
- **DoD:**
  - [ ] Báo cáo đính kèm verification.md; nhóm thiếu dữ liệu ghi rõ, không coi là đạt
- **Trạng thái:** Todo

## T-R02-14 — Bộ nhãn QA khuyết điểm (hướng dẫn, manifest, gán nhãn)
- **Refs:** REQ-R02-16, REQ-R02-17, REQ-R02-25, AC-R02-15, contracts/blemish-rules.md §8, Q3
- **Depends:** T-R02-03
- **Files:** `docs/08-qa/07_TEST_DATA_MANAGEMENT.md` (mục blemish — PR riêng, QA duyệt), `tools/beauty-eval/labeling/{blemish_guide.md,blemish_manifest.schema.json}`, `tools/beauty-eval/tests/blemish_manifest.rs`
- **Mô tả:** Hướng dẫn gán nhãn, schema nhãn và manifest (chỉ metadata + hash), chia 60/40 theo người. Người thật gán nhãn, hai người độc lập và người thứ ba phân xử.
- **Routing:** model=haiku · effort=low · agent=test-writer; human: QA gán nhãn, QA + Legal duyệt
- **Test trước:** TC-INT-BLM-006 phần manifest (từ chối mẫu thiếu release kiểm thử)
- **DoD:**
  - [ ] QA + Legal duyệt; phần giữ kín đủ cỡ mẫu §8
- **Trạng thái:** Done (PR #579)

## Hoãn sau v1
- **Số 09** — lớp `wrinkle` (REQ-R02-13, AC-R02-07, TC-UNIT-SKIN-040, TC-GOLD-SKIN-040): FR-085 mức Could.
- **Số 11** — bộ phân loại tùy chọn (REQ-R02-06, AC-R02-03, TC-INT-BLM-001): chờ IMP-AI-010.
- LaMa cho khuyết điểm, điểm/cọ riêng của R02, tự dò lại khi kéo slider Develop.

## T-R02-15 — Chạy blemish và dark circle trong N15
- **Refs:** [CHG-0095](../../changes/CHG-0095-v1-executor-full-chain/proposal.md), REQ-P11-17, REQ-P11-18, contracts/blemish_types.rs, contracts/blemish-rules.md
- **Depends:** T-R01-14, T-R02-04, T-R02-06, T-R02-07, T-R02-10
- **Files:** `crates/literaw-core/src/{graph/develop.rs,nodes/retouch/**}`, `crates/literaw-app/src/export/develop.rs`, `crates/literaw-gpu/src/develop.rs`, `crates/literaw-core/tests/develop_chain.rs`, `crates/literaw-app/tests/{open_image_ipc,export_job}.rs`
- **Mô tả:** Nối lớp blemish và dark_circle đã có từ các task R02 vào N15, cùng nguồn HealEngine, face_ref, điểm được duyệt/protect, vùng má và plane dưới mắt. Chuẩn bị thống kê trên đúng đầu vào lớp và giữ thứ tự với R01, giữ cap và no-op khi thiếu vùng theo R02.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-GOLD-BLM-002, TC-GOLD-SKIN-041 và TC-INT-PIPE-010 qua executor preview + export. Chấm bật/tắt qua biên tile và vùng dưới mắt trên cùng ảnh với R01, kiểm tàn nhang bảo vệ và ảnh thiếu má. Đo vùng chỉnh theo ngưỡng R02, rồi so preview/export dùng snapshot đã lưu.
- **DoD:** Các test đỏ trước khi nối và xanh sau khi nối. Đạt mục Nghiệm thu chung của CHG-0095, fmt/clippy/test xanh và ghi kết quả thực đo vào verification.
- **Trạng thái:** Done (PR #785)
