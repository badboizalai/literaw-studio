---
id: TASKS-M05
spec: SPEC-M05
status: Draft
---
# Tasks — SPEC-M05 (Mask AI chủ thể / trời / người)

Routing SDD §7.2: thuật toán cổ điển, hợp nhất xác suất, tất định = Sonnet high (Opus nếu fail 2 lần); IPC/cache/node/UI = Sonnet medium; fixture/test từ AC, i18n = Haiku; gán nhãn eval, Legal, duyệt golden, quyết định phạm vi phát hành = human. **DoD chung:** test trước (TC-ID trong comment); fmt/clippy `-D warnings`; không `unwrap()`; CPU fp32 tham chiếu; không log toạ độ/thống kê/đường dẫn; không ảnh người thật chưa release trong repo; cập nhật tasks/RTM/verification; không sửa spec Approved. **Phụ thuộc chặn:** M02 (gate, InferenceService, AiResultCache), M03 (FaceSet, AnalysisSource), M04 (Segmenter entry, fuse, guided filter, MaskSet, A04), M01 (thành phần `ai`), CHG P02 cho A05.

```mermaid
flowchart LR
  01-->02-->04
  03-->04-->05-->06-->07
  02-->09
  04-->09
  08-.eval.->10
  07-->10-->11
  06-->12
```

## T-M05-01 — Entry lock & gate: dùng lại Segmenter/Multiclass, ứng viên dev_only, chỗ Track B
- **Refs:** REQ-M05-01, AC-M05-01, contracts/models.lock.m05.json, Q9
- **Depends:** T-M04-01, T-M02-01
- **Files (phạm vi được sửa):** `models/models.lock.json`, `models/LICENSES/{modnet-portrait-eval,birefnet-lite-eval,literaw-sky-seg}/**`
- **Mô tả:** Thêm entry `dev_only` YELLOW (ship=false) + LICENSE/NOTICE; ghi `rejected_for_ship` vào `models/LICENSES/README.md`; không có entry YELLOW ship thiếu approval.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust; human: Legal duyệt verdict
- **Test trước:** TC-INT-SEG-001 (gate: release profile không thấy entry dev_only; `speclint models --profile release` 0 lỗi)
- **DoD:**
  - [ ] speclint models dev/release xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M05-02 — `person_seg`: Segmenter toàn ảnh + ROI thân theo mặt + hợp nhất; tái dùng Multiclass + spike S-M05-2
- **Refs:** REQ-M05-02, REQ-M05-12, AC-M05-02, AC-M05-08
- **Depends:** T-M05-01, T-M04-03, T-M03-07
- **Files (phạm vi được sửa):** `crates/literaw-ai/src/seg/person.rs`, `crates/literaw-ai/tests/seg_person.rs`
- **Mô tả:** ROI vuông 8·face_h xoay roll; `fuse` của M04; dùng `1 − background` từ MaskSet nếu đã có cấp Full; tất định CPU.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SEG-002 (hình học ROI, kẹp biên; dùng lại Multiclass không gọi model lần 2), TC-UNIT-SEG-001 (bit-identical CPU)
- **DoD:**
  - [ ] Code + test xanh · [ ] báo cáo spike toàn thân/nhóm · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M05-03 — `classic_sky` CPU tham chiếu + spike S-M05-1
- **Refs:** REQ-M05-04, REQ-M05-12, AC-M05-03, contracts/sky-classic.md
- **Depends:** T-M04-02
- **Files (phạm vi được sửa):** `crates/literaw-ai/src/seg/sky_classic.rs`, `crates/literaw-ai/tests/seg_sky.rs`, `crates/literaw-ai/benches/seg_sky.rs`
- **Mô tả:** Đúng các bước §2 contract (biên cột, J(t), GMM seed cố định, lỗ trời, guided refine, confidence); rút gọn f64 theo khối cố định.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-SEG-003 (fixture tổng hợp: IoU ≥ 0,97; cây có lỗ; không trời → rỗng; bit-identical với 1/4/8 luồng)
- **DoD:**
  - [ ] Code + test xanh · [ ] bench ≤ 400 ms CPU @2048 · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M05-04 — `subject`: chọn người chính + `classic_focus_saliency`
- **Refs:** REQ-M05-03, REQ-M05-05, AC-M05-02, AC-M05-04
- **Depends:** T-M05-02, T-M05-03
- **Files (phạm vi được sửa):** `crates/literaw-ai/src/seg/{subject,saliency_classic}.rs`, `crates/literaw-ai/tests/seg_subject.rs`
- **Mô tả:** Liên thông 8-hướng, gán mặt, quy tắc 25 %/trung tâm 60 %; saliency §3 contract; confidence ≤ 0,6 + cờ `suggestion_only`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SEG-004 (ảnh tổng hợp 3 người: chọn đúng 2 người chính; ảnh không người → saliency, conf ≤ 0,6)
- **DoD:**
  - [ ] Code + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M05-05 — Node A05 + cache DEC-033 + MaskSet/LRMK lớp mới + A04
- **Refs:** REQ-M05-06, REQ-M05-07, AC-M05-05, AC-M05-06
- **Depends:** T-M05-04, T-M04-09, T-M02-10
- **Files (phạm vi được sửa):** `crates/literaw-ai/src/seg/{node,cache}.rs`, `crates/literaw-ai/src/parsing/maskset.rs` (thêm lớp), `crates/literaw-ai/tests/seg_node.rs`
- **Mô tả:** `NodeExec` A05 (sau CHG P02 bổ sung A05 — Q5); khóa RAM/đĩa (không provider); lớp `person/subject/sky` append-only trong LRMK; upsample qua A04.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SEG-002 (tile seam ΔE ≤ 0,1), TC-INT-SEG-003 (span A05 = 0 khi kéo slider; khóa đĩa CPU = GPU)
- **DoD:**
  - [ ] Code + test xanh · [ ] fuzz LRMK lớp mới · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M05-06 — IPC `mask_ai_generate` (subject/sky/person_seg/background) + vòng đời + hạ cấp + tạo lại
- **Refs:** REQ-M05-08, REQ-M05-09, REQ-M05-10, REQ-M05-11, AC-M05-01, AC-M05-06, AC-M05-07, contracts/ipc-seg.md
- **Depends:** T-M05-05, T-M01-07, T-M02-09
- **Files (phạm vi được sửa):** `crates/literaw-app/src/commands/mask_ai.rs`, `crates/literaw-app/tests/ipc_mask_ai.rs`
- **Mô tả:** Tạo mask `pending` ngay + job nền; `ai://mask-ready`; hạ cấp theo bảng; tạo lại khi model@version đổi; hủy ≤ 200 ms; CPU fallback qua M02.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SEG-004 (≤ 50 ms trả lệnh; fallback; hủy), TC-INT-AI-010 (đổi version → miss)
- **DoD:**
  - [ ] Code + test xanh · [ ] bindings diff = 0 · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M05-07 — UI nút Chọn chủ thể/trời/nền/mọi người + trạng thái + i18n/tooltip/guide
- **Refs:** REQ-M05-17, REQ-M05-13, AC-M05-12
- **Depends:** T-M05-06, T-M01-12
- **Files (phạm vi được sửa):** `ui/src/lib/develop/mask/AiMaskButtons.svelte`, `ui/src/lib/develop/mask/__tests__/AiMaskButtons.test.ts`, `locales/vi.json`, `locales/en.json`, `docs/05-ux/user-guide/vi/05-mask-chinh-cuc-bo.md`
- **Mô tả:** Nút + trạng thái `aria-live`; nhãn "gợi ý"; tooltip trung thực khi `source=classic`; mục guide `#mask-ai-tao-lai`.
- **Routing:** UI model=sonnet · effort=medium · agent=implementer-ui; i18n model=haiku · effort=low · agent=i18n-translator
- **Test trước:** TC-E2E-SEG-001 (bàn phím, vi/en, không mặt/không trời → hướng dẫn)
- **DoD:**
  - [ ] Code + test xanh · [ ] i18n vi+en, tooltip ≤ 80 · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M05-08 — Bộ eval: chân dung (chung M04), phong cảnh có nhãn trời, sản phẩm — release + nhãn + Monk
- **Refs:** REQ-M05-13, REQ-M05-14, Q10
- **Depends:** T-M04-14
- **Files (phạm vi được sửa):** `testdata/eval/seg/MANIFEST.json`, `docs/08-qa/07_TEST_DATA_MANAGEMENT.md` (phụ lục M05)
- **Mô tả:** ≥ 150 phong cảnh (lát cắt: hoàng hôn, sương, đêm, cây, dây điện), 50 sản phẩm, nhãn trời/chủ thể; chỉ metadata + hash trong repo.
- **Routing:** model=human · agent=QA + annotator (Haiku kiểm manifest)
- **Test trước:** kiểm manifest schema + quyền sử dụng mỗi ảnh (TC-GOLD-SEG-002 cần bộ này)
- **DoD:**
  - [ ] manifest hợp lệ · [ ] release/license từng ảnh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M05-09 — Parity provider + riêng tư
- **Refs:** REQ-M05-12, REQ-M05-16, AC-M05-08, AC-M05-11
- **Depends:** T-M05-02, T-M05-04
- **Files (phạm vi được sửa):** `crates/literaw-ai/tests/seg_parity.rs`, `crates/literaw-app/tests/seg_privacy.rs`
- **Mô tả:** DirectML fp32 vs CPU fp32 IoU ≥ 0,98 (máy GPU — BLK-007); proxy đếm mạng, quét log.
- **Routing:** model=sonnet · effort=medium · agent=test-writer
- **Test trước:** TC-INT-SEG-005, TC-INT-SEG-006
- **DoD:**
  - [ ] test xanh trên ma trận máy có sẵn · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M05-10 — Chạy accuracy + bias + perf ma trận tier
- **Refs:** REQ-M05-13, REQ-M05-14, REQ-M05-15, AC-M05-02, AC-M05-03, AC-M05-04, AC-M05-09, AC-M05-10
- **Depends:** T-M05-07, T-M05-08
- **Files (phạm vi được sửa):** `crates/literaw-eval/src/seg.rs`, `crates/literaw-ai/benches/seg_total.rs`, `specs/features/SPEC-M05-subject-sky-person-seg/verification.md`
- **Mô tả:** `literaw-eval seg` (IoU, Boundary-F, lát cắt, bootstrap CI95 Monk); bench Tier A/B/C/CPU; ảnh hưởng slider khi A05 chạy nền.
- **Routing:** chạy: human (QA) · tổng hợp: model=sonnet · effort=low · agent=test-writer
- **Test trước:** TC-GOLD-SEG-001…004, TC-PERF-SEG-001…003
- **DoD:**
  - [ ] Số đo trong budget hoặc ghi ngoại lệ · [ ] golden duyệt bởi người · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M05-11 — Quyết định phát hành (floor đạt/không) + cập nhật câu hỏi mở Q1–Q3
- **Refs:** REQ-M05-13, AC-M05-03, Q1, Q2
- **Depends:** T-M05-10
- **Files (phạm vi được sửa):** `specs/features/SPEC-M05-subject-sky-person-seg/verification.md`
- **Mô tả:** Báo cáo cho PO: task nào bật áp tự động, task nào "gợi ý"; đề xuất CHG FR-066 nếu cần.
- **Routing:** phân tích: model=opus · effort=high · agent=reviewer; quyết định: model=human (PO + Legal)
- **Test trước:** — (quyết định dựa trên TC-GOLD-SEG-001/002)
- **DoD:**
  - [ ] Biên bản quyết định PO · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M05-12 — Ảnh hưởng tới tương tác khi chạy nền CPU (lập lịch ưu tiên)
- **Refs:** REQ-M05-15, AC-M05-10
- **Depends:** T-M05-06
- **Files (phạm vi được sửa):** `crates/literaw-ai/src/seg/schedule.rs`, `crates/literaw-app/tests/seg_interactive.rs`
- **Mô tả:** Giới hạn luồng A05 khi session đang tương tác (≤ physical_cores − 2), nhường ở biên stage; đo p95 khung khi kéo slider.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-PERF-SEG-002 (p95 khung ≤ 1,1 × baseline)
- **DoD:**
  - [ ] Code + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo
