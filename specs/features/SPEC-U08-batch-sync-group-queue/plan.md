---
id: PLAN-U08
spec: SPEC-U08
status: Approved
version: 0.3
---
# Kế hoạch kỹ thuật — SPEC-U08

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | Đạt | Mọi xử lý cục bộ; v1 không tính, không lưu dữ liệu khuôn mặt cho việc gom nhóm. v1.x cần Legal (Q-14). |
| 2 Không phá hủy | Đạt | Chỉ ghi sidecar nguyên tử từng tệp; History mỗi ảnh + hoàn tác lô; mask cọ của ảnh đích không bị xóa; hàng đợi không ghi đè tệp xuất (chính sách P12). |
| 3 Hiệu năng | Đạt (cần đo) | Sync chỉ ghi sidecar (≤ 4 luồng); tự đồng bộ ưu tiên thấp, debounce 300 ms; 1 job xuất đồng thời; bench trong CI Windows. |
| 5 i18n | Đạt | Key `batch.*`; ICU plural cho số ảnh. |
| 6 Tooltip & hướng dẫn | Đạt | Tool-leaf 4 trường cho mọi nút/nhóm; anchor guide 10. |
| 7 Rào chắn thẩm mỹ | Đạt | Retouch/liquify mặc định không chọn; `limit(LimitSource::Sync)`; liquify cần xác nhận và chỉ áp khi không mơ hồ mặt (7.4). |
| 8 License | Đạt | Không thêm model hay dependency ở v1. |
| 11 A11y | Đạt | Thay thế phím cho kéo-thả; `aria-live` tiến độ. |
| 12.1 Không crash | Đạt | Lỗi từng ảnh vào báo cáo; `queue.json` hỏng → đổi tên `.corrupt-<ts>` + báo, không crash. |
| 13 SDD | Đạt | Contracts + test trước; command nằm trong 05_API_CONTRACTS §10 (CHG-008). |

## 2. Thiết kế
### 2.1 Vị trí mã
`literaw-pipeline` không tồn tại. Đồ thị crate (`tools/check-crate-graph.sh`) chỉ cho `literaw-app` dùng cả `literaw-preset`, `literaw-io` và `literaw-core`, nên phần batch nằm trong `literaw-app`, các hàm `plan`/`match` vẫn thuần để test không cần Tauri.
```
crates/literaw-app/src/batch/
  mod.rs             # kiểu hợp đồng, MAX_TARGETS, MAX_REPORT_ITEMS
  groups.rs          # copy_group_of(path): rule_of của L01 + crop/masks/retouch/liquify
  plan.rs            # SettingsClipboard, plan_sync() thuần → PatchOp[] + SkipItem[]
  masks.rs           # lọc mask chép được, trộn với mask giữ lại của ảnh đích
  apply.rs           # áp lô qua apply_batch_patch / EditSession, SyncReport, undo lô
  autosync.rs        # debounce 300 ms, lọc path, một lô mỗi lần lan
  match_ref.rs       # match_plan() thuần: proxy → L*/trung tính → (ΔEV, temp, tint); skip
  retouch.rs         # nhóm retouch + hệ số + limit() (T-U08-08), liquify (T-U08-18)
crates/literaw-app/src/queue/{mod.rs,persist.rs}   # JobQueue, queue.json
crates/literaw-app/src/commands/{batch.rs,queue.rs}
ui/src/lib/batch/
  CopyGroupsDialog.svelte  MatchDialog.svelte  LiquifyConfirm.svelte  SyncReportToast.svelte
  AutoSyncToggle.svelte  PrimaryBadge.svelte  store.svelte.ts
  queue/{QueueView.svelte, QueueRow.svelte, ResumePrompt.svelte}
```
v1.x: `crates/literaw-ai/src/faces/{embed,cluster,store}.rs`, `ui/src/lib/batch/faces/`.

### 2.2 Chép / Dán / Đồng bộ
- `copy_group_of(path)` gọi `literaw_preset::rule_of`; lá lớp `never` được phân tiếp theo `copy-groups.md`. Test đi qua `params_schema()` và fail nếu có lá chưa phân loại.
- `plan_sync(source, groups, target)` thuần: so từng path đã chọn với tham số ảnh đích, sinh `PatchOp` (`literaw_io::sidecar`, có `old`) chỉ cho path khác nhau. Patch rỗng ⇒ ảnh tính `ok`, không gọi `apply_batch_patch` (hàm này từ chối patch rỗng).
- Áp cho ảnh không mở: `apply_batch_patch(writer, image, source, patch, batch_id)` đã merge — một lần ghi nguyên tử gồm params, `meta.last_batch_id`, một entry History. Chạy ≤ 4 luồng (`WRITER_IO_THREADS`). Kiểm khóa mềm (`FileSoftLock`) trước khi ghi vì `apply_batch_patch` không kiểm.
- Áp cho ảnh đang mở: thêm `EditSession::apply_batch(patch, batch_id)`; session ghi entry cùng `label_key`/`batch_id` và `meta.last_batch_id`, rồi flush. Không gọi `apply_batch_patch` lên sidecar của session đang mở vì lần autosave sau sẽ ghi đè.
- Ánh xạ lỗi: `SidecarError::Newer` → `newer_schema`; `Write(PermissionDenied | ReadOnlyFilesystem)` → `readonly`; khóa do phiên khác giữ → `locked`; còn lại → `failed` với `E_SIDECAR_WRITE`/`E_SIDECAR_CORRUPT`/`E_NOT_FOUND`.
- Hoàn tác lô: giữ `batchId → [imageId]` trong phiên, gọi `undo_batch` từng ảnh (đã kiểm `last_batch_id` và đầu History); ảnh đang mở đi qua session. `NotInBatch` ở ảnh đã tính `ok` không ghi ⇒ bỏ qua im lặng.
- `batchId` = `jobId`, nên không cần crate ULID.

### 2.2b Khớp phơi sáng/WB (FR-136, DEC-150)
- Proxy: giải mã half-size rồi thu nhỏ ≤ 0,5 MP, chạy N05–N07 bằng đường CPU tham chiếu trên mọi máy. Không dùng frame preview GPU: sai khác GPU/CPU trong ngưỡng MT-1 vẫn làm giá trị ghi ra khác bit. Xử lý theo luồng ảnh, chỉ giữ thống kê, không giữ 200 proxy trong RAM.
- Mặt nạ cắt lấy trên dữ liệu cảm biến đã chuẩn hóa, trước WB, nên không đổi khi `ev` đổi.
- `match_plan(ref_stats, target_stats) -> Result<MatchValues, SkipReason>` thuần, không I/O. WB trước: hàm auto WB của P05 (T-P05-20) cho trung tính, `temp_tint_from_multipliers` (đã merge, trả cờ `converged`) cho `temp_k`/`tint`; U08 không viết lại Newton. Sau đó ΔEV bằng chia đôi 24 vòng trên thống kê đã áp WB mới. Cộng theo thứ tự cố định, không cộng song song số thực.
- Áp: sinh `PatchOp` cho `exposure.ev`, `wb.*` rồi đi qua `apply.rs`; `kind:'batch.match'`.

### 2.3 Tự đồng bộ
Nghe `ParamChange` của `EditSession` ảnh chủ (event `dev://params-changed` không mang path), gom path trong cửa sổ 300 ms (latest-wins), lọc theo nhóm bật (nhóm chép gần nhất trừ `crop`, `crop_aspect`, `masks`, `retouch`, `liquify`), rồi áp một lô `batch.autosync` ưu tiên thấp. Lan khi `ChangeSource ∈ {Ui, Preset, Auto, Reset}`; không lan `Undo`, `Redo`, `Snapshot`.

### 2.4 Nhóm theo người — hoãn v1.x
Thiết kế ở `contracts/face-grouping.md`. v1 không có mã, command hay UI nào cho phần này.

### 2.5 Retouch và liquify hàng loạt
Theo "Quy tắc retouch và liquify" của `copy-groups.md`. Cần `FaceSet` (M03, `AiResultCache`) của ảnh đích, `LimitSource::Sync` của R06 và kiểu lớp của R01–R05. Các spec R0x còn `Draft`: khi chúng được duyệt mà kiểu lớp khác bảng nhóm thì mở CHG sửa `copy-groups.md` trước khi làm T-U08-08/-18.

### 2.6 Hàng đợi
`JobQueue` bao quanh `JobRegistry` F04 và gọi lõi job P12 trong cùng tiến trình với `(seq, imageId, params)`; tối đa 1 export `running`, `batch.*` chạy ngay trên hàng riêng tuần tự. `JobRegistry` đã merge xóa job khi kết thúc và chỉ xếp theo thứ tự thêm, nên T-U08-13 mở rộng `ipc/jobs.rs`: đổi thứ tự `queued`, và `JobQueue` tự giữ job đã xong của phiên để xem lỗi/thử lại. Pause/resume dùng điểm dừng REQ-P12-30. Persist sau mỗi thay đổi trạng thái và sau **mỗi ảnh xong** (không gộp 10 ảnh: gộp sẽ xuất lại ảnh đã xong sau crash, trái REQ-U08-23). Khi tiếp tục sau crash, ảnh được tìm lại bằng `index.db`; không còn ⇒ `E_NOT_FOUND` cho ảnh đó.

## 3. Contracts
- `contracts/copy-groups.md`, `batch_types.rs`, `ipc-batch.md`, `queue.schema.json`; `face-grouping.md` (v1.x).
- Ngoài spec, đã áp ở CHG-008: 05_API_CONTRACTS §10, `exp_start{paramsSnapshot?}` (REQ-P12-29/-30), `meta.last_batch_id` (REQ-P13-41/-42), `JobKind` (F04). CHG-0065 không sửa spec Approved nào.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit (Rust/TS) | phân nhóm path đủ & duy nhất, plan_sync bit-identical ngoài nhóm, mục người bị ẩn, scheduler hàng đợi, store UI + i18n, `match_plan` (đơn điệu, tất định, skip) | TC-UNIT-BAT-001…003, -005…007 |
| Integration (Rust) | dán có lỗi từng ảnh, hoàn tác lô, guardrail, liquify xác nhận, tự đồng bộ, retouch có hệ số, pause/resume/cancel, crash-resume, log sạch, khớp phơi sáng/WB | TC-INT-BAT-001…006, -010…015 |
| Perf (Windows Tier B) | sync 200, tự đồng bộ, retouch 100 → xuất, xuất 100 × 24MP + RAM, khớp 200 ảnh | TC-PERF-BAT-001, -002, -004…006 |
| E2E (Playwright + tauri-driver) | luồng 200 ảnh (TC-E2E-005), ảnh chủ, mục người ẩn, hàng đợi, crash-resume, khớp, bàn phím/NVDA, offline, Unicode | TC-E2E-005, TC-E2E-BAT-001…003, -005…008, TC-E2E-016, TC-E2E-018, TC-E2E-021 |
| v1.x | gom nhóm, đồng ý, mã hóa, xóa dữ liệu | TC-UNIT-BAT-004, TC-INT-BAT-007…009, TC-PERF-BAT-003, TC-E2E-BAT-004 |
| Dữ liệu | BATCH-200 (200 RAW cùng buổi, 24MP), BATCH-MATCH-20 (20 RAW lệch phơi sáng/WB, có ảnh cháy/quá tối/đơn sắc) — theo 07_TEST_DATA_MANAGEMENT | — |

## 5. Rollout
1. Chép/dán/đồng bộ + hoàn tác lô, rồi tự đồng bộ (T-U08-01…07): không chờ AI hay spec R0x.
2. Hàng đợi (T-U08-13/-14) khi P12 xong T-P12-11/-12/-CHG8-01; khớp phơi sáng/WB (T-U08-16/-17) khi P05 xong T-P05-06/-20.
3. Retouch và liquify (T-U08-08/-18) khi R01–R06 được duyệt và xong; trước đó hai nhóm ẩn.
4. v1.x: nhóm theo người, sau CHG xác nhận model và Legal.

`queue.json` có `schema_version`; không có tệp → hàng đợi rỗng; phiên bản mới hơn → không chạy, báo người dùng.

## 6. Rủi ro
- Khớp dùng mean L\* trước tone/DRT: ảnh đã chỉnh tone riêng có thể vẫn trông lệch dù L\* đo khớp; tooltip/guide nêu nên khớp trước khi chỉnh tone.
- Ngân sách khớp 200 ảnh ≤ 20 s gồm giải mã RAW, chưa đo → T-U08-16 đo; không đạt thì mở CHG.
- Sync 200 < 3 s trên HDD/SMB không đạt → ngân sách chỉ cam kết SSD (NFR-013), báo tiến độ trên ổ chậm.
- Lô trên ảnh đang ở giữa chuỗi hoàn tác cắt nhánh làm lại (hành vi của `apply_batch_patch`), giống một chỉnh sửa thường.
- Pause hủy ảnh đang dở làm mất ≤ (số luồng P12) ảnh công việc — chấp nhận để đạt ≤ 2 s.
