---
id: TASKS-U02
spec: SPEC-U02
status: Draft
---
# Tasks — SPEC-U02

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết trước và xanh (`cargo nextest run -p literaw-io -p literaw-app`, `pnpm test`); `cargo fmt`, `clippy -D warnings`, `svelte-check`, ESLint (`no-literal-ui-string`, `require-help-key`) sạch; key i18n vi + en cùng PR (`pnpm i18n:check`); không có đường dẫn trong log/event (kiểm bằng `TC-INT-LIB-009` helper); RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`.

Đồ thị: `01 → 02 → {03, 04}`; `03 → 05 → {06, 07}`; `04 → {08, 09, 10, 11}`; `{06, 08} → 12`; `{05, 09} → 13`; `{12, 13} → 14`; `03 → 15`; `{07, 05} → 16`; tất cả → 17 → 18.
IMP liên quan: IMP-IO-003, IMP-IO-004, IMP-IO-005, IMP-UI-005, IMP-UI-022.

## T-U02-01 — Spike: `read_dir` 10k tệp NTFS/SMB + thông lượng thumbnail qua decoder process
- **Refs:** REQ-U02-01, REQ-U02-06, AC-U02-01, AC-U02-04, NFR-008
- **Depends:** SPEC-F01, SPEC-P01
- **Files:** `spikes/u02-thumbs/**` (trên `main`, CHG-014), `specs/features/SPEC-U02-library-thumbnails/verification.md` (§2)
- **Mô tả:** Timebox 0,5 ngày. Đo liệt kê 10.000 tệp (SSD, SMB) và chuỗi ảnh nhúng → resize Lanczos3 → turbojpeg q85 (256 + 1024) với 1 và 2 tiến trình `literaw-decoder` (giao thức tạm theo ADR-014 (đề xuất)). Kết luận DEC-024 (≥ 50/s) khả thi hay cần thay đổi.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** n/a (spike) — bench nháp in JSON
- **DoD:**
  - [x] Số đo + máy ghi vào verification §2 (NTFS/SMB chưa đo — cần Windows Tier B)
  - [x] Đề xuất cỡ pool decoder mặc định (2 tiến trình)
- **Trạng thái:** Done (PR #191)

## T-U02-02 — Schema `index.db` v1 + migrate + tự phục hồi DB hỏng
- **Refs:** REQ-U02-07, REQ-U02-08, AC-U02-06, `contracts/index.sql`, IMP-IO-003
- **Depends:** T-U02-01, SPEC-F00
- **Files:** `crates/literaw-io/src/library/{mod.rs,index.rs,schema.sql,migrate.rs}`, `crates/literaw-io/tests/library_db.rs`, `crates/literaw-io/Cargo.toml`
- **Mô tả:** Mở DB (WAL, `synchronous=NORMAL`, 1 writer thread + pool đọc), `user_version` migrate, đổi tên tệp hỏng `index.db.corrupt-<ts>` rồi tạo mới; `integrity_check` nhanh khi mở.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-IO-008, TC-INT-LIB-003 (ghi rác giữa tệp, khóa bởi tiến trình khác, xóa khi đang chạy)
- **DoD:**
  - [x] DoD chung
  - [x] Không panic với mọi DB hỏng trong fixture
- **Trạng thái:** Done (PR #287, sửa Windows: PR #609)

## T-U02-03 — Scanner: lọc đuôi, `imageId`, upsert lô, diff làm mới
- **Refs:** REQ-U02-01, REQ-U02-02, REQ-U02-03, REQ-U02-23, REQ-U02-27, AC-U02-01, AC-U02-02, AC-U02-19, AC-U02-22, IMP-IO-004
- **Depends:** T-U02-02
- **Files:** `crates/literaw-io/src/library/{scan.rs,path_norm.rs}`, `crates/literaw-io/tests/library_scan.rs`, `crates/literaw-io/tests/fixtures/library/**`
- **Mô tả:** Liệt kê thư mục (bỏ ẩn/hệ thống, đệ quy tùy chọn), chuẩn hóa đường dẫn (`\\?\`, ổ chữ hoa, NFC chỉ để sắp xếp), `imageId` blake3, upsert theo lô 500, `ScanDiff` cho F5; đường dẫn Unicode/UNC/> 260 ký tự.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-LIB-001 (lọc đuôi/ẩn), TC-UNIT-LIB-002 (proptest `imageId` ổn định), TC-INT-IO-005 (Unicode/UNC), TC-INT-IO-006 (diff F5)
- **DoD:**
  - [x] DoD chung
  - [x] Bench `scan_10k` trong `cargo bench -p literaw-io`
- **Trạng thái:** Done (PR #330) — bench thêm `benches/scan.rs`; UNC/NTFS thật chưa chạy

## T-U02-04 — Lệnh IPC `lib_*` cốt lõi + events + che đường dẫn
- **Refs:** REQ-U02-01, REQ-U02-26, AC-U02-21, `contracts/library_ipc.rs`
- **Depends:** T-U02-02, SPEC-F04
- **Files:** `crates/literaw-app/src/commands/lib.rs`, `crates/literaw-app/src/library/mod.rs`, `crates/literaw-app/tests/lib_ipc.rs`, `ui/src/lib/ipc/bindings.ts` (sinh)
- **Mô tả:** `lib_pick_folder`, `lib_open_path`, `lib_list_folders`, `lib_scan_folder` (job `library.scan`, DEC-030), `lib_list_images`, `lib_get_summary`, `lib_refresh`; events `lib://scan-progress|changed|thumb-ready`; lớp kiểm payload không chứa đường dẫn (DEC-025).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-LIB-009 (quét thư mục tên có dấu, grep log/payload/gói chẩn đoán = 0 khớp)
- **DoD:**
  - [ ] DoD chung
  - [ ] `gen-contracts` + `git diff --exit-code` xanh
- **Trạng thái:** Done (PR #339)

## T-U02-05 — `ThumbnailService`: hàng đợi ưu tiên, dedupe, hủy, nguồn ảnh nhúng
- **Refs:** REQ-U02-04, REQ-U02-05, REQ-U02-06, REQ-U02-21, AC-U02-03, AC-U02-04, AC-U02-17, IMP-IO-005
- **Depends:** T-U02-03, SPEC-P01
- **Files:** `crates/literaw-app/src/library/{thumbs.rs,queue.rs,thumb_source.rs}`, `crates/literaw-app/tests/thumbs.rs`, `crates/literaw-app/benches/thumbs.rs`
- **Mô tả:** 4 mức ưu tiên, dedupe `(imageId,size)`, `CancellationToken` theo thư mục, trait `ThumbSource` (decoder process; `decoder-inproc` chỉ dev), resize `fast_image_resize` + `turbojpeg` q85; đánh dấu `crash_marked` khi decoder crash, khởi động lại pool.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-LIB-003 (thứ tự ưu tiên/hủy), TC-INT-LIB-001 (cuộn nhanh 2.000 ảnh), TC-INT-LIB-002 (orientation/kích thước 7 nhóm), TC-INT-LIB-006 (tệp hỏng + fuzz crash), TC-PERF-LIB-002
- **DoD:**
  - [x] DoD chung
  - [ ] Thông lượng ≥ 50/s lần đầu, ≥ 150/s từ cache trên runner Tier B (ghi verification — đã đo WSL2: 60,8/s & >36k/s; chờ Tier B)
- **Trạng thái:** Done (PR #466)

## T-U02-06 — Khóa hợp lệ cache + dọn LRU + `lib_cache_info`
- **Refs:** REQ-U02-07, REQ-U02-09, AC-U02-05, AC-U02-07
- **Depends:** T-U02-05
- **Files:** `crates/literaw-io/src/library/thumb_cache.rs`, `crates/literaw-io/tests/thumb_cache.rs`, `crates/literaw-app/src/commands/lib.rs`
- **Mô tả:** So `src_size/src_mtime/sidecar_hash`; đếm `cache_bytes` trong `kv`; dọn LRU về 90 % giới hạn ở nền; `app_clear_cache{kind:'thumbs'}`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-IO-001, TC-UNIT-LIB-004 (ghi đè tệp gốc), TC-UNIT-LIB-005 (LRU 100 MB)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #508)

## T-U02-07 — Custom protocol `literaw://thumb` và `literaw://preview`
- **Refs:** REQ-U02-04, REQ-U02-16, `contracts/thumb-protocol.md`
- **Depends:** T-U02-05
- **Files:** `crates/literaw-app/src/protocol/thumb.rs`, `crates/literaw-app/src/protocol/mod.rs`, `src-tauri/tauri.conf.json` (CSP `img-src`), `crates/literaw-app/tests/thumb_protocol.rs`
- **Mô tả:** Handler async: 200 JPEG + `ETag` immutable; placeholder SVG khi chưa có; header `X-Literaw-Error`; 404 khi id lạ; không chặn luồng main.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-LIB-001 (request đồng thời 500 URL, thứ tự phục vụ theo ưu tiên)
- **DoD:**
  - [x] DoD chung
  - [x] CSP không có `http:`/`https:`
- **Trạng thái:** Done (PR #537)

## T-U02-08 — Sao/cờ/nhãn hàng loạt → DB + sidecar (P13)
- **Refs:** REQ-U02-12, AC-U02-09, FR-013
- **Depends:** T-U02-04, SPEC-P13
- **Files:** `crates/literaw-app/src/library/meta_ops.rs`, `crates/literaw-app/src/commands/lib.rs`, `crates/literaw-app/tests/meta_ops.rs`
- **Mô tả:** `lib_set_rating|flag|label` cập nhật DB một transaction, trả ngay, ghi sidecar qua `SidecarStore::update_meta`; lỗi ghi → toast `common.error.*` và đồng bộ lại sau.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-LIB-004 (30 ảnh → 30 sidecar `meta`, thư mục chỉ-đọc)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #484)

## T-U02-09 — `LibraryUndo` + `lib_undo/lib_redo`
- **Refs:** REQ-U02-13, AC-U02-10
- **Depends:** T-U02-04
- **Files:** `crates/literaw-app/src/library/undo.rs`, `crates/literaw-app/tests/lib_undo.rs`
- **Mô tả:** Ngăn xếp phiên ≥ 50 bước cho meta/xóa/đổi tên/di chuyển; redo bị xóa khi có thao tác mới.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-LIB-006 (proptest chuỗi thao tác ngẫu nhiên → undo hết = trạng thái đầu)
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #389, #424)

## T-U02-10 — Thao tác tệp: xóa qua Thùng rác, đổi tên, di chuyển kèm sidecar
- **Refs:** REQ-U02-19, REQ-U02-20, AC-U02-16, FR-018, BR-001
- **Depends:** T-U02-04, T-U02-09
- **Files:** `crates/literaw-io/src/library/fsops.rs`, `crates/literaw-io/tests/fsops.rs`, `crates/literaw-io/Cargo.toml`
- **Mô tả:** Gom ảnh + `.literaw.json` + `.bak`; xóa qua Thùng rác (crate chờ Q-U02-02), khôi phục; đổi tên không ghi đè, rollback khi lỗi giữa chừng; khác ổ = copy + verify + Thùng rác.
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-LIB-005, TC-INT-IO-003 (tệp gốc không bị sửa)
- **DoD:**
  - [x] DoD chung
  - [x] `cargo deny check` xanh sau khi thêm crate (chỉ khi DEC duyệt)
- **Trạng thái:** Done (PR #399)

## T-U02-11 — Đọc XMP Lightroom (rating/label) chỉ-đọc
- **Refs:** REQ-U02-14, AC-U02-11, FR-013
- **Depends:** T-U02-03
- **Files:** `crates/literaw-io/src/library/xmp_meta.rs`, `crates/literaw-io/tests/xmp_meta.rs`, `crates/literaw-io/tests/fixtures/xmp/**`
- **Mô tả:** `quick-xml` đọc `xmp:Rating`, `xmp:Label` (sidecar `.xmp` và XMP nhúng); ánh xạ nhãn LR → `ColorLabel`; `.literaw.json` `meta` ưu tiên hơn.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-IO-015
- **DoD:**
  - [ ] DoD chung
  - [x] Không ghi `.xmp`
- **Trạng thái:** Done (PR #374)

## T-U02-12 — Lưới ảo hóa + badge + chọn nhiều + bàn phím
- **Refs:** REQ-U02-10, REQ-U02-11, REQ-U02-29, AC-U02-08, AC-U02-24, IMP-UI-005
- **Depends:** T-U02-06, T-U02-08, SPEC-U01
- **Files:** `ui/src/lib/library/{Grid.svelte,GridCell.svelte,Badges.svelte,selection.ts,gridKeys.ts}`, `ui/src/routes/library/+page.svelte`, `ui/tests/library/grid.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** TanStack Virtual, `role="grid"`, cỡ 96–512 px, `lib_set_viewport` throttle 100 ms, badge biểu tượng + `aria-label`, chọn Shift/Ctrl, phím `0`–`5`/`P`/`X`/`U`/`6`–`9` qua ShortcutRegistry (U01).
- **Routing:** model=sonnet · effort=high · agent=implementer-ui
- **Test trước:** TC-E2E-LIB-001 (a11y + badge), TC-E2E-LIB-002 (chấm sao 30 ảnh), TC-E2E-LIB-007 (chỉ bàn phím), TC-PERF-LIB-003
- **DoD:**
  - [ ] DoD chung
  - [ ] axe 0 lỗi nghiêm trọng
- **Trạng thái:** Partial (PR #541) — thiếu lệnh `lib_set_viewport`, thumbnail thật (T-U02-07), E2E Playwright và TC-PERF-LIB-003

## T-U02-13 — Thanh lọc/sắp xếp + `lib_list_images` SQL tham số hóa
- **Refs:** REQ-U02-15, AC-U02-12, FR-014
- **Depends:** T-U02-05, T-U02-09
- **Files:** `crates/literaw-io/src/library/filter.rs`, `crates/literaw-io/tests/filter_prop.rs`, `ui/src/lib/library/FilterBar.svelte`, `ui/tests/library/filterBar.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** `LibFilter` → SQL tham số hóa + chỉ mục; proptest so với mô hình tham chiếu trong bộ nhớ; UI thanh lọc với `ToolKey`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-LIB-007 (200 tổ hợp ngẫu nhiên), TC-PERF-LIB-004
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #506)

## T-U02-14 — Loupe + filmstrip + prefetch + panel Thông tin
- **Refs:** REQ-U02-16, REQ-U02-17, AC-U02-13, AC-U02-14, FR-015, FR-007
- **Depends:** T-U02-12, T-U02-13
- **Files:** `ui/src/lib/library/{Loupe.svelte,Filmstrip.svelte,InfoPanel.svelte,formatMeta.ts}`, `crates/literaw-app/src/library/prefetch.rs`, `ui/tests/library/formatMeta.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Loupe hiển thị 1024 rồi ảnh nhúng cỡ màn hình; `lib_prefetch` ±1–2; LRU ảnh nhúng theo `MemoryBudget` P11; panel Thông tin ≥ 20 trường định dạng `Intl`, GPS/serial ẩn mặc định.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-LIB-008 (định dạng vi/en, ẩn GPS), TC-PERF-LIB-005, TC-E2E-LIB-004
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #559)

## T-U02-15 — Ngoại tuyến, F5/focus, watcher (flag `library-watch`)
- **Refs:** REQ-U02-22, REQ-U02-23, REQ-U02-24, AC-U02-18, AC-U02-19, FR-010
- **Depends:** T-U02-03
- **Files:** `crates/literaw-io/src/library/{watch.rs,offline.rs}`, `crates/literaw-io/tests/watch.rs`, `ui/src/lib/library/OfflineBanner.svelte`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Phát hiện mất quyền/ổ, banner, sao/cờ xếp hàng ghi sidecar khi ổ trở lại; F5/focus ≥ 2 s → `lib_refresh`; watcher gộp sự kiện 500 ms (crate chờ Q-U02-02).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-IO-004, TC-INT-IO-006, TC-INT-LIB-007, TC-E2E-LIB-006
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #378)

## T-U02-16 — Thumbnail "đã chỉnh" qua P11 (ưu tiên 4)
- **Refs:** REQ-U02-25, AC-U02-20, FR-012
- **Depends:** T-U02-05, T-U02-07, SPEC-P11
- **Files:** `crates/literaw-app/src/library/edited_thumbs.rs`, `crates/literaw-app/tests/edited_thumbs.rs`
- **Mô tả:** Khi `sidecar_hash` đổi và `edited=1`, xếp job render P11 ưu tiên thấp; tạm dừng khi session Develop tương tác; cập nhật `etag` + `lib://thumb-ready`.
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-LIB-008
- **DoD:**
  - [ ] DoD chung
  - [ ] Không làm chậm slider Develop (TC-PERF-PIPE-001 không suy giảm)
- **Trạng thái:** Done (PR #562) — một phần: chưa gắn vào app, chờ renderer P11 (T-P11-15)

## T-U02-17 — So sánh 2–4 ảnh (flag `library-compare`) + soak + E2E tổng
- **Refs:** REQ-U02-18, REQ-U02-28, AC-U02-15, AC-U02-23, FR-016, IMP-UI-022
- **Depends:** T-U02-14, T-U02-15, T-U02-16
- **Files:** `ui/src/lib/library/Compare.svelte`, `ui/e2e/library/*.spec.ts`, `tools/bench/library_soak/**`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Lưới so sánh zoom/pan đồng bộ; test soak 500 lần mở/đóng thư mục; gom E2E thư viện.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-E2E-LIB-005, TC-PERF-LIB-006, TC-E2E-018, TC-E2E-013
- **DoD:**
  - [ ] DoD chung
  - [ ] Kết quả soak ghi verification §2
- **Trạng thái:** Partial (PR #574) — E2E Playwright và soak đã viết nhưng chưa chạy

## T-U02-18 — Review cuối + điền verification
- **Refs:** AC-U02-01, AC-U02-24
- **Depends:** T-U02-17
- **Files:** `specs/features/SPEC-U02-library-thumbnails/verification.md`
- **Mô tả:** Reviewer kiểm ma trận AC, ngân sách, riêng tư đường dẫn, Thùng rác; chốt Câu hỏi mở còn lại.
- **Routing:** model=human · effort=medium · agent=reviewer
- **Test trước:** n/a
- **DoD:**
  - [x] Mọi AC có bằng chứng hoặc lý do hoãn
- **Trạng thái:** Done (PR #583)

## T-U02-CHG8-01 — Đọc giới hạn cache từ `cache.thumbs_max_gb`; gỡ thư mục gọi `face_data_delete` (CHG-008/009)
- **Refs:** REQ-U02-09, REQ-U02-30, AC-U02-07, AC-U02-25
- **Depends:** SPEC-U09 (`settings.cache`), SPEC-U08 (`face_data_delete`)
- **Files:** `crates/literaw-app/src/library/{thumbs.rs,fsops.rs}`, tests
- **Routing:** model=sonnet · effort=low
- **Test trước:** TC-UNIT-LIB-005, TC-INT-LIB-010 (đề xuất)
- **Trạng thái:** Done (PR #741)
