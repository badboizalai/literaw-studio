---
id: PLAN-U02
spec: SPEC-U02
status: Draft
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-U02

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1.1 Offline | Đạt | Không dùng mạng. |
| 1.4 Riêng tư | Đạt | Đường dẫn chỉ trong `index.db` cục bộ; event/log chỉ `imageId`/`folderId` (REQ-U02-26); GPS/serial ẩn mặc định. |
| 2.1 Không sửa gốc | Đạt | Thumbnail đọc chỉ-đọc (P01 REQ-P01-12); không ghi `.xmp`; TC-INT-IO-003. |
| 2.2 Xóa qua Thùng rác | Đạt | REQ-U02-19; không xóa vĩnh viễn; đổi tên không ghi đè. |
| 3.4 Không treo UI | Đạt | io-pool + decoder process; hủy theo thư mục; timeout I/O. |
| 12.1 / 12.2 Tin cậy, parser cô lập | Đạt | Decoder ở tiến trình con (DEC-018); DB hỏng tự tạo lại. |
| 6.1 / 5 / 11 | Đạt | ToolKey, i18n, lưới `role=grid`, badge không chỉ màu. |
| 13 SDD | Đạt | `index.sql`, `library_ipc.rs`, `thumb-protocol.md` trước code. |

## 2. Thiết kế
### 2.1 Thành phần
```mermaid
flowchart LR
  UI["ui/src/lib/library/*\nGrid (TanStack Virtual), Loupe, Filmstrip, Info, Compare"] -- "lib_* (IPC)" --> CMD["literaw-app::commands::lib"]
  UI -- "<img src=literaw://thumb/…>" --> PROTO["literaw-app::protocol::thumb"]
  CMD --> IDX["literaw-io::library::LibraryIndex\n(rusqlite, WAL, 1 writer thread)"]
  CMD --> SCAN["literaw-io::library::Scanner\n(read_dir, stat, xmp)"]
  PROTO --> THS["literaw-app::library::ThumbnailService\n(priority queue, dedupe)"]
  THS --> DEC["literaw-decoder pool (DEC-018)\nembedded_preview → resize 256/1024 → JPEG q85"]
  THS -. fallback / edited .-> P11["P11 RenderService (half-size / L4)"]
  THS --> IDX
  CMD --> SIDE["literaw-io::sidecar::SidecarStore::update_meta (P13)"]
  CMD --> TRASH["literaw-io::fsops (trash, rename, move + sidecar)"]
```
Vị trí mã: `crates/literaw-io/src/library/{index.rs,schema.sql,migrate.rs,scan.rs,xmp_meta.rs,filter.rs,fsops.rs}`, `crates/literaw-app/src/library/{thumbs.rs,queue.rs,undo.rs}`, `crates/literaw-app/src/commands/lib.rs`, `crates/literaw-app/src/protocol/thumb.rs`, `ui/src/lib/library/**`, `ui/src/routes/library/+page.svelte`.

### 2.2 Quét thư mục (REQ-U02-01, -02, -23)
1. `read_dir` (Windows: `FindFirstFileExW` với `FindExInfoBasic` + `FIND_FIRST_EX_LARGE_FETCH` qua `std::fs` — đủ nhanh; đo trong TC-PERF-LIB-001) → lọc đuôi + bỏ ẩn/hệ thống.
2. Upsert `images` theo lô 500 dòng/transaction (writer thread). `capture_time` ban đầu = `mtime` (để sắp xếp ngay); metadata thật (EXIF) điền dần cùng lúc tạo thumbnail (P01 meta-only nhẹ trong cùng lần mở tệp ở decoder).
3. Trả trang đầu ngay sau upsert (không chờ metadata/thumbnail). Sắp xếp theo ngày chụp trước khi metadata xong dùng `mtime` và đánh dấu `capture_time_estimated=1`; khi metadata về → `lib://changed{folderId, reason:'metadata'}` để UI sắp xếp lại nhẹ.
4. Sidecar: kiểm tồn tại `<file>.literaw.json` (cùng lượt `read_dir`), đọc `meta` + cờ `edited` (params không rỗng) ở nền bằng loader nhẹ của P13 (chỉ `meta` + `params` có/không); `.xmp` đọc bằng `quick-xml` (chỉ `xmp:Rating`, `xmp:Label`).
5. Làm mới (F5/focus): so tập (`filename`, `size`, `mtime`) với DB → diff → upsert/xóa → `lib://changed`.

### 2.3 Thumbnail (REQ-U02-04…07, -25)
- Hàng đợi ưu tiên 3 mức + "edited" (mức 4), khóa dedupe `(imageId,size)`; `lib_set_viewport{folderId, firstIndex, lastIndex}` (UI gọi throttle 100 ms) nâng ưu tiên; đổi thư mục → `CancellationToken` của thư mục cũ.
- Worker: io-pool kiểm cache (SELECT theo khóa hợp lệ) → hit: trả bytes; miss: gửi job tới pool `literaw-decoder` (1–2 tiến trình; IPC stdin/stdout khung nhị phân — định nghĩa ở ADR-014 (đề xuất)) → nhận JPEG nhúng (≤ 2 560 px theo P01) → giải mã + resize (`fast_image_resize`, Lanczos3, BOM #5) → `turbojpeg` encode q85 cho 1024 và 256 trong một lượt → INSERT.
- Không có ảnh nhúng → yêu cầu P11 `render_thumbnail(imageId, edge=1024, params=default|sidecar)` ưu tiên thấp.
- "Đã chỉnh": khi `sidecar_hash` khác `thumbs.sidecar_hash` và `edited=1` → job mức 4 tới P11 với params từ sidecar; P11 nhường khi có session Develop đang tương tác (P11 REQ ưu tiên).
- Giao cho UI qua custom protocol `literaw://thumb/{imageId}/{size}?v={etag}` (`contracts/thumb-protocol.md`): handler async, trả 200 + bytes nếu có, 202 + header `Retry-After` không dùng — thay vào đó trả **placeholder SVG nhỏ** và phát `lib://thumb-ready` khi xong để UI đổi `v=`.

### 2.4 Chấm sao/cờ/nhãn & undo (REQ-U02-12, -13)
- `lib_set_rating{imageIds[], rating}` → (1) UPDATE DB (1 transaction), (2) trả ngay, (3) với mỗi ảnh `SidecarStore::update_meta(path, |m| m.rating = r)` (P13 writer gom & autosave ≤ 2 s). Lỗi ghi sidecar (thư mục chỉ-đọc) → `dev://sidecar-state` tương đương cho thư viện: toast `common.error.sidecar_write` + DB vẫn giữ giá trị (đồng bộ lại khi ghi được).
- `LibraryUndo` (trong `literaw-app`, theo phiên, 50 bước): mỗi entry lưu `{op, imageIds, before[], after[]}`; xóa lưu thông tin khôi phục Thùng rác.

### 2.5 Lọc/sắp xếp (REQ-U02-15)
- `LibFilter` → SQL tham số hóa (không nối chuỗi), chỉ mục `idx_images_folder_rating`, `idx_images_folder_time`, `idx_images_folder_label`; phân trang `offset/limit`; trả `total`. Mô hình tham chiếu trong test = lọc Vec trong bộ nhớ.

### 2.6 Loupe/prefetch (REQ-U02-16)
- Loupe hiển thị ngay thumbnail 1024 (cache) → thay bằng ảnh nhúng cỡ màn hình (`lib_get_preview{imageId, maxEdge}` qua cùng protocol `literaw://preview/{imageId}/{edge}`) khi về. `lib_prefetch{imageIds:[next1,next2,prev1]}` gọi sau mỗi lần chuyển ảnh; bộ nhớ đệm LRU 8 ảnh nhúng trong RAM (≤ 8 × 2560×1707×4 ≈ 140 MB — giới hạn theo `MemoryBudget` của P11; mặc định 4 ảnh trên máy 8 GB).

### 2.7 Thao tác tệp (REQ-U02-19, -20)
- Xóa: gom `[ảnh, sidecar, sidecar.bak]` → `trash::delete_all` (Q-U02-02) → DB xóa dòng → entry undo. Hoàn tác: `trash::os_limited::list` lọc theo đường dẫn gốc + thời điểm → `restore_all`.
- Đổi tên/di chuyển: kiểm đích không tồn tại (cả ảnh và sidecar) → `rename` ảnh → `rename` sidecar(+bak); lỗi giữa chừng → rollback rename ảnh. Khác ổ → copy + verify kích thước + xóa nguồn qua Thùng rác.

### 2.8 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| Lưu thumbnail thành tệp riêng trên đĩa | Loại: 2 × 10.000 tệp nhỏ chậm trên NTFS/antivirus; SQLite BLOB đọc nhanh hơn với tệp < 100 KB (06 §6). |
| Gửi thumbnail qua `Channel<Raw>` thay vì `<img>` protocol | Giữ protocol làm mặc định (cache trình duyệt, decode bất đồng bộ của WebView2); `lib_thumbs_stream` (05_API §13) để dành nếu đo thấy chậm. |
| `imageId = images.id` (rowid) | Loại: đổi khi DB tạo lại → UI và cờ phiên (U01) mất tham chiếu. |
| Đọc thumbnail bằng LibRaw trong tiến trình chính | Loại theo DEC-018 (cô lập crash). |

## 3. Contracts
- SQL: `contracts/index.sql` (schema v1 + chỉ mục + PRAGMA).
- IPC/kiểu Rust: `contracts/library_ipc.rs` (tauri-specta sinh TS — không viết tay).
- Protocol: `contracts/thumb-protocol.md`.
- Sidecar: dùng `meta` của `SPEC-P13-sidecar-history/contracts/sidecar.schema.json`.
- i18n keys: spec §6.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | lọc đuôi, `imageId` ổn định, hàng đợi ưu tiên/hủy, khóa cache hợp lệ, LRU cache, undo thư viện, lọc vs mô hình tham chiếu (proptest), định dạng Info | TC-UNIT-LIB-001…008, TC-UNIT-IO-001 |
| Integration | thông lượng thumbnail, DB hỏng, chấm sao→sidecar, xóa/đổi tên kèm sidecar, decoder crash, F5/watch, thumbnail đã chỉnh, không lộ đường dẫn, Unicode/UNC, mạng mất | TC-INT-LIB-001…009, TC-INT-IO-003…008, TC-INT-IO-015 |
| E2E | lưới a11y, chấm sao hàng loạt, undo, loupe, so sánh, ngoại tuyến, bàn phím | TC-E2E-LIB-001…007, TC-E2E-013, TC-E2E-018 |
| Perf | mở thư mục, thông lượng, cuộn 5k/10k, lọc, loupe, soak | TC-PERF-LIB-001…006 |
| Golden | Không áp dụng (thumbnail đã chỉnh kiểm ở P11/P12) | — |
Bộ dữ liệu: `testdata/raw/` (CC0 raw.pixls.us, BLK-002) + generator thư mục tổng hợp 5.000/10.000 tệp (nhân bản 50 tệp thật bằng hardlink, đổi tên) để test cuộn/lọc không tốn LFS.

## 5. Rollout
- Feature flag: `library-compare` (FR-016), `library-watch` (FR-010) — mặc định tắt ở MVP, bật sau khi PM xác nhận (Q-U02-07).
- `index.db` schema v1 (`PRAGMA user_version=1`); bản 06 §6 chưa từng phát hành → không cần migrate dữ liệu cũ; migration framework sẵn sàng cho v2.
- Settings: giới hạn cache thumbnail đọc `cache.thumbs_max_gb` (1–50, mặc định 2; thay `paths.cache_max_gb` — CHG-009), `library.recursive` (mặc định false), `library.thumb_size` (mặc định 160).

## 6. Rủi ro & spike
- Spike 0,5 ngày (T-U02-01): đo `read_dir` 10.000 tệp trên NTFS/SMB và tốc độ `embedded_preview` + resize + encode trên Tier B để xác nhận DEC-024 khả thi với pool decoder 2 tiến trình (overhead IPC khung nhị phân).
- Phụ thuộc ADR-014 (đề xuất) cho giao thức decoder; trước khi có, T-U02-05 dùng trait `ThumbSource` với implement in-process (feature `decoder-inproc`, chỉ dev) để không chặn tiến độ.
- `trash`/`notify` chưa trong BOM (Q-U02-02) → T-U02-10/T-U02-12 chờ DEC; nếu bị từ chối, dùng `windows` crate `IFileOperation` + bỏ hoàn tác xóa (đổi AC qua CHG).
