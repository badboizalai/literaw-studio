---
id: TASKS-M06
spec: SPEC-M06
status: Draft
---
# Tasks — SPEC-M06 (Heal / Clone / Xóa vật thể)

Routing SDD §7.2: thuật toán số (Poisson, PatchMatch, tất định) = Sonnet high, riêng remove cổ điển = Opus high (khó, nhiều bất biến); node/cache/IPC/UI = Sonnet medium; fixture/i18n = Haiku; Legal, chấm người, quyết định phát hành = human. **DoD chung:** test trước (TC-ID trong comment); fmt/clippy `-D warnings`; không `unwrap()`; CPU tham chiếu + golden; clean-room (chỉ bài báo, không đọc mã GPL); không log toạ độ/đường dẫn; không ảnh người thật chưa release trong repo; cập nhật tasks/RTM/verification; không sửa spec Approved (đổi P02/P13 → CHG). **Phụ thuộc chặn:** CHG P02/P13 (N04R + section `heal`) trước T-M06-07; Legal (Q2) trước khi bất kỳ model inpaint nào `ship=true`.

```mermaid
flowchart LR
  01-->02
  01-->03-->04
  03-->05-->06
  05-->07
  02-->08
  09-->10
  06-->10
  07-->11
  08-->11-->12-->13
  05-->14
  10-->15
  14-->15
```

## T-M06-01 — Hợp đồng: kiểu `HealOp`/schema section `heal`, validator REQ-M06-16, CHG-006 (P02/P13) đã soạn
- **Refs:** REQ-M06-01, REQ-M06-16, AC-M06-01, contracts/heal.schema.json, contracts/heal_types.rs, Q1
- **Depends:** T-P13-10, T-F04-04
- **Files (phạm vi được sửa):** `crates/literaw-retouch/src/heal/types.rs`, `crates/literaw-retouch/tests/heal_types.rs`, `specs/changes/CHG-*-heal-node-n04r/**`
- **Mô tả:** Kiểu serde+schemars; validator nguyên tử (bán kính, 1 000 ops, 25 % diện tích, mode/engine); CHG-006 (P02 N04R + P13 section `heal`) đã soạn; chờ duyệt.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust; human: Tech Lead duyệt CHG
- **Test trước:** TC-UNIT-HEAL-001 (round-trip, từ chối giới hạn)
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M06-02 — Chọn nguồn tự động tất định
- **Refs:** REQ-M06-03, AC-M06-04
- **Depends:** T-M06-01
- **Files (phạm vi được sửa):** `crates/literaw-retouch/src/heal/source_pick.rs`, `crates/literaw-retouch/tests/heal_source.rs`
- **Mô tả:** 120 ứng viên lưới + 32 ChaCha8 seed blake3(op.id); chi phí vành 0,25r bằng integral image Oklab; loại ngoài ảnh/vùng cấm; tie-break chỉ số; `pick_again` loại offset hiện tại.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-HEAL-003 (trong [2r,6r], tránh protect, so brute-force ≤ 1,2×, tất định)
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M06-03 — Clone + Poisson multigrid CPU f64
- **Refs:** REQ-M06-04, REQ-M06-05, AC-M06-05
- **Depends:** T-M06-01
- **Files (phạm vi được sửa):** `crates/literaw-retouch/src/heal/{clone,poisson}.rs`, `crates/literaw-retouch/tests/heal_poisson.rs`, `crates/literaw-retouch/benches/poisson.rs`
- **Mô tả:** Clone theo công thức; Poisson Dirichlet trên ∂Ω, V-cycle GS đỏ-đen, tol 1e-4 ≤ 20 V-cycle; kết quả theo spike S-M06-2 (tuyến tính vs log).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-HEAL-004 (clone ≤ 1e-6), TC-UNIT-HEAL-005 (khôi phục độ sáng ≤ 1e-3, hội tụ)
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M06-04 — WGSL clone + smoother Poisson đỏ-đen, parity GPU/CPU
- **Refs:** REQ-M06-05, REQ-M06-14, REQ-M06-15, AC-M06-05, AC-M06-11
- **Depends:** T-M06-03, T-P05-16
- **Files (phạm vi được sửa):** `crates/literaw-gpu/src/shaders/heal/{clone,poisson_rb}.wgsl`, `crates/literaw-gpu/src/heal.rs`, `crates/literaw-gpu/tests/heal_parity.rs`
- **Mô tả:** Shader f32; dùng cho preview và L0 khi parity đạt; fallback CPU.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-HEAL-005 (GPU vs CPU ≤ 1e-3 tương đối; ΔE00 max ≤ 0,5)
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M06-05 — Remove cổ điển: pyramid + NNF ngẫu nhiên + EM bỏ phiếu, tất định theo khối
- **Refs:** REQ-M06-06, REQ-M06-14, AC-M06-06
- **Depends:** T-M06-03
- **Files (phạm vi được sửa):** `crates/literaw-retouch/src/heal/inpaint_classic/{pyramid,nnf,vote,mod}.rs`, `crates/literaw-retouch/tests/inpaint_classic.rs`, `crates/literaw-retouch/benches/inpaint_classic.rs`
- **Mô tả:** Clean-room từ Wexler 2007/Barnes 2009; khối 64×64 lịch Jacobi; RNG ChaCha8 seed blake3(op.id‖level‖iter); trait `PatchMatchInpainter` thay được (FTO Q5); báo cáo spike S-M06-3.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-HEAL-006 (1 vs 8 luồng bit-identical), TC-GOLD-HEAL-001 (PSNR ≥ 24 dB, tái dùng patch ≤ 5 %)
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M06-06 — Khớp nhiễu sau remove
- **Refs:** REQ-M06-08, AC-M06-07
- **Depends:** T-M06-05
- **Files (phạm vi được sửa):** `crates/literaw-retouch/src/heal/noise_match.rs`, `crates/literaw-retouch/tests/noise_match.rs`
- **Mô tả:** σ MAD Laplacian trên vành 8 px vs vùng lấp; nhiễu Gauss phụ thuộc tín hiệu seed blake3(op.id).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-INPT-001 (σ trong ±20 %)
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M06-07 — Node N04R + HealPatchCache + chuỗi khóa ROI + ghép tile
- **Refs:** REQ-M06-02, REQ-M06-12, REQ-M06-13, AC-M06-02, AC-M06-03, AC-M06-10
- **Depends:** T-M06-01, T-M06-03, T-M06-05, T-P02-05, T-P10-08, T-P11-11
- **Files (phạm vi được sửa):** `crates/literaw-pipeline/src/nodes/n04r_heal.rs`, `crates/literaw-retouch/src/heal/cache.rs`, `crates/literaw-pipeline/tests/n04r_heal.rs`
- **Mô tả:** Chỉ sau khi CHG-006 được duyệt (liên kết T-P02-CHG6-01, T-P13-CHG6-01). R-tree ROI, khóa chuỗi, LRU 256 MB, ghép vá L0 theo tile (không theo halo), preview = thu nhỏ vá L0.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-HEAL-002 (đếm span cache), TC-UNIT-HEAL-002 (orientation/méo ≤ 0,5 px), TC-INT-HEAL-004 (tile parity ≤ 0,1)
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M06-08 — Engine API `HealEngine` dùng chung R02
- **Refs:** REQ-M06-18, AC-M06-13
- **Depends:** T-M06-02, T-M06-03, T-M06-05
- **Files (phạm vi được sửa):** `crates/literaw-retouch/src/heal/mod.rs`, `crates/literaw-retouch/tests/heal_engine_api.rs`
- **Mô tả:** API thuần, không IPC; bảo đảm cùng kết quả với đường node.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-HEAL-007 (bit-identical với đường IPC)
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M06-09 — Lock inpaint `dev_only` + gate + spike S-M06-1 (ONNX/DirectML)
- **Refs:** REQ-M06-09, AC-M06-07, contracts/models.lock.m06.json, Q2, Q4
- **Depends:** T-M02-01, T-M02-09
- **Files (phạm vi được sửa):** `models/models.lock.json`, `models/LICENSES/{lama-big-places2,migan-places2,literaw-inpaint}/**`, `tools/model-convert/inpaint/**`
- **Mô tả:** Entry YELLOW ship=false; script convert ONNX fp32 (opset 17); đo op hỗ trợ DirectML; không entry YELLOW ship thiếu approval.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust; human: Legal (dataset Places2/FFHQ)
- **Test trước:** TC-INT-INPT-002 (release profile không thấy dev_only)
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M06-10 — Remove AI: ROI, NeutralTransform, suy luận, tinh chi tiết, ghép Poisson, cache AiResultCache
- **Refs:** REQ-M06-07, REQ-M06-09, REQ-M06-10, REQ-M06-12, REQ-M06-14, AC-M06-07, AC-M06-08, AC-M06-11
- **Depends:** T-M06-03, T-M06-05, T-M06-06, T-M06-09, T-M02-10
- **Files (phạm vi được sửa):** `crates/literaw-retouch/src/heal/inpaint_ai.rs`, `crates/literaw-retouch/tests/inpaint_ai.rs`
- **Mô tả:** T_n khả nghịch f32; S ≤ 1024 gốc/đệm, >1024 thu + tinh chi tiết cổ điển; hạ cấp `auto`→classic; khóa đĩa không chứa provider.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-INPT-001 (khả nghịch ≤ 1e-5, đường nối ≤ 1,5), TC-INT-INPT-002 (E_MODEL_REQUIRED, hạ cấp, render từ cache khi thu hồi), TC-INT-AI-004
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M06-11 — IPC `heal_*`, job nền, History, kết quả tạm, hủy
- **Refs:** REQ-M06-11, REQ-M06-15, REQ-M06-19, REQ-M06-20, AC-M06-01, AC-M06-09, AC-M06-14
- **Depends:** T-M06-07, T-M06-08, T-F04-06
- **Files (phạm vi được sửa):** `src-tauri/src/commands/heal.rs`, `src-tauri/tests/heal_ipc.rs`
- **Mô tả:** Command theo contracts/ipc-heal.md; coalesce `heal:<id>`; job://progress; log không toạ độ.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-HEAL-001, TC-INT-HEAL-003 (hủy ≤ 200 ms), TC-INT-HEAL-007 (mạng = 0, log)
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M06-12 — UI công cụ H/C/R, handle nguồn/đích, Visualize Spots, a11y
- **Refs:** REQ-M06-17, REQ-M06-21, AC-M06-12, AC-M06-15
- **Depends:** T-M06-11
- **Files (phạm vi được sửa):** `ui/src/lib/retouch/heal/**`, `ui/src/lib/retouch/heal/*.test.ts`
- **Mô tả:** Svelte 5 runes; handle bàn phím + aria; nhãn Xóa AI theo `heal_engine_status`; Visualize Spots preview-only.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-HEAL-001, TC-INT-HEAL-006
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M06-13 — i18n + tooltip + Sổ hướng dẫn
- **Refs:** REQ-M06-21, §6
- **Depends:** T-M06-12
- **Files (phạm vi được sửa):** `locales/vi.json`, `locales/en.json`, `docs/guide/06-retouch-da.md`, `docs/guide/12-cau-hoi-thuong-gap.md`, `docs/guide/11-phim-tat.md`
- **Mô tả:** Key mới §6 đủ 4 trường, tooltip ≤ 80 ký tự; mục `#visualize-spots`, `#xoa-ai-chua-co`.
- **Routing:** model=haiku · effort=low · agent=i18n-translator
- **Test trước:** pnpm i18n:check (TC-E2E-HEAL-001 dùng key)
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M06-14 — Bộ đánh giá: lỗ tổng hợp + golden + protocol người
- **Refs:** REQ-M06-13, REQ-M06-22, AC-M06-10, AC-M06-16
- **Depends:** T-M06-05
- **Files (phạm vi được sửa):** `crates/literaw-golden/fixtures/heal/**`, `crates/literaw-golden/tests/heal_golden.rs`, `specs/features/SPEC-M06-heal-clone-remove/verification.md`
- **Mô tả:** Ảnh sạch có license (BLK-002) + lỗ đục; 30 ảnh preview/export; protocol mù 3 retoucher × 60 ca; không ảnh người chưa release trong repo.
- **Routing:** model=haiku · effort=medium · agent=test-writer; human: QA + retoucher chấm
- **Test trước:** TC-GOLD-HEAL-001, TC-GOLD-HEAL-002, TC-GOLD-HEAL-003, TC-E2E-HEAL-002
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo

## T-M06-15 — Benchmark Tier A/B/C + quyết định bật mặc định engine
- **Refs:** REQ-M06-22, AC-M06-09, AC-M06-16, §5
- **Depends:** T-M06-10, T-M06-11, T-M06-14
- **Files (phạm vi được sửa):** `crates/literaw-retouch/benches/**`, `specs/features/SPEC-M06-heal-clone-remove/verification.md`
- **Mô tả:** Đo bảng §5 trên máy BLK-007; PO + Imaging Lead quyết định `auto` mặc định theo kết quả đánh giá người và Q2.
- **Routing:** model=human · effort=medium · agent=human: PO + Imaging Lead; Sonnet chạy harness
- **Test trước:** TC-PERF-HEAL-001, TC-PERF-HEAL-002, TC-PERF-HEAL-003, TC-PERF-HEAL-004, TC-PERF-HEAL-005, TC-PERF-INPT-001
- **DoD:**
  - [ ] Code/tài liệu + test xanh · [ ] RTM + verification
- **Trạng thái:** Todo
