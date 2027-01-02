---
id: TASKS-M05
spec: SPEC-M05
status: Active
---
# Tasks — SPEC-M05 (Mask AI chủ thể / trời / người)

Routing SDD §7.2. **DoD chung:** test trước với TC-ID, fmt/clippy `-D warnings`, không `unwrap()`, CPU fp32 tham chiếu, không log pixel/toạ độ/thống kê/đường dẫn, ảnh eval ở kho riêng, cập nhật tasks/RTM/verification. Chỉ sửa spec Approved qua CHG. Dùng fixture/mock khi model chưa đủ điều kiện; đường trời và kiểm thử cổ điển không chờ Segmenter phát hành.

## T-M05-01 — Kiểm gate Segmenter của lock chính
- **Refs:** REQ-M05-01, AC-M05-01, contracts/models.lock.m05.json, Q9
- **Depends:** T-M02-01, T-M02-09
- **Files (phạm vi được sửa):** `crates/literaw-ai/tests/seg_license.rs`, `specs/features/SPEC-M05-subject-sky-person-seg/verification.md`
- **Mô tả:** Dùng fixture để kiểm model thiếu tệp, bị chặn, bị thu hồi và lock release. Kiểm trạng thái Segmenter thực trong lock chính; approval và ONNX/parity thuộc T-M04-01. Không thêm model hay entry lock M05.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust; human: Legal duyệt verdict
- **Test trước:** TC-INT-SEG-001 (gate: thiếu approval/bị thu hồi không được tải hoặc suy luận; `speclint models --profile release` 0 lỗi)
- **DoD:**
  - [ ] speclint models dev/release xanh · [ ] RTM + verification
- **Trạng thái:** Done (PR #521)

## T-M05-02 — `person`: Segmenter toàn ảnh, ROI thân, hợp nhất và spike S-M05-2
- **Refs:** REQ-M05-02, REQ-M05-12, AC-M05-02, AC-M05-08
- **Depends:** T-M05-01, T-M04-03, T-M04-05, T-M03-07
- **Files (phạm vi được sửa):** `crates/literaw-core/src/analysis/seg/{mod,person}.rs`, `crates/literaw-core/src/analysis/mod.rs`, `crates/literaw-core/tests/seg_person.rs`
- **Mô tả:** Dùng `SelfieSegmenter`, stretch 256² cho toàn ảnh, ROI vuông 8·face_h xoay roll và fuse xác suất M04. Kiểm hình học bằng fixture. Chạy S-M05-2 khi T-M04-01 có ONNX qua gate.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SEG-002 (hình học ROI, kẹp biên, tối đa 6 ROI, thiếu mặt dùng lượt toàn ảnh), TC-UNIT-SEG-001 (bit-identical CPU)
- **DoD:**
  - [ ] Code + test xanh · [ ] báo cáo spike toàn thân/nhóm · [ ] RTM + verification
- **Trạng thái:** Done (PR #545)

## T-M05-03 — `classic_sky` CPU tham chiếu + spike S-M05-1
- **Refs:** REQ-M05-04, REQ-M05-12, AC-M05-03, contracts/sky-classic.md
- **Depends:** T-M04-02
- **Files (phạm vi được sửa):** `crates/literaw-core/src/analysis/seg/sky_classic.rs`, `crates/literaw-core/src/analysis/{mod,seg/mod}.rs`, `crates/literaw-core/tests/seg_sky.rs`, `crates/literaw-core/benches/seg_sky.rs`, `crates/literaw-core/Cargo.toml`
- **Mô tả:** Đúng các bước §2 contract (biên cột, J(t), GMM seed cố định, lỗ trời, joint bilateral, confidence); rút gọn f64 theo khối cố định.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-SEG-003 (fixture tổng hợp: IoU ≥ 0,97; cây có lỗ; không trời → rỗng; bit-identical với 1/4/8 luồng)
- **DoD:**
  - [ ] Code + test xanh · [ ] bench ≤ 400 ms CPU @2048 · [ ] RTM + verification
- **Trạng thái:** Done (PR #532)

## T-M05-04 — `subject`: chọn người chính + `classic_focus_saliency`
- **Refs:** REQ-M05-03, REQ-M05-05, AC-M05-02, AC-M05-04
- **Depends:** T-M05-02, T-M05-03
- **Files (phạm vi được sửa):** `crates/literaw-core/src/analysis/seg/{mod,subject,saliency_classic}.rs`, `crates/literaw-core/tests/seg_subject.rs`
- **Mô tả:** Liên thông 8-hướng, gán mặt, quy tắc 25 %/trung tâm 60 %. A02 rỗng hợp lệ và không thấy người → saliency §3 contract, confidence ≤ 0,6, luôn gợi ý.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SEG-004 (ảnh tổng hợp 3 người: chọn đúng 2 người chính; ảnh không người → saliency, conf ≤ 0,6)
- **DoD:**
  - [ ] Code + test xanh · [ ] RTM + verification
- **Trạng thái:** Done (PR #552)

## T-M05-05 — Node A05 + cache DEC-033 + MaskSet/LRMK lớp mới + A04
- **Refs:** REQ-M05-06, REQ-M05-07, AC-M05-05, AC-M05-06
- **Depends:** T-M05-03, T-M05-04, T-M03-08, T-M04-09, T-M02-10, T-P02-20
- **Files (phạm vi được sửa):** `crates/literaw-core/src/analysis/seg/{mod,node}.rs`, `crates/literaw-core/src/analysis/{nodes,mask_refine}.rs`, `crates/literaw-ai/src/parsing/{types,format}.rs`, `crates/literaw-core/tests/seg_node.rs`, `crates/literaw-ai/tests/parsing_format.rs`, `fuzz/fuzz_targets/maskset.rs`
- **Mô tả:** Gắn executor A05 vào registry hiện có (DEC-156), khóa qua `analysis_key` và `AiCachePort`. Giữ mã Person 8, nối Subject 25 và Sky 26 vào LRMK, cấp plane toàn cục cho A04.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SEG-002 (tile seam ΔE ≤ 0,1), TC-INT-SEG-003 (span A05 = 0 khi kéo slider; task/FaceSet đổi thì miss; khóa đĩa CPU = GPU), TC-UNIT-PARSE-001 (LRMK cũ/mới round-trip)
- **DoD:**
  - [ ] Code + test xanh · [ ] fuzz LRMK lớp mới · [ ] RTM + verification
- **Trạng thái:** Done (PR #721)

## T-M05-06 — IPC `mask_ai_generate` (subject/sky/person/background) + vòng đời + hạ cấp + tạo lại
- **Refs:** REQ-M05-08, REQ-M05-09, REQ-M05-10, REQ-M05-11, AC-M05-01, AC-M05-06, AC-M05-07, contracts/ipc-seg.md
- **Depends:** T-M05-05, T-M01-07, T-M04-10, T-F04-06
- **Files (phạm vi được sửa):** `crates/literaw-app/src/ipc/{mask_ai,mod,commands}.rs`, `crates/literaw-app/{build.rs,capabilities/main.json}` (nếu cần đăng ký), `crates/literaw-app/tests/ipc_mask_ai.rs`, `specs/features/SPEC-F04-typed-ipc/contracts/ipc-schema.json`, `ui/src/lib/ipc/bindings.ts` (do `gen-contracts` sinh)
- **Mô tả:** Sau T-M04-10 và CHG cho `AiRef.capability`, mở rộng command M04. Ghi mask qua M01 một lần khi có kết quả; xử lý nền đảo, `job://done{summary.kind:"ai.mask"}`, tái tạo, hủy và CPU fallback theo contract. Dùng quy trình xuất bindings/phiên bản IPC và capability audit của F04 nếu contract IPC đổi.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SEG-004 (trả job ≤ 20 ms, cache hit ≤ 50 ms; đúng một terminal; hủy/lỗi không ghi mask mới; nền pending không áp toàn ảnh; IPC M04 và sidecar P13 hợp lệ), TC-INT-AI-010 (đổi version → miss)
- **DoD:**
  - [x] Code + test xanh · [x] bindings diff = 0 · [x] RTM + verification
- **Trạng thái:** Done (PR #754)

## T-M05-07 — UI nút Chọn chủ thể/trời/nền/mọi người + trạng thái + i18n/tooltip/guide
- **Refs:** REQ-M05-17, REQ-M05-13, AC-M05-12
- **Depends:** T-M05-06, T-M01-12, T-M01-14
- **Files (phạm vi được sửa):** `ui/src/lib/develop/mask/AiMaskButtons.svelte` và panel Mask của T-M01-12, `ui/tests/develop/aiMaskButtons.test.ts`, `ui/e2e/develop/seg.spec.ts`, `locales/{vi,en}.json`, `docs/05-ux/user-guide/{vi,en}/05-mask-chinh-cuc-bo.md` và đầu ra sinh từ i18n/help
- **Mô tả:** Nút + trạng thái `aria-live`; nhãn "gợi ý"; tooltip đúng đường cổ điển v1; khóa chỉ các thao tác cần Segmenter khi chưa khả dụng; mục guide `#mask-ai-tao-lai`.
- **Routing:** UI model=sonnet · effort=medium · agent=implementer-ui; i18n model=haiku · effort=low · agent=i18n-translator
- **Test trước:** TC-E2E-SEG-001 (bàn phím, vi/en, không mặt/không trời → hướng dẫn)
- **DoD:**
  - [x] Code + test xanh · [x] i18n vi+en, tooltip ≤ 80 · [x] RTM + verification
- **Trạng thái:** Done (PR #771)

## T-M05-08 — Bộ eval: chân dung (chung M04), phong cảnh có nhãn trời, sản phẩm — release + nhãn + Monk
- **Refs:** REQ-M05-13, REQ-M05-14, Q10
- **Depends:** T-M04-14
- **Files (phạm vi được sửa):** `testdata/eval/seg/MANIFEST.json`, `docs/08-qa/07_TEST_DATA_MANAGEMENT.md` (phụ lục M05)
- **Mô tả:** ≥ 150 phong cảnh (lát cắt: hoàng hôn, sương, đêm, cây, dây điện), 50 sản phẩm/động vật/hoa, ≥ 200 ảnh chân dung có release chung M04; kiểm Monk và nhãn trời/chủ thể. Chỉ metadata + hash trong repo.
- **Routing:** model=human · effort=medium · agent=QA + annotator; kiểm manifest model=haiku · effort=low · agent=test-writer
- **Test trước:** kiểm manifest và minh chứng quyền cho mỗi ảnh, kích thước các lát cắt và nhóm Monk trước khi chạy TC-GOLD-SEG-001…004
- **DoD:**
  - [ ] manifest hợp lệ · [ ] release/license từng ảnh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M05-09 — Parity provider + riêng tư
- **Refs:** REQ-M05-12, REQ-M05-16, AC-M05-08, AC-M05-11
- **Depends:** T-M05-05, T-M05-06
- **Files (phạm vi được sửa):** `crates/literaw-core/tests/seg_parity.rs`, `crates/literaw-app/tests/seg_privacy.rs`
- **Mô tả:** CPU tất định. Nếu xét bật DirectML, kiểm IoU ≥ 0,98 vs CPU fp32 trên GPU (BLK-007). Dùng proxy đếm mạng và quét log/bundle giả lập.
- **Routing:** model=sonnet · effort=medium · agent=test-writer
- **Test trước:** TC-INT-SEG-005, TC-INT-SEG-006
- **DoD:**
  - [x] test xanh trên ma trận máy có sẵn · [x] RTM + verification
- **Trạng thái:** Done (PR #776)

## T-M05-10 — Chạy accuracy + bias + perf ma trận tier
- **Refs:** REQ-M05-13, REQ-M05-14, REQ-M05-15, AC-M05-02, AC-M05-03, AC-M05-04, AC-M05-09, AC-M05-10
- **Depends:** T-M05-07, T-M05-08, T-M05-09, T-M05-12
- **Files (phạm vi được sửa):** `tools/literaw-eval/src/{main.rs,seg/**}`, `tools/literaw-eval/tests/seg_metrics.rs`, `crates/literaw-core/benches/seg_total.rs`, `crates/literaw-core/Cargo.toml`, `specs/features/SPEC-M05-subject-sky-person-seg/verification.md`
- **Mô tả:** `literaw-eval seg` (IoU, Boundary-F, lát cắt, bootstrap CI95 Monk); bench Tier A/B/C/CPU, ghi provider chưa đủ điều kiện hoặc chưa đo; tách kiểm FR-066 khỏi ngoại lệ v1.
- **Routing:** chạy: human (QA) · tổng hợp: model=sonnet · effort=low · agent=test-writer
- **Test trước:** TC-GOLD-SEG-001…004, TC-PERF-SEG-001…003
- **DoD:**
  - [ ] Số đo trong budget hoặc ghi ngoại lệ · [ ] golden duyệt bởi người · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M05-11 — Ghi kết quả gate phát hành theo từng tác vụ
- **Refs:** REQ-M05-01, REQ-M05-13, REQ-M05-14, AC-M05-03, Q1–Q3, Q9
- **Depends:** T-M05-10
- **Files (phạm vi được sửa):** `specs/features/SPEC-M05-subject-sky-person-seg/verification.md`
- **Mô tả:** QA và PO ghi tác vụ nào đủ điều kiện áp tự động, chỉ gợi ý hoặc chưa khả dụng theo §5/Q2/Q9. Nhánh thiếu số liệu, không đủ nhóm Monk hay thiếu gate model giữ mặc định tắt áp tự động.
- **Routing:** phân tích: model=opus · effort=high · agent=reviewer; ký gate: model=human · effort=medium · PO + QA + Legal
- **Test trước:** đối chiếu TC-INT-SEG-001, TC-GOLD-SEG-001…004 và TC-PERF-SEG-001…003 với checklist gate trước khi cho bật áp tự động
- **DoD:**
  - [ ] Biên bản quyết định PO · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M05-12 — Ảnh hưởng tới tương tác khi chạy nền CPU (lập lịch ưu tiên)
- **Refs:** REQ-M05-15, AC-M05-10
- **Depends:** T-M05-06
- **Files (phạm vi được sửa):** `crates/literaw-core/src/analysis/seg/{mod,schedule}.rs`, `crates/literaw-app/tests/seg_interactive.rs`
- **Mô tả:** Giới hạn luồng A05 khi session đang tương tác (tối đa max(1, physical_cores − 2)), nhường ở biên stage; đo p95 khung khi kéo slider.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-PERF-SEG-002 (p95 khung ≤ 1,1 × baseline)
- **DoD:**
  - [x] Code + test xanh · [x] RTM + verification
- **Trạng thái:** Done (PR #774)
