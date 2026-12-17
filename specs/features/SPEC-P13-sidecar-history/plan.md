---
id: PLAN-P13
spec: SPEC-P13
status: Draft
version: 0.4
---

# Kế hoạch kỹ thuật — SPEC-P13

## 1. Kiểm tra hiến chương
| Điều | Đáp ứng |
|---|---|
| 1.1 Non-destructive | Chỉ ghi tệp `*.literaw.json` (+ `.bak`, `.lock`, tmp ẩn); audit không mở ảnh gốc ở chế độ ghi (TC-UNIT-IO-003). |
| 1.4 Không lộ đường dẫn | Sidecar chỉ basename; log dùng `PathField` (F06); `.lock` chỉ hash tên máy. |
| 12.1 Không crash/mất dữ liệu | Ghi nguyên tử, `.bak`, `.corrupt-<ts>`, retry, readonly thay vì ghi đè bản mới; fuzz loader. |
| 13 SDD | Schema + fixture + migration policy là contract trước code. |

## 2. Thiết kế
### 2.1 Vị trí mã
```
crates/literaw-io/src/sidecar/
  doc.rs        # SidecarDoc: raw Value + typed view; merge typed → raw khi ghi
  load.rs       # đọc (≤ 8 MB, depth ≤ 64), parse, migrate, tách trường lạ params, validate/kẹp, phục hồi
  migrate.rs    # MIGRATIONS chain (migrations.md)
  write.rs      # SidecarWriter actor + write_atomic + autosave timers + retry/backoff + fallback dir
  lock.rs       # SoftLock .lock + heartbeat
  history.rs    # History (RFC 6902 + old), coalesce, bytes budget, persisted(n)
  snapshot.rs   # Snapshot CRUD
  schema.rs     # sinh sidecar.schema.json (schemars) + tham chiếu params schema
crates/literaw-app/src/session/history_commands.rs   # dev_undo/redo/history_*/snapshot_*/save_sidecar
ui/src/lib/history/                                   # store History panel, đồng bộ qua event
```

### 2.2 Nạp (load)
1. `sidecar_path(image)`; nếu không tồn tại → kiểm thư mục dự phòng theo `fast_hash` (REQ-P13-24) → không có → `Fresh(defaults_for(kind))`.
2. Kiểm `.lock` (REQ-P13-15) → `Locked` nếu còn sống.
3. Đọc ≤ 8 MB; `serde_json` với giới hạn độ sâu (`serde_stacker` không cần — tự kiểm depth bằng `serde_json::Deserializer::disable_recursion_limit` **không** bật; mặc định 128 → kiểm 64 bằng bước duyệt sau parse). Lỗi parse → nhánh phục hồi.
4. `schema_version` > CURRENT → `ReadOnlyNewer` (parse best-effort phần params bằng loader lenient).
5. `migrate_to_current(Value)`; lỗi → readonly + `E_SIDECAR_CORRUPT{reason:'migration'}` (không đổi tên tệp).
6. Tách trường lạ: duyệt `params` theo schema P02 (đã biết path lá) → path lạ đưa vào `unknown_param_paths` (giữ ở `raw`), phần biết → `from_sparse_json` **lenient** (kẹp ngoài khoảng, bỏ sai kiểu → default, ghi `LoadWarning`) — REQ-P13-08.
7. Validate phần còn lại theo `sidecar.schema.json` (jsonschema, chỉ trong debug/test; release dùng typed deserialize để nhanh — giống ngữ nghĩa nhờ test đối chiếu).
8. So `source.fast_hash` với ảnh → `SourceChanged` warning (REQ-P13-16).
9. Nhánh phục hồi (REQ-P13-07): đổi tên tệp hỏng → `.corrupt-<ts>`; thử `.bak` qua cùng pipeline; thất bại → default. Thông báo qua `E_SIDECAR_CORRUPT{recovered}` dạng toast (không chặn mở ảnh).

### 2.3 Ghi & autosave
- `SidecarWriter` = 1 tokio task điều phối + pool I/O 4 luồng (`spawn_blocking` có semaphore 4). Trạng thái theo path: `{latest: Arc<SidecarSnapshotBytes>, first_dirty_at, last_change_at, written_hash, wrote_in_session, retry_idx}`.
- Timer: ghi khi `now - last_change ≥ 1 s` **hoặc** `now - first_dirty ≥ 2 s` (REQ-P13-11). Bỏ qua nếu blake3 bytes = bản đã ghi.
- Serialize: typed → merge vào `raw` (chỉ path biết; masks/retouch ở gốc tài liệu) → `serde_json::to_writer_pretty` (indent 2) + `\n`; key giữ thứ tự gốc (`serde_json` feature `preserve_order` — cần `indexmap`, MIT/Apache) để diff thân thiện.
- `write_atomic` như contracts; Windows: `MoveFileExW` qua crate `windows` (MIT/Apache, đã có trong cây Tauri) với `MOVEFILE_REPLACE_EXISTING|MOVEFILE_WRITE_THROUGH`.
- `.bak` lần đầu mỗi phiên (REQ-P13-10).
- Thất bại: phân loại `ErrorKind` (PermissionDenied/StorageFull/NotFound share mất) → backoff 0,5→8 s; sau 5 lần → state `unsaved` + toast; tiếp tục thử mỗi 30 s; người dùng chọn "lưu dự phòng" → ghi `%LOCALAPPDATA%/LiteRAW/sidecars/<fast_hash>.literaw.json`.
- Flush đồng bộ (`dev_close_image`, chuyển ảnh, `on_exit` của Tauri `RunEvent::ExitRequested`): `flush(path, 200 ms)` / `flush_all(1 s)`.
- Meta-only update (U02) không cần session: writer nạp doc (cache LRU 64 doc), áp closure, ghi theo policy Autosave.

### 2.4 History
- Nhận `ParamChange` (P02) qua channel → `before/after` sparse → sinh ops: path trong after không trong before → `add`; có cả hai khác nhau → `replace{old}`; chỉ trong before → `remove{old}`. Tiền tố path `/params/…` (hoặc `/masks/…`, `/retouch/…` theo ánh xạ Q-P13-04).
- Coalesce: entry đầu (head == len) cùng `coalesce_key` (hoặc cùng tập path) và `now - last_update ≤ 800 ms` → cập nhật `value` các op; nếu mọi op có `value == old` → bỏ entry.
- Undo: lấy ops entry head, đảo (`inverse`) theo thứ tự ngược, `apply_ops(verify_old=true)` lên Value tài liệu → `from_sparse_json` → `ParamStore::replace_all(source=Undo)`; head−1. Redo tương tự. Goto = lặp undo/redo (≤ 1 000 bước, mỗi bước O(ops)).
- Nhánh: record khi head < len → cắt bỏ redo tail.
- Bộ nhớ: `approx_bytes` = kích thước JSON ops; vượt 16 MB → pop_front (giữ ≥ 1 000 nếu nhỏ hơn ngân sách).
- Lưu: `persisted(n)` lấy n entry cuối quanh head (ưu tiên giữ head và tối đa n/2 redo).
- Phát `dev://history-changed` sau mỗi record/undo/redo/goto.

### 2.5 Snapshot
CRUD trên `Vec<Snapshot>`; `state` = sparse params + masks + retouch hiện tại; restore = `ParamStore::replace_all(source=Snapshot)` → History record entry `common.history.snapshot_restore` (ops = diff đầy đủ) → undo được.

### 2.5b Tham chiếu AI, heal, meta mới, lô (CHG-002/004/006/008)
- **Schema v3** (`SIDECAR_SCHEMA_VERSION` 3): chuỗi `migrate_v1_to_v2` (face_index → `face_ref` `legacy:k`, `face_parsing` → `face_parts`, `rating -1` → `0` + `reject`) rồi `migrate_v2_to_v3` (`heal` rỗng, `meta.context_id` null, làm tròn tham số retouch); tệp v1/v2 giữ nguyên tới thay đổi đầu tiên, `.bak` giữ bản cũ (migrations.md §6).
- **`FaceRefResolver`**: ghép `faceId` → IoU ≥ 0,5 (hoà → `confidence`) → `unbound` (REQ-P13-29); `legacy:k` ghép theo chỉ số FaceSet hiện tại nếu `k < n_faces`. Phối hợp M03 (T-M03-08) và M04 (T-M04-10).
- **`maskset_hash`**: không khớp `AiResultCache` → tính lại nền (A03), giữ edit người dùng (REQ-P13-30). Sidecar không chứa pixel mask AI / landmark.
- **Heal**: section `heal` ngang hàng `params/masks/retouch`; `json_pointer` thêm `/heal`; 1 entry History/op, ≤ 1000 op.
- **Lô (U08)**: `apply_batch_patch` ghi params + `meta.last_batch_id` + 1 entry History (`batch_id`) trong một lần ghi nguyên tử, không qua `update_meta`; `undo_batch` chỉ khôi phục ảnh có `last_batch_id` khớp.

### 2.6 Phương án đã cân nhắc
| Phương án | Lý do không chọn |
|---|---|
| Lưu toàn bộ params mỗi history entry | Sidecar phình to; 06 §2 đã chọn RFC 6902 + `old`. |
| Ghi trực tiếp đè tệp | Vi phạm NFR-029. |
| SQLite là nơi lưu edit | Trái ADR-007. |
| Journal append-only (WAL) cạnh sidecar | Tăng số tệp; giữ làm phương án nếu Q-P13-02 yêu cầu ≤ 1 s tuyệt đối. |
| `notify`/watch sidecar để đồng bộ hai chiều | Ngoài phạm vi; FS watcher thuộc U02 (thông báo sidecar đổi ngoài app → hỏi tải lại). |

## 3. Crates (BOM §16)
| Crate | License | BOM | Ghi chú |
|---|---|---|---|
| `serde`, `schemars`, `jsonschema` (dev/test + debug validate) | MIT/Apache | #16 | |
| `serde_json` (+ `preserve_order` → `indexmap`) | MIT/Apache | ngoài BOM (Q chung F06/P02) | |
| `blake3` | CC0/Apache-2.0 | ngoài BOM | bỏ ghi trùng |
| `tokio`, `thiserror`, `uuid` (v4, instance id), `time` | MIT/Apache | ngoài BOM | |
| `windows` (MoveFileExW, FILE_ATTRIBUTE_HIDDEN) | MIT/Apache | ngoài BOM (phụ thuộc bắc cầu của Tauri) | |
| `trash` (Recycle Bin, FR-018) | MIT | ngoài BOM | dùng chung U02 |
| Dev: `proptest`, `insta`, `criterion`, `cargo-fuzz` | MIT/Apache | #17 | |

## 4. Contracts
`sidecar.schema.json`, `sidecar_types.rs`, `migrations.md`, `fixtures/v1-minimal.literaw.json`, `fixtures/v1-full.literaw.json` (đã validate bằng jsonschema 2020-12 cùng params schema P02).

## 5. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit | sidecar_path Unicode/long; load nhánh (fresh/loaded/newer/corrupt+bak/locked/fallback); kẹp; source changed; meta; snapshot limit | TC-UNIT-SIDE-003, -004, -006, -009, -011, -012, -014, -015 |
| Snapshot (insta) | fixture v1 → doc; migration chain; serialize ổn định (thứ tự key) | TC-UNIT-SIDE-002, -007, -008 |
| Property (proptest) | round-trip load/save; History model-based 500 thao tác vs mô hình Vec<State>; `undo∘redo = id`; coalesce; inverse(inverse(op)) = op | TC-UNIT-SIDE-005, -013 |
| Fault injection | kill/hỏng tại 5 điểm ghi × 200 (process con + `LITERAW_FAULT_POINT`); tệp tạm mồ côi | TC-UNIT-SIDE-001, TC-INT-IO-002 |
| Integration | 8 luồng cùng ảnh; read-only dir/SMB ngắt/đĩa đầy (VHD nhỏ trên Windows CI); 200 sidecar sync; di chuyển thư mục sang máy khác; thoát app flush | TC-INT-IO-001, -004, -005, -012, -013, -016 |
| IPC model-based | 500 thao tác undo/redo qua IPC khớp store UI | TC-INT-IPC-012, TC-UNIT-UI-004 |
| Fuzz | loader (`load_from_bytes`) + `apply_ops` | TC-UNIT-SIDE-016 |
| Perf | load 64 KB; ghi SSD/SMB; undo; RAM history | TC-PERF-SIDE-001…003 |
| E2E | crash recovery, undo/redo/về ảnh gốc | TC-E2E-006, TC-E2E-008 |
| Non-destructive | hash ảnh gốc trước/sau | TC-INT-IO-003, TC-UNIT-IO-003 |

## 6. Rollout
- S2: T-P13-01…10 (schema, load, write, autosave, history cơ bản) — đủ cho Develop MVP.
- S3: T-P13-11…18 (lock, fallback, snapshot, meta API, fuzz, perf, IPC model-based).
- Cài đặt mới (U09): `sidecar.history_persist` (0–200, mặc định 50), `sidecar.fallback_enabled` (mặc định bật hỏi).

## 7. Rủi ro & spike
| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| AV/OneDrive khóa tệp khi rename | Cao (Windows) | retry ngắn + backoff; test trên windows-latest với Defender bật |
| `MOVEFILE_WRITE_THROUGH` chậm trên SMB | TB | đo; ngân sách SMB 150 ms |
| History lệch trạng thái khi patch ngoài History (vd. mask_* chưa nối) | TB | `apply_ops(verify_old)` phát hiện lệch → rebuild history (cắt) + `warn` |
| Fixture lỗi thời khi P02 đổi schema | TB | CI validate fixture với schema sinh |

## 3. Contracts — ánh xạ template
Xem mục «4. Contracts» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.

## 4. Chiến lược kiểm thử — ánh xạ template
Xem mục «5. Chiến lược kiểm thử» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.

## 5. Rollout — ánh xạ template
Xem mục «6. Rollout» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.

## 6. Rủi ro — ánh xạ template
Xem mục «7. Rủi ro & spike» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.
