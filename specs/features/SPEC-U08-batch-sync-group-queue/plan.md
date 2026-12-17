---
id: PLAN-U08
spec: SPEC-U08
status: Draft
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-U08

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | Đạt (cần Legal) | Mọi xử lý cục bộ; embedding chỉ trong `faces.db` mã hóa DPAPI; không sidecar/log/telemetry; đồng ý trước khi tính (Q-U08-05). |
| 2 Không phá hủy | Đạt | Chỉ ghi sidecar nguyên tử từng tệp; History mỗi ảnh + hoàn tác lô; hàng đợi không ghi đè tệp xuất (chính sách P12). |
| 3 Hiệu năng | Đạt (cần đo) | Sync chỉ ghi sidecar (pool ghi P13); tự đồng bộ ưu tiên thấp, debounce 300 ms; 1 job xuất đồng thời; bench trong CI Windows. |
| 5 i18n | Đạt | Key `batch.*`; ICU plural cho số ảnh. |
| 6 Tooltip & hướng dẫn | Đạt | Tool-leaf 4 trường cho mọi nút/nhóm; anchor guide 10. |
| 7 Rào chắn thẩm mỹ | Đạt | Retouch/liquify mặc định không chọn; `limit(source='sync')`; liquify cần xác nhận (7.4). |
| 8 License | Chặn có điều kiện | Model embedding chưa có — tính năng sau cờ, chỉ bật khi M02 license gate xanh (8.3). |
| 11 A11y | Đạt | Thay thế phím cho kéo-thả; `aria-live` tiến độ. |
| 12.1 Không crash | Đạt | Lỗi từng ảnh vào báo cáo; `queue.json` hỏng → đổi tên `.corrupt` + báo, không crash. |
| 13 SDD | Đạt | Contracts + test trước; command mới qua duyệt (Q-U08-07). |

## 2. Thiết kế
### 2.1 Vị trí mã
```
crates/literaw-pipeline/src/batch/          # (hoặc literaw-core::batch theo 01_REPO_STRUCTURE)
  groups.rs          # CopyGroup → tập path (sinh từ amount-rules L01 + bổ sung crop/masks/liquify)
  clipboard.rs       # SettingsClipboard (snapshot tuyệt đối, canonical)
  sync.rs            # plan_sync() thuần → Vec<(imageId, PatchOps)>; apply qua SidecarWriter P13
  undo.rs            # BatchUndo: lưu inverse ops theo batchId (bộ nhớ + tệp tạm phiên)
  match_ref.rs       # match_plan() thuần: proxy → L*/trung tính → (ΔEV, temp, tint); skip/flag (REQ-U08-28…31)
  autosync.rs        # AutoSync actor: nhận ParamChange(source=ui) từ ảnh chủ → debounce → sync
crates/literaw-ai/src/faces/
  embed.rs           # FaceEmbedder (trait + OrtBackend), căn chỉnh 5 điểm từ landmark M03
  cluster.rs         # agglomerative average-linkage cosine, tất định
  store.rs           # FaceStore: SQLite + DPAPI (CryptProtectData), xóa theo thư mục
crates/literaw-app/src/queue/
  job_queue.rs       # JobQueue: FIFO + ưu tiên kind, 1 export active, pause/resume, persist
  persist.rs         # queue.json ghi nguyên tử, khôi phục khi khởi động
crates/literaw-app/src/commands/batch.rs    # IPC theo contracts/ipc-batch.md
ui/src/lib/batch/
  CopyGroupsDialog.svelte  SyncReportToast.svelte  AutoSyncToggle.svelte  PrimaryBadge.svelte
  faces/{PeoplePanel.svelte, ConsentDialog.svelte, GroupApplyDialog.svelte}
  queue/{QueueView.svelte, QueueRow.svelte, ResumePrompt.svelte}
  store.svelte.ts          # clipboard meta, auto-sync state, queue state (từ event)
```
### 2.2 Chép / Dán / Đồng bộ
- `groups.rs` đọc bảng lớp/nhóm của L01 (`amount-rules.md`, nguồn sinh trong code L01) để mọi lá `DevelopParams` thuộc đúng 1 nhóm; thêm nhóm `crop` (`geometry.crop.*`, `geometry.rotate|flip_*|perspective`), `masks` (danh sách mask không phải cọ, xem `copy-groups.md`), `liquify` (lớp `liquify_face`), `retouch` (recipe/tham số retouch không theo pixel). Test fail nếu có lá chưa phân nhóm hoặc thuộc 2 nhóm.
- `plan_sync(source_params, groups, targets)` thuần: với mỗi đích tạo `PatchOps` (RFC 6902, DEC-013) chỉ trên path đã chọn; retouch → `GuardrailEngine::limit(source=sync, ctx_target)`; liquify → đánh `requires_confirmation`, chỉ đưa vào plan khi `confirmed=true` và ghép được `faceId` (IoU/landmark M03).
- Áp: đi qua `SidecarWriter` P13 (pool 4 luồng, ghi nguyên tử) với cờ `flush_now` để đạt < 3 s/200 ảnh; ảnh đang mở → ParamStore để preview cập nhật; ảnh không mở → `apply_ops` trực tiếp lên sidecar + entry History persisted (P13 REQ-P13-17 phương án ghi History ngoài session).
- `BatchUndo`: lưu `(imageId, paramsVersionAfter, inverseOps)`; hoàn tác chỉ khi `paramsVersion` hiện tại == `paramsVersionAfter` (so sánh tối ưu), ngược lại bỏ qua + báo.
### 2.2b Khớp phơi sáng/WB (FR-136, DEC-150)
- `match_plan(ref_stats, target_stats) -> Result<MatchValues, SkipReason>` thuần, không I/O: `stats` = (mean L\* cắt 5 % trọng số tâm, ước lượng trung tính) tính từ proxy ≤ 0,5 MP của N07 (tuyến tính, sau WB+exposure, trước tone/DRT) lấy từ cache preview; ΔEV bằng chia đôi 24 vòng cố định (tất định, không float-reduce song song); (temp, tint) bằng Newton ≤ 8 vòng gọi `resolve`/`inverse` của P05 (REQ-P05-02/03), khởi tạo từ auto WB P05 (T-P05-20). Không model mới, không GPU bắt buộc (GPU chỉ dùng để render proxy, đã khớp CPU theo MT-1).
- Áp: sinh `PatchOps` chỉ cho `exposure.ev`, `wb.mode`, `wb.temp_k`, `wb.tint` rồi đi qua cùng `apply.rs`/`BatchUndo` của sync (một entry `match_exposure_wb` mỗi ảnh, `batchId`); job `kind:'batch.match'` ưu tiên như `batch.sync`.
- Ảnh không giải được (cháy, ngoài biên, không trung tính) → `skipped[]`, không ghi.

### 2.3 Tự đồng bộ
Actor nhận `dev://params-changed{source:'ui'}` của ảnh chủ, gom path thay đổi trong cửa sổ 300 ms (latest-wins), lọc theo nhóm bật (mặc định = nhóm chép gần nhất trừ crop/masks/liquify/heal), gửi job `batch.sync` ưu tiên thấp (`kind:'batch.autosync'` không hiện trong hàng đợi, chỉ chỉ báo trên thanh trạng thái). Không lan khi `source ∈ {undo, preset?}` — preset trên ảnh chủ **có** lan (tham số kết quả), undo/redo **không**.
### 2.4 Nhóm theo người
1. Đảm bảo `FaceSet` (M03, dùng cache `AiResultCache`) cho mỗi ảnh; 2. căn chỉnh mặt 112×112 bằng similarity transform từ 5 điểm landmark; 3. embedding L2-normalized (model theo Q-U08-04, khai trong `models.lock.json`, task `face_embed`); 4. gom: agglomerative average-linkage trên khoảng cách cosine, ngưỡng `τ` hiệu chỉnh trên tập dev (lưu trong manifest model), sắp thứ tự đầu vào theo `imageId` + `faceId` để tất định; 5. mặt chính theo REQ-U08-16; 6. ghi `FaceStore` (embedding f32 mã hóa DPAPI theo bản ghi, ảnh cắt 96 px WebP mã hóa); sửa tay lưu dạng ràng buộc must-link/cannot-link, áp khi gom lại. GPU qua `InferenceService` M02 (batch 32, ưu tiên thấp), CPU fallback.
### 2.5 Hàng đợi
`JobQueue` bao quanh `JobRegistry` F04: mỗi mục `QueuedJob{jobId, kind, state, createdAt, payload}`; scheduler: `batch.sync` > `export.batch`; tối đa 1 export `running`. Pause = `CancellationToken` cấp ảnh (P12 T-P12-11 hỗ trợ hủy ảnh đang dở) + cờ không lấy ảnh mới; resume = tạo lại job P12 với danh sách ảnh còn lại và snapshot đã lưu (P12 nhận `paramsSnapshot` thay vì đọc sidecar — cần mở rộng `exp_start`, ghi trong Q-U08-07). Persist sau mỗi thay đổi trạng thái và mỗi 10 ảnh xong (ghi nguyên tử, ≤ 5 ms).

## 3. Contracts
- `contracts/copy-groups.md`, `batch_types.rs`, `ipc-batch.md`, `queue.schema.json`, `face-grouping.md`.
- Thay đổi hợp đồng ngoài spec: 05_API_CONTRACTS §10 (thay `batch_apply_params`/`batch_auto_group`), mở rộng `exp_start{paramsSnapshot?}` (P12, REQ-P12-29/-30 — đã áp CHG-008), `meta.last_batch_id` (P13, REQ-P13-41/-42 — đã áp CHG-008), task `face_embed` trong lock model (M02/F00) — tất cả qua CHG sau khi Tech Lead duyệt (Q-U08-02, Q-U08-07).

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit (Rust/TS) | phân nhóm path đủ & duy nhất, plan_sync bit-identical ngoài nhóm, cờ tính năng/ẩn mục, sửa tay nhóm người, scheduler hàng đợi, store UI + i18n, `match_plan` (đơn điệu, tất định, skip) | TC-UNIT-BAT-001…007 |
| Integration (Rust) | dán có lỗi từng ảnh, hoàn tác lô, guardrail, liquify xác nhận, tự đồng bộ, đồng ý + mã hóa faces.db, xóa dữ liệu, gom tất định + F1, retouch theo nhóm, pause/resume/cancel, crash-resume, log sạch, khớp phơi sáng/WB (độ chính xác, skip, hoàn tác) | TC-INT-BAT-001…015 |
| Perf (Windows Tier B) | sync 200, tự đồng bộ, gom 300, retouch 100 → xuất, xuất 100 × 24MP + RAM, khớp 200 ảnh | TC-PERF-BAT-001…006 |
| E2E (Playwright + tauri-driver) | luồng 200 ảnh (TC-E2E-005), ảnh chủ, ẩn/hiện nhóm người, đồng ý, hàng đợi, crash-resume, bàn phím/NVDA, offline, Unicode | TC-E2E-005, TC-E2E-BAT-001…007, TC-E2E-016, TC-E2E-018, TC-E2E-021 |
| Dữ liệu | FACE-GROUP-300 (có release, nhãn người, Monk), BATCH-200 (200 RAW cùng buổi, 24MP), BATCH-MATCH-20 (20 RAW lệch phơi sáng/WB, có ảnh cháy/quá tối/đơn sắc) — theo 07_TEST_DATA_MANAGEMENT | — |

## 5. Rollout
- S7: chép/dán/đồng bộ + hoàn tác lô + hàng đợi (Must, MVP) — không phụ thuộc AI.
- S8: khớp phơi sáng/WB (FR-136, T-U08-16/17; phụ thuộc P05 T-P05-05/06/20); tự đồng bộ; retouch theo nhóm (không cần nhóm người: chọn tay); E2E 200 ảnh + bench.
- S8 (có điều kiện): nhóm theo người sau cờ `batch-face-group`; bật chỉ khi Q-U08-04 và Q-U08-05 đóng; nếu không → phát hành 1.0 với cờ tắt, mục ẩn (REQ-U08-12).
- `queue.json` có `schema_version`; bản cũ không có tệp → hàng đợi rỗng.

## 6. Rủi ro
- Khớp dùng mean L\* trên proxy trước tone/DRT: slider tone đã chỉnh riêng từng ảnh có thể làm ảnh cuối lệch cảm nhận dù L\* đo khớp → AC đo trên render sau khi áp (REQ-U08-31); ngưỡng/khung đo chốt ở Q-U08-10.
- Sync 200 < 3 s trên HDD/SMB không đạt → ngân sách chỉ cam kết SSD (NFR-013), báo tiến độ trên ổ chậm.
- History ngoài session cho ảnh không mở làm sidecar phình → gộp entry lô (`sync_batch`) khi > 50 lô/ảnh (P13 coalesce).
- Embedding/ảnh cắt bị lộ qua bản sao lưu `%LOCALAPPDATA%` → DPAPI gắn tài khoản Windows; ghi chú trong guide FAQ.
- Pause hủy ảnh đang dở làm mất ≤ (số luồng P12) ảnh công việc — chấp nhận để đạt ≤ 2 s.
