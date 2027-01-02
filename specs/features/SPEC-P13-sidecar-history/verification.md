---
id: VER-P13
spec: SPEC-P13
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-P13

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-P13-01 | REQ-P13-01, -02, -03 | TC-UNIT-SIDE-007, TC-INT-IO-013 | Một phần: TC-UNIT-SIDE-007 đạt (T-P13-01); TC-INT-IO-013 chưa chạy | `cargo test -p literaw-io --test sidecar_doc` |
| AC-P13-02 | REQ-P13-04 | TC-UNIT-SIDE-008 | Đạt (T-P13-02) | `cargo test -p literaw-io --test sidecar_load` |
| AC-P13-03 | REQ-P13-05 | TC-UNIT-SIDE-002 | Đạt (T-P13-CHG2-02, T-P13-03) | `cargo test -p literaw-io --test sidecar_migrate` |
| AC-P13-04 | REQ-P13-06 | TC-UNIT-SIDE-003 | Một phần: TC-UNIT-SIDE-003 (classify_version/load trả `Newer(99)`, tệp trên đĩa không đổi) đạt (T-P13-03); T-P13-08: mở qua session ở readonly, set/reset → `E_SIDECAR_NEWER` (cả `process_version` mới hơn), tệp không đổi byte, phát `readonly/newer`. Chưa có command `dev_open_image` gọi vào | `cargo test -p literaw-io --test sidecar_migrate`; `cargo test -p literaw-app --test session_sidecar` |
| AC-P13-05 | REQ-P13-07 | TC-UNIT-SIDE-004 | Đạt (T-P13-04): hỏng → `.corrupt-<ts>` giữ nguyên byte, dùng `.bak` hợp lệ; không có `.bak` → default | `cargo test -p literaw-io --test sidecar_load` |
| AC-P13-06 | REQ-P13-08 | TC-UNIT-SIDE-009 | Đạt (T-P13-02) | `cargo test -p literaw-io --test sidecar_load` |
| AC-P13-07 | REQ-P13-09, -10 | TC-UNIT-SIDE-001, TC-INT-IO-002 | Đạt (Linux; Windows `MoveFileExW` qua CI `win-smoke`, 5 điểm × 200) (T-P13-05) | `cargo test -p literaw-io --test sidecar_write --test fault_injection` |
| AC-P13-08 | REQ-P13-11 | TC-UNIT-SIDE-010 | Đạt (T-P13-06): clock giả, ghi tại t=1,0 s; patch 100 ms × 5 s → ghi đầu t=2,0 s, mỗi thay đổi lên đĩa ≤ 2 s (max-wait tính từ thay đổi chưa lưu đầu tiên nên khoảng giữa hai lần ghi là 2,1 s — xem Câu hỏi mở trong PR) | `cargo test -p literaw-io --test sidecar_writer` |
| AC-P13-09 | REQ-P13-12 | TC-INT-IO-016 | Một phần: `flush_all(1 s)` với 3 ảnh đạt ở mức writer (T-P13-06); hook `RunEvent::ExitRequested` trong `main.rs` chỉ kiểm qua CI Windows; T-P13-08: `close_session` flush ≤ 200 ms trước khi giải phóng, lỗi → `E_SIDECAR_WRITE`; chuyển ảnh/thoát qua command chưa có | `cargo test -p literaw-io --test sidecar_writer`; `cargo test -p literaw-app --test session_sidecar` |
| AC-P13-10 | REQ-P13-13 | TC-INT-IO-001 | Đạt (T-P13-06): 8 luồng × 1 000 submit cùng ảnh → JSON hợp lệ = submit cuối | `cargo test -p literaw-io --test sidecar_writer` |
| AC-P13-11 | REQ-P13-14, -24 | TC-INT-IO-004 | Một phần (T-P13-07): thư mục chỉ-đọc (thật, Linux), đĩa đầy và share mất (giả lập) → `unsaved` + lý do, giữ thay đổi trong bộ nhớ, backoff 0,5/1/2/4/8 s rồi mỗi 30 s, ghi lại khi hết lỗi; event `dev://sidecar-state`. T-P13-08: `open_session` chuyển trạng thái lưu thành event của session, `close_session` trả `E_SIDECAR_WRITE`. Chưa nối: command/UI, lưu dự phòng qua UI; chưa thử trên Windows | `cargo test -p literaw-io --test sidecar_retry`; `cargo test -p literaw-app --test sidecar_state` |
| AC-P13-12 | REQ-P13-15 | TC-UNIT-SIDE-011 | Đạt (T-P13-12): `.lock` heartbeat 10 s → `Locked`, 120 s → `Locked`, 130 s → thay khóa; `heartbeat()` gia hạn; `take_over()` chiếm khóa, Drop guard cũ không xóa khóa mới | `cargo test -p literaw-io --test sidecar_lock` |
| AC-P13-13 | REQ-P13-16 | TC-UNIT-SIDE-012 | Một phần: TC-UNIT-SIDE-012 đạt (T-P13-02); cảnh báo `common.sidecar.source_changed` ở UI chưa nối | `cargo test -p literaw-io --test sidecar_load` |
| AC-P13-14 | REQ-P13-17, -18 | TC-UNIT-SIDE-005 | Đạt (T-P13-10) | `cargo test -p literaw-io --test sidecar_history` |
| AC-P13-15 | REQ-P13-19 | TC-UNIT-SIDE-013, TC-INT-IPC-012, TC-UNIT-UI-004 | Một phần: TC-UNIT-SIDE-013 phần ops (T-P13-09) và model-based 500 thao tác lõi History (T-P13-10) đạt; qua session (T-P13-11: model-based set/reset/undo/redo/goto, chưa gồm snapshot restore) đạt; TC-INT-IPC-012 đạt (T-P13-17, chưa gồm snapshot restore); TC-UNIT-UI-004 đạt một phần (store nằm trong test, UI chưa có edit store) | `cargo test -p literaw-io --test sidecar_history`; `cargo test -p literaw-app --test history_session`; `cargo test -p literaw-app --test history_ipc`; `ui/tests/contract/history.model.test.ts` |
| AC-P13-16 | REQ-P13-20 | TC-UNIT-SIDE-005, TC-PERF-SIDE-002 | Một phần: TC-UNIT-SIDE-005 (5 000 patch, ngân sách 16 MB, `persisted(50/0)`) đạt (T-P13-10); TC-PERF-SIDE-002 phần thời gian đạt (T-P13-11: undo/redo qua session p95 = 0,31 ms ≤ 2 ms, 1 000 entry, release, WSL; không nằm trong CI debug); phần đo RAM chỉ có TC-UNIT-SIDE-005 | `cargo test -p literaw-io --test sidecar_history`; `cargo test --release -p literaw-app --test history_session` |
| AC-P13-17 | REQ-P13-21, -22 | TC-UNIT-SIDE-014, TC-E2E-008 | Một phần: TC-UNIT-SIDE-014 đạt (T-P13-14); TC-E2E-008 chưa chạy | `cargo test -p literaw-io --test sidecar_snapshot` |
| AC-P13-18 | REQ-P13-23 | TC-UNIT-SIDE-015 | Đạt ở mức lõi (T-P13-CHG4-01 + T-P13-15: `update_meta` không tạo History, `on_image_renamed` di chuyển sidecar + `.bak`, `on_image_trashed_with`/`on_image_trashed` chuyển sidecar + `.bak` qua handler Recycle Bin); nối IPC `lib_set_rating` ở U02 | `cargo test -p literaw-io --lib meta_lifecycle_tests && cargo test -p literaw-io --test sidecar_doc` |
| AC-P13-19 | REQ-P13-25 | TC-UNIT-SIDE-006, TC-INT-IO-005 | Một phần: TC-UNIT-SIDE-006 đạt (T-P13-05); TC-INT-IO-005 chưa chạy | `cargo test -p literaw-io --test sidecar_write` |
| AC-P13-20 | REQ-P13-26 | TC-UNIT-SIDE-016 | Một phần: proptest migrate không panic (T-P13-CHG2-02), `too_large`/độ sâu 64 (T-P13-02) đạt; fuzz target `sidecar_load` + `apply_ops` và nightly 10 phút đã thêm (T-P13-16), mới `cargo check`, CHƯA chạy fuzz | `.github/workflows/fuzz.yml` |
| AC-P13-21 | NFR-013 | TC-INT-IO-012, TC-PERF-SIDE-001 | Một phần: TC-INT-IO-012 đạt (200/200 sidecar đúng). TC-PERF-SIDE-001 đo trên WSL2 (không phải Tier B): sync 200 mean 2,24 s, p95 4,6 s (ngân sách < 3 s) — chưa đạt p95 | `cargo test -p literaw-io --test sidecar_sync`; `cargo bench -p literaw-io --bench sidecar` |
| AC-P13-22 | NFR-030 | TC-INT-IO-002, TC-E2E-006 | Một phần: TC-INT-IO-002 đạt trên Linux (T-P13-08: kill -9 khi kéo slider, trễ ≤ 2 s + 250 ms dung sai ghi/CI); TC-E2E-006 chưa chạy | `cargo test -p literaw-app --test session_sidecar` |
| AC-P13-23 | REQ-P13-27, -28, -29 | TC-UNIT-SIDE-021, TC-UNIT-SIDE-022 | Đạt ở mức lõi (T-P13-CHG2-01 + T-P13-CHG2-03: `FaceRefResolver` ghép `faceId` → IoU ≥ 0,5 / hòa theo `confidence` → `unbound`, và `legacy:k` trên fixture `v2-faces` & `v1-face-index`, giữ dữ liệu không xóa, hợp lệ schema, không ghi `face_index`/landmark/pixel; chưa nối vào `EditSession` mở ảnh ở `literaw-app`) | `cargo test -p literaw-ai --lib face::matching`; `cargo test -p literaw-io --lib face_ref`; `cargo test -p literaw-io --test sidecar_doc` |
| AC-P13-24 | REQ-P13-30, -31, -32 | TC-UNIT-SIDE-022, TC-UNIT-SIDE-008 | Một phần: TC-UNIT-SIDE-022 đạt (T-P13-CHG2-01); TC-UNIT-SIDE-008 đạt (T-P13-02); `reconcile_maskset_hashes` (REQ-P13-30) đạt ở mức lõi `literaw-io` (giữ edit người dùng, đặt cờ runtime `recomputed`, cập nhật `maskset_hash`; chưa nối vào vòng mở ảnh A03 của `literaw-app`) | `cargo test -p literaw-io --lib face_ref`; `cargo test -p literaw-io --test sidecar_doc --test sidecar_load` |
| AC-P13-25 | REQ-P13-34, -35, -38 | TC-UNIT-SIDE-016, -020, -023, -024 | Đạt (T-P13-CHG2-02; TC-UNIT-SIDE-024 bổ sung ở T-P13-CHG4-01) | `cargo test -p literaw-io --test sidecar_migrate` |
| AC-P13-26 | REQ-P13-36, -37, -39, -40 | TC-UNIT-SIDE-025 | Đạt một phần (T-P13-CHG6-01): còn thiếu 1 entry History/op, thứ tự layer DEC-074, resolve `none` + `warn` cho `context_id` đã gỡ | `cargo test -p literaw-io --test sidecar_migrate` |
| AC-P13-27 | REQ-P13-41, -42 | TC-UNIT-SIDE-026 (đề xuất), TC-INT-BAT (U08) | Một phần: TC-UNIT-SIDE-026 đạt (T-P13-CHG8-01: `apply_batch_patch`, `undo_batch`, round-trip, giữ trường lạ, loader cũ bỏ qua, `edited_after_batch`); TC-INT-BAT (U08) chưa chạy | `cargo test -p literaw-io --lib batch_tests` |
| AC-P13-28 | REQ-P13-43 | TC-UNIT-SIDE-027 (đề xuất) | Chưa chạy | |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-SIDE-007…016 (016 = fuzz, loại F; mở rộng proptest `migrate_v1_to_v2`/`v2_to_v3`), TC-UNIT-SIDE-020 (migrate face_index), -021 (ghép faceId/IoU/unbound), -022 (round-trip v2/v3 + `maskset_hash`), -023 (mở v2/v3 bởi app cũ → readonly), -024 (migrate rating −1 → reject), -025 (heal ≤ 1000 op, retouch nguyên, `context_id`), -026 (`last_batch_id`: round-trip, giữ trường lạ, `edited_after_batch`), TC-INT-IO-016, TC-PERF-SIDE-001…003.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Load + migrate 64 KB p95 | ≤ 5 ms | 0,80 ms (TC-PERF-SIDE-003) | WSL2 (chưa đo Tier B) | Đạt (máy dev) |
| Ghi 1 sidecar p95 | ≤ 15 ms SSD / ≤ 150 ms SMB | 27 ms (64 KB, có `.bak`); SMB chưa đo | WSL2 (chưa đo Tier B) | Chưa đạt |
| Sync 200 sidecar | < 3 s | mean 2,24 s; p95 4,6 s | WSL2 (chưa đo Tier B) | Chưa đạt p95 |
| Autosave debounce / max-wait | 1 s / 2 s | | CI | |
| Mất dữ liệu khi kill -9 | ≤ 2 s (≤ 1 s sau khi dừng) | | Win CI | |
| Undo/redo core p95 | ≤ 2 ms | | Tier B | |
| RAM History | ≤ 16 MB | | CI | |
| Fault injection 5 điểm × 200 | 0 tệp hỏng | | Win + Linux CI | |

## 3. Golden/Ảnh
- Không áp dụng. Snapshot `insta`: fixture v1 + migration: ___.

## 4. i18n / Tooltip / Guide / A11y
- [ ] `common.sidecar.*`, `common.history.*` vi/en  - [ ] tool-leaf `common.history.panel|snapshot_create`, `common.settings.history_persist` đủ 4 trường  - [ ] guide `#tep-literaw-json-la-gi`, `#khoi-phuc-chinh-sua`  - [ ] History panel bàn phím (U0x)

## 5. Hiến chương
- [ ] Điều 1.1, 1.4, 12.1, 13

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-P13-01…10: follow-up về 06 §1.1, 06 §2, NFR-030, FR-181, TC-UNIT-SIDE-004 đã áp dụng (kiểm 2027-01-02, xem §8). Còn lại: DEC-015 (800 ms, "≤ 2 s sau thao tác cuối") và cách đọc AC-P13-08 → CHG-0112 (chờ Tech Lead duyệt).
- V-P13-Q08: kết quả đo/xác nhận từ Q-P13-08 phải ghi vào báo cáo xác minh trước khi Release (xem spec §9).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___

## 8. Rà soát T-P13-18 (2027-01-02)
- Không chạy lại test và không đổi trạng thái AC ở §1: T-P13-18 là tài liệu, không thêm TC nào đạt.
- Đã kiểm: mọi tệp test/bench/workflow được §1 dẫn đều có trong repo (`crates/literaw-io/tests/sidecar_*.rs`, `fault_injection.rs`, `crates/literaw-io/benches/sidecar.rs`, `crates/literaw-app/tests/{session_sidecar,sidecar_state,history_session,history_ipc}.rs`, `.github/workflows/fuzz.yml`, `ui/tests/contract/history.model.test.ts`). Các đích `--lib` (`face::matching`, `face_ref`, `batch_tests`, `meta_lifecycle_tests`) nằm trong mô-đun `src/`.
- Follow-up Q-P13-01/02/03/05/06/07/10 đã áp dụng trong tài liệu; còn DEC-015 và cách đọc AC-P13-08 → CHG-0112.
- RTM: thêm dòng SPEC-P13 ở `docs/03-requirements/04_RTM.md` §5.
