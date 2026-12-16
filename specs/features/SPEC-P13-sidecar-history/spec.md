---
id: SPEC-P13
title: Sidecar `.literaw.json` (JSON Schema 2020-12, version + migration, autosave nguyên tử) + History/Undo/Snapshot
status: Draft
version: 0.1
owner: Tech Lead (A/R) · QA (C) · UX (C)
refs:
  fr: [FR-150, FR-151, FR-152, FR-153, FR-155, FR-181, FR-013, FR-018]
  us: [US-103, US-104, US-105, US-101]
  nfr: [NFR-013, NFR-019, NFR-027, NFR-029, NFR-030, NFR-066]
  adr: [ADR-007]
---
# SPEC-P13 — Sidecar `.literaw.json` + History/Undo/Snapshot

> Thuật ngữ: Concept Clarity §2 (**Sidecar** = nguồn sự thật của chỉnh sửa; Non-destructive; Snapshot; History) và §3 (Tin cậy: "0 ghi đè gốc; autosave sidecar ≤ 2 s sau thao tác"). Hiến chương Điều 1.1, 1.4, 12.1. Kiến trúc: ADR-007 (sidecar là nguồn sự thật, SQLite chỉ là cache), `06_DATA_MODEL_FORMATS §1–2`. Tham số: SPEC-P02 (`DevelopParams`, `ParamChange`). IPC: SPEC-F04 (`E_SIDECAR_*`, `dev://sidecar-state`, `dev://history-changed`).

## 1. Bối cảnh & mục tiêu
Photographer copy thư mục ảnh giữa máy, ổ ngoài, NAS; mất điện/crash giữa buổi chỉnh là chuyện thường. Mọi chỉnh sửa phải **đi theo ảnh**, **không bao giờ hỏng**, **mở được ở phiên bản app khác**, và **hoàn tác được**. Spec này định nghĩa:
1. Định dạng sidecar `<tên ảnh kèm đuôi>.literaw.json` (JSON Schema 2020-12, `schema_version`, giữ trường lạ).
2. Đọc an toàn: validate, migration chuỗi thuần, chế độ chỉ-đọc khi bản mới hơn, phục hồi khi hỏng.
3. Ghi nguyên tử + autosave (debounce 1 s, tối đa 2 s), khóa mềm, thử lại, `.bak`.
4. History (undo/redo/goto, coalesce, giới hạn bộ nhớ, lưu N mục cuối) và Snapshot (≤ 20).

## 2. Phạm vi
- Trong phạm vi:
  - Schema `sidecar.schema.json` (tham chiếu `params.schema.json` của P02), kiểu Rust, fixture.
  - `SidecarStore`: đọc/validate/migrate/ghi; giữ trường lạ (forward-compat); sparse; đường dẫn tương đối (chỉ basename).
  - `SidecarWriter` (1 actor cho mọi đường dẫn, hàng đợi theo path, latest-wins), autosave, flush khi đóng ảnh/thoát, retry/backoff, `.bak`, `.corrupt-<ts>`, khóa mềm `.lock`.
  - Nhận diện ảnh: `source.filename` + `fast_hash` (P01); cảnh báo "ảnh gốc đã thay đổi".
  - `History`: entry JSON-Patch RFC 6902 có `old`, coalesce 800 ms, undo/redo/goto, nhánh tuyến tính, giới hạn RAM theo bytes, lưu 50 mục cuối vào sidecar (cài đặt 0–200).
  - `Snapshot`: tạo/đổi tên/khôi phục/xóa, ≤ 20, lưu inline.
  - IPC: `dev_undo`, `dev_redo`, `dev_history_list`, `dev_history_goto`, `dev_snapshot_create|list|restore|rename|delete`, `dev_save_sidecar`, (dùng chung) `dev_reset_params{scope:'all'}` cho FR-155; event `dev://sidecar-state`, `dev://history-changed`.
  - API cho thư viện (U02): cập nhật `meta` (sao/cờ/nhãn/từ khóa) qua cùng writer; di chuyển/đổi tên/xóa sidecar cùng ảnh (FR-018 — phần sidecar).
- **Ngoài phạm vi (Out of scope):**
  - Hộp thoại "Khôi phục phiên" (danh sách ảnh đang mở khi crash — TC-E2E-006 phần UI) → spec UI/U0x; P13 chỉ đảm bảo dữ liệu đã lưu.
  - Bản sao ảo `versions[]` (FR-154, v2). Đọc/ghi `.xmp` sidecar chuẩn Adobe (L0x/U02, v1). Copy/paste/sync settings (IMP-IO-011 — dùng API của P13).
  - Index SQLite (U02), preset JSON (L0x), settings.json (U09).
  - Schema chi tiết mask/retouch (M01/R0x — P13 chỉ lưu theo phong bì của P02).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-P13-01 | Ubiquitous | Sidecar SHALL nằm cạnh ảnh với tên `<tên tệp gốc kèm đuôi>.literaw.json` (vd. `IMG_0001.RAF.literaw.json`), UTF-8 không BOM, JSON pretty indent 2, kết thúc bằng `\n`, hợp lệ theo `contracts/sidecar.schema.json` (Draft 2020-12). | 06_DATA_MODEL §1, ADR-007 |
| REQ-P13-02 | Ubiquitous | Sidecar SHALL chứa `schema_version` (u32, hiện tại 1), `app{name,version}`, `source{filename, size, fast_hash, kind, camera, orientation}`; SHALL không chứa đường dẫn tuyệt đối, tên người dùng OS hay tên máy. | Constitution 1.4, TC-INT-IO-013 |
| REQ-P13-03 | Ubiquitous | `params` SHALL lưu sparse theo P02 (trường bằng default bị bỏ); `masks`, `retouch` lưu ở gốc tài liệu (06 §1.1) theo phong bì P02; loader SHALL điền default. | 06 §1.2, REQ-P02-04 |
| REQ-P13-04 | Ubiquitous | Loader SHALL giữ nguyên mọi trường không biết (ở mọi cấp, kể cả trong `params` do bản app mới hơn cùng `schema_version` thêm) và ghi lại chúng không đổi khi lưu. | 06 §1.2–1.3 (forward-compat) |
| REQ-P13-05 | Event | WHEN mở ảnh có sidecar `schema_version` < hiện tại, loader SHALL áp chuỗi migration thuần `v(n)→v(n+1)` trong bộ nhớ; tệp trên đĩa chỉ được ghi (ở version hiện tại) khi có thay đổi đầu tiên, sau khi đã tạo `.bak` từ bản gốc. | 06 §1.3, NFR-066 |
| REQ-P13-06 | State | WHILE sidecar có `schema_version` > hiện tại, session SHALL ở trạng thái `readonly`: hiển thị params đọc được (best-effort), mọi command thay đổi trả `E_SIDECAR_NEWER`, không ghi tệp, phát `dev://sidecar-state{state:'readonly', reason:'newer'}`. | TC-UNIT-SIDE-003 |
| REQ-P13-07 | Unwanted | IF sidecar không parse được hoặc không hợp lệ schema (sau migration) THEN loader SHALL: đổi tên tệp hỏng thành `<sidecar>.corrupt-<yyyymmddTHHMMSS>`, thử nạp `.bak` (nếu hợp lệ → dùng + thông báo `E_SIDECAR_CORRUPT{recovered:true}`), nếu không → dùng default + thông báo; không crash, không xóa dữ liệu nào. | TC-UNIT-SIDE-004, Constitution 12.1 |
| REQ-P13-08 | Unwanted | IF giá trị params trong sidecar ngoài khoảng/sai kiểu cục bộ (sửa tay, bản cũ) THEN loader SHALL kẹp/bỏ trường đó về default, ghi `warn` với path (không có tên tệp gốc), và vẫn mở ảnh. | P7 graceful |
| REQ-P13-09 | Ubiquitous | Mọi lần ghi SHALL nguyên tử: ghi tệp tạm cùng thư mục → flush + `fsync`/`FlushFileBuffers` → rename thay thế (`MoveFileExW` REPLACE_EXISTING + WRITE_THROUGH) → (Linux) fsync thư mục; không bao giờ để lại tệp sidecar dở; tệp tạm mồ côi > 24 h SHALL bị dọn khi mở thư mục. | FR-153, NFR-029, TC-UNIT-SIDE-001, TC-INT-IO-002 |
| REQ-P13-10 | Event | WHEN lần ghi đầu tiên trong một phiên mở ảnh sắp thay thế sidecar đã có, writer SHALL sao chép bản cũ thành `<sidecar>.bak` (1 bản, ghi đè `.bak` cũ). | 06 §1.2 |
| REQ-P13-11 | Event | WHEN có thay đổi (params/masks/retouch/meta/history/snapshot), autosave SHALL ghi sau 1 s không có thay đổi mới (debounce) và không muộn hơn 2 s kể từ thay đổi chưa lưu đầu tiên (max-wait) khi thay đổi liên tục. | FR-153, NFR-030, Concept §3 |
| REQ-P13-12 | Event | WHEN đóng ảnh (`dev_close_image`), chuyển ảnh, hoặc thoát app, hệ thống SHALL flush đồng bộ mọi sidecar chưa lưu (≤ 200 ms/ảnh, ≤ 1 s tổng khi thoát với ≤ 3 session) trước khi giải phóng session. | NFR-030 |
| REQ-P13-13 | Ubiquitous | Mọi ghi sidecar trong process SHALL đi qua 1 `SidecarWriter` tuần tự theo path (latest-wins, không ghi xen), cho phép ghi song song giữa các path khác nhau (≤ 4 luồng I/O). | TC-INT-IO-001, NFR-013 |
| REQ-P13-14 | Unwanted | IF ghi thất bại (thư mục chỉ-đọc, ổ mạng mất, đĩa đầy, OneDrive khóa) THEN writer SHALL giữ trạng thái trong bộ nhớ, thử lại theo backoff 0,5/1/2/4/8 s, phát `dev://sidecar-state{state:'unsaved', reason}` + lỗi `E_SIDECAR_WRITE`, và (Optional REQ-P13-24) đề xuất lưu vào thư mục dự phòng. | TC-INT-IO-004, Constitution 12.1 |
| REQ-P13-15 | State | WHILE một instance LiteRAW khác (máy khác qua NAS, hoặc process khác) giữ khóa mềm còn sống (`<sidecar>.lock`, heartbeat ≤ 120 s), session SHALL mở ở `readonly{reason:'locked'}` với `E_SIDECAR_LOCKED` và lựa chọn "Tiếp quản"; khóa cũ hơn 120 s SHALL được coi là hết hạn. | 06 §1.2 |
| REQ-P13-16 | Event | WHEN mở ảnh có sidecar mà `fast_hash` khác ảnh hiện tại, hệ thống SHALL vẫn áp tham số và phát cảnh báo "ảnh gốc đã thay đổi" (không chặn); `source` SHALL được cập nhật ở lần ghi kế tiếp. | 06 §1.2 |
| REQ-P13-17 | Event | WHEN `EditSession` phát `ParamChange` với `source ∈ {ui, preset, auto, reset, snapshot}`, History SHALL thêm 1 entry `{i, t, label_key, label_params?, source, patch: RFC 6902 [{op, path, value, old}]}`, cắt nhánh redo; với `source ∈ {undo, redo}` SHALL không thêm entry. | 06 §2, FR-150 |
| REQ-P13-18 | Event | WHEN thay đổi mới có cùng `coalesce_key` (hoặc cùng tập path nếu không có key) với entry đầu trong ≤ 800 ms, History SHALL gộp vào entry đó (giữ `old` đầu, cập nhật `value`); entry trở thành không-đổi (value == old) SHALL bị bỏ. | 06 §2, TC-UNIT-SIDE-005 |
| REQ-P13-19 | Event | WHEN `dev_undo`/`dev_redo`/`dev_history_goto{index}`, hệ thống SHALL áp patch nghịch/thuận lên tài liệu, gọi `ParamStore::replace_all(source=undo/redo)`, trả `{paramsVersion, labelKey}`, phát `dev://history-changed`, và preview SHALL hiển thị ≤ 100 ms khi node trúng cache (P02). | FR-150, FR-151, US-103 |
| REQ-P13-20 | Ubiquitous | History trong RAM SHALL không giới hạn số bước trong phiên ở mức thực tế: tối thiểu 1 000 entry, giới hạn 16 MB/phiên (bỏ entry cũ nhất khi vượt); sidecar SHALL lưu 50 entry cuối (cài đặt `sidecar.history_persist` 0–200; 0 = không lưu). | FR-150, 06 §2, NFR-019 |
| REQ-P13-21 | Event | WHEN `dev_snapshot_create{name}`, hệ thống SHALL lưu snapshot inline `{id, name, created, state:{params, masks, retouch}}` (sparse) vào sidecar; tối đa 20 snapshot/ảnh (vượt → `E_INVALID_ARG{max:20}`); khôi phục snapshot SHALL là 1 entry History (`source:'snapshot'`) hoàn tác được. | FR-152, US-104 |
| REQ-P13-22 | Event | WHEN người dùng "Về ảnh gốc" (`dev_reset_params{scope:'all'}` sau xác nhận UI), hệ thống SHALL đưa params/masks/retouch về default như 1 entry History hoàn tác được; snapshot và meta giữ nguyên. | FR-155 |
| REQ-P13-23 | Ubiquitous | `meta` (rating −1..5, flag, color_label, keywords, caption) SHALL lưu trong sidecar, cập nhật qua `SidecarStore::update_meta` (không cần session mở), không tạo entry History; khi ảnh bị đổi tên/di chuyển/xóa qua app, sidecar (+ `.bak`) SHALL đi kèm (xóa → Recycle Bin). | FR-013, FR-018 |
| REQ-P13-24 | Optional | WHERE thư mục ảnh không ghi được, hệ thống SHALL cho phép lưu sidecar dự phòng tại `%LOCALAPPDATA%/LiteRAW/sidecars/<fast_hash>.literaw.json` và tự nạp bản này khi mở ảnh có cùng `fast_hash` (ưu tiên sidecar cạnh ảnh nếu có). | TC-INT-IO-004, FR-181 |
| REQ-P13-25 | Ubiquitous | Đường dẫn ảnh/sidecar SHALL hỗ trợ Unicode (NFC/NFD), > 260 ký tự, UNC; tên sidecar SHALL được tạo từ đúng tên tệp gốc (không chuẩn hóa lại). | NFR-027, TC-UNIT-SIDE-006, TC-INT-IO-005 |
| REQ-P13-26 | Ubiquitous | Loader SHALL từ chối tệp > 8 MB (`E_SIDECAR_CORRUPT{reason:'too_large'}`), độ sâu JSON > 64, và SHALL không panic với đầu vào tùy ý (fuzz). | NFR-032 (áp dụng parser), Constitution 12.1 |

## 4. Tiêu chí chấp nhận
- **AC-P13-01** (REQ-P13-01, -02, -03) — Given session đã chỉnh 3 section, When lưu, Then tệp `IMG_0001.RAF.literaw.json` hợp lệ schema, sparse (không có trường bằng default), không chứa `:\`, `\\`, `/home/`, tên người dùng; `load(save(s)) == s`.
  - Kiểm chứng: TC-UNIT-SIDE-007, TC-INT-IO-013
- **AC-P13-02** (REQ-P13-04) — Given fixture có `params.tone.future_knob`, `ext.plugin_x`, và trường gốc `"ai_meta": {...}`, When mở, sửa `tone.shadows`, lưu, Then 3 trường lạ còn nguyên giá trị và vị trí cấp.
  - Kiểm chứng: TC-UNIT-SIDE-008
- **AC-P13-03** (REQ-P13-05) — Given fixture v1 (và v0-beta nếu có) + migration giả v1→v2 trong test, When nạp, Then snapshot `insta` khớp; tệp gốc không đổi tới khi có thay đổi; sau thay đổi có `.bak` = bản gốc byte-identical.
  - Kiểm chứng: TC-UNIT-SIDE-002
- **AC-P13-04** (REQ-P13-06) — Given sidecar `schema_version: 99`, When mở, Then session readonly, `dev_set_params` → `E_SIDECAR_NEWER`, mtime tệp không đổi sau 5 s.
  - Kiểm chứng: TC-UNIT-SIDE-003
- **AC-P13-05** (REQ-P13-07) — Given sidecar bị cắt cụt và `.bak` hợp lệ, When mở, Then params từ `.bak`, tồn tại `*.corrupt-<ts>` = bytes hỏng, thông báo `recovered:true`; Given không có `.bak`, Then default + thông báo, không crash.
  - Kiểm chứng: TC-UNIT-SIDE-004
- **AC-P13-06** (REQ-P13-08) — Given sidecar có `tone.shadows: 250` và `wb.mode: "x"`, When mở, Then shadows = 100 (kẹp), wb.mode = default, có 2 log `warn` với path.
  - Kiểm chứng: TC-UNIT-SIDE-009
- **AC-P13-07** (REQ-P13-09, -10) — Given fault injection: kill process tại các điểm {trước write tmp, giữa write, sau write trước fsync, sau fsync trước rename, sau rename} × 200 lần, When kiểm, Then sidecar luôn là bản cũ hoặc bản mới hoàn chỉnh (parse + schema OK), không còn tệp `.tmp` sau lần mở kế tiếp > 24 h.
  - Kiểm chứng: TC-UNIT-SIDE-001, TC-INT-IO-002
- **AC-P13-08** (REQ-P13-11) — Given clock giả, When patch tại t=0 rồi dừng, Then ghi tại t=1,0 s (±50 ms); When patch mỗi 100 ms liên tục 5 s, Then có lần ghi tại t ≤ 2,0 s và mỗi ≤ 2 s sau đó.
  - Kiểm chứng: TC-UNIT-SIDE-010
- **AC-P13-09** (REQ-P13-12) — Given 3 session có thay đổi chưa lưu, When thoát app, Then cả 3 sidecar đã ghi trước khi process kết thúc, tổng ≤ 1 s (SSD).
  - Kiểm chứng: TC-INT-IO-016 (đề xuất mới)
- **AC-P13-10** (REQ-P13-13) — Given 8 luồng (UI + batch) ghi cùng ảnh 1 000 lần, When kết thúc, Then tệp hợp lệ, nội dung = lần submit cuối, không lỗi chia sẻ tệp.
  - Kiểm chứng: TC-INT-IO-001
- **AC-P13-11** (REQ-P13-14, -24) — Given thư mục chỉ-đọc / share bị ngắt / đĩa đầy giả lập, When chỉnh, Then state `unsaved` + `E_SIDECAR_WRITE`, chỉnh sửa còn trong bộ nhớ, retry theo backoff; chọn "lưu dự phòng" → tệp ở `%LOCALAPPDATA%/LiteRAW/sidecars/`, mở lại ảnh nạp đúng.
  - Kiểm chứng: TC-INT-IO-004
- **AC-P13-12** (REQ-P13-15) — Given `.lock` của instance khác heartbeat 10 s trước, When mở, Then readonly + `E_SIDECAR_LOCKED`; heartbeat 130 s trước → mở bình thường và thay khóa.
  - Kiểm chứng: TC-UNIT-SIDE-011
- **AC-P13-13** (REQ-P13-16) — Given sidecar có `fast_hash` khác, When mở, Then params được áp, có cảnh báo `common.sidecar.source_changed`; lần ghi sau cập nhật `source`.
  - Kiểm chứng: TC-UNIT-SIDE-012
- **AC-P13-14** (REQ-P13-17, -18) — Given 60 patch `tone.shadows` cách 16 ms (cùng coalesceKey), When kiểm History, Then 1 entry với `old` = giá trị trước lần 1, `value` = lần 60; patch sau 900 ms → entry mới; kéo về đúng giá trị ban đầu → entry bị bỏ.
  - Kiểm chứng: TC-UNIT-SIDE-005
- **AC-P13-15** (REQ-P13-19) — Given proptest chuỗi ngẫu nhiên 500 thao tác {patch, undo, redo, goto, snapshot restore}, When so với mô hình tham chiếu (Vec trạng thái), Then trạng thái params, head, canUndo/canRedo khớp sau mỗi bước; `undo∘redo = id`. Qua IPC + store UI: TC-INT-IPC-012.
  - Kiểm chứng: TC-UNIT-SIDE-013, TC-INT-IPC-012, TC-UNIT-UI-004
- **AC-P13-16** (REQ-P13-20) — Given 5 000 patch khác path, When đo, Then RAM History ≤ 16 MB, ≥ 1 000 entry gần nhất còn undo được; sidecar chứa đúng 50 entry cuối; `history_persist=0` → không có `history.entries`.
  - Kiểm chứng: TC-UNIT-SIDE-005, TC-PERF-SIDE-002
- **AC-P13-17** (REQ-P13-21, -22) — Given 20 snapshot, When tạo thứ 21, Then `E_INVALID_ARG{max:20}`; khôi phục snapshot 3 → params = snapshot, 1 entry `source:'snapshot'`, undo về trạng thái trước; "Về ảnh gốc" → params default, undo được, snapshot còn.
  - Kiểm chứng: TC-UNIT-SIDE-014, TC-E2E-008
- **AC-P13-18** (REQ-P13-23) — Given ảnh chưa mở session, When `lib_set_rating(4)`, Then sidecar có `meta.rating: 4` sau ≤ 2 s, History không đổi; When xóa ảnh qua app, Then ảnh + sidecar + `.bak` vào Recycle Bin.
  - Kiểm chứng: TC-UNIT-SIDE-015
- **AC-P13-19** (REQ-P13-25) — Given `D:\Ảnh cưới\Chị Hạnh (NFD)\…\IMG 0001.RAF` dài > 260 ký tự, When lưu, Then sidecar `IMG 0001.RAF.literaw.json` tạo đúng cạnh ảnh, đọc lại được.
  - Kiểm chứng: TC-UNIT-SIDE-006, TC-INT-IO-005
- **AC-P13-20** (REQ-P13-26) — Given fuzz loader 1 giờ (nightly 10 phút), Then 0 panic/timeout; tệp 9 MB → `too_large`.
  - Kiểm chứng: TC-UNIT-SIDE-016
- **AC-P13-21** (NFR-013) — Given 200 ảnh, When sync 1 thay đổi tới 200 sidecar, Then hoàn tất < 3 s (Tier B SSD).
  - Kiểm chứng: TC-INT-IO-012, TC-PERF-SIDE-001
- **AC-P13-22** (NFR-030, TC-E2E-006) — Given đang kéo slider, When kill -9, Then sidecar hợp lệ và chứa trạng thái ≤ 2 s trước crash (≤ 1 s nếu đã dừng kéo ≥ 1 s).
  - Kiểm chứng: TC-INT-IO-002, TC-E2E-006

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Load + migrate + validate sidecar 64 KB | ≤ 5 ms p95 | criterion | TC-PERF-SIDE-003 |
| Ghi 1 sidecar (serialize + tmp + fsync + rename) | ≤ 15 ms p95 SSD; ≤ 150 ms SMB | criterion / integration | TC-PERF-SIDE-001 |
| Sync 200 sidecar | < 3 s (NFR-013) | integration | TC-PERF-SIDE-001 |
| Autosave | debounce 1 s, max-wait 2 s | unit clock giả | TC-UNIT-SIDE-010 |
| Mất dữ liệu tối đa khi crash | ≤ 2 s thao tác (≤ 1 s sau khi dừng) — xem Q-P13-02 | kill test | TC-INT-IO-002 |
| Undo/redo (core, không gồm render) | ≤ 2 ms p95 | criterion | TC-PERF-SIDE-002 |
| History click → preview | ≤ 100 ms (cache hit, FR-151) | e2e | TC-PERF-PIPE-002 (P02) |
| RAM History | ≤ 16 MB/phiên | đo | TC-PERF-SIDE-002 |
| Kích thước sidecar điển hình | < 64 KB (≤ 8 MB tối đa) | fixture | TC-UNIT-SIDE-007 |
| Độ chính xác màu | Không áp dụng | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- Nhãn History: entry lưu `label_key` = tool-leaf (vd. `edit.basic.shadows` → UI hiển thị `<label>` + giá trị) hoặc key hành động mới `common.history.{open, preset_apply, reset_all, reset_section, auto_tone, auto_wb, snapshot_restore, paste_settings, crop, mask_add, mask_edit, mask_delete, retouch_apply, merged}` (đề xuất, chuỗi thường không phải tool-leaf) + `label_params` (vd. `{preset}`).
- Trạng thái lưu: `common.sidecar.{saved, saving, unsaved, readonly_newer, readonly_locked, take_over, source_changed, recovered_from_bak, reset_defaults_notice, save_fallback, save_fallback_done}`; tool-leaf (4 trường): `common.history.panel`, `common.history.snapshot_create`, `common.settings.history_persist`.
- Key lỗi đã có ở F04: `common.error.sidecar_newer|sidecar_corrupt|sidecar_locked|sidecar_write`.
- Hướng dẫn: `docs/09-user-guide/12-cau-hoi-thuong-gap#tep-literaw-json-la-gi`, `#khoi-phuc-chinh-sua` (Content bổ sung).
- Văn phong: trấn an ("Ảnh gốc của bạn không bị thay đổi").

## 7. Dữ liệu & hợp đồng
- `contracts/sidecar.schema.json` — JSON Schema 2020-12 (`$ref` tới `../../SPEC-P02-processing-graph-params/contracts/params.schema.json`).
- `contracts/sidecar_types.rs` — `SidecarDoc`, `SidecarStore`, `SidecarWriter`, `History`, `HistoryEntry`, `PatchOp`, `Snapshot`, `SoftLock`, `SidecarState`, lỗi.
- `contracts/migrations.md` — chính sách version, chuỗi migration, fixture, quy tắc tương thích.
- `contracts/fixtures/v1-minimal.literaw.json`, `contracts/fixtures/v1-full.literaw.json` — fixture hợp lệ.
- IPC (F04): `dev_undo`, `dev_redo` → `{paramsVersion, labelKey}`; `dev_history_list` → `{entries:{i,labelKey,labelParams?,t,source}[], head}`; `dev_history_goto{index}`; `dev_snapshot_create{name}` → `{snapshotId}`; `dev_snapshot_list|restore|rename|delete`; `dev_save_sidecar` → `{path}` (đường dẫn chỉ trả cho UI, không log); event `dev://sidecar-state`, `dev://history-changed`.

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: P02 (DevelopParams, ParamStore, ParamChange), P01 (`fast_hash`), F04 (IPC/lỗi/event), F06 (log che path). Tiêu thụ: U02 (meta), L0x (preset/sync), U0x (History panel), IMP-IO-011.
- Rủi ro: OneDrive/antivirus giữ handle làm rename thất bại → retry/backoff; đo trên Windows CI.
- Rủi ro: tệp tạm trong thư mục người dùng gây khó chịu (đồng bộ Dropbox) → tên ẩn `.~<name>.tmp`, xóa ngay khi xong.
- Rủi ro: khóa mềm trên NAS không tin cậy (đồng hồ lệch) → dùng heartbeat tương đối + "Tiếp quản" thủ công.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q-P13-01 — Autosave: 01_ARCH (800 ms) vs FR-153/NFR-030 (debounce 1 s) vs Concept §3 (≤ 2 s). Spec: debounce 1 s + max-wait 2 s. Cần đồng bộ 01_ARCH. — Tech Lead — S2
- [ ] Q-P13-02 — NFR-030 "mất tối đa 1 s thao tác khi crash" không đạt được khi đang kéo liên tục với debounce 1 s; spec cam kết ≤ 2 s (≤ 1 s sau khi dừng). Sửa NFR-030 hoặc thêm journal append-only (WAL) cho history? — PM + Tech Lead — S2
- [ ] Q-P13-03 — Undo "không giới hạn" (FR-150) vs 200 entry (06 §2) vs "N" (TC-UNIT-SIDE-005). Spec: ≥ 1 000 entry + 16 MB/phiên; lưu 50. Sửa 06 §2. — Tech Lead + PM — S2
- [ ] Q-P13-04 — Bố cục tài liệu: 06 §1.1 đặt `masks`, `retouch` ngang hàng `params`; P02 đặt trong `DevelopParams`. Spec giữ bố cục 06 trên đĩa và ánh xạ khi nạp; cân nhắc gộp vào `params` ở schema v2. — Tech Lead — S2
- [ ] Q-P13-05 — Namespace nhãn History: 06 §2 dùng `history.wb.set` (không tồn tại trong locales), API dùng `labelKey`; spec dùng tool-leaf + `common.history.*`. — Content + Tech Lead — S2
- [ ] Q-P13-06 — TC-UNIT-SIDE-004 kỳ vọng "backup `.bak`" khi sidecar hỏng; spec giữ `.bak` (bản tốt trước) và lưu bản hỏng thành `.corrupt-<ts>` để không mất `.bak`. Cập nhật TC. — QA — S2
- [ ] Q-P13-07 — Ví dụ sidecar 06 §1.1 dùng model `face-parsing-bisenet-r18` — thuộc danh sách ĐỎ (CelebAMask-HQ phi thương mại, BLK-008). Fixture của spec dùng tên model giả định trung lập; sửa ví dụ 06. — Legal + AI Lead — S2
- [ ] Q-P13-08 — `source.filename` lưu basename có thể chứa tên khách hàng (vd. "Chi Hanh.RAF") — chấp nhận vì sidecar nằm cạnh ảnh của chính người dùng, nhưng **không** được đưa vào gói chẩn đoán/log (F06). Xác nhận Legal (Luật 91/2025). — Legal — trước Beta
- [ ] Q-P13-09 — Khóa mềm `.lock` tạo thêm tệp trong thư mục người dùng; thay thế: lock trong SQLite cục bộ (chỉ chống 2 process cùng máy) + cảnh báo NAS. Tauri single-instance đã chặn 2 process cùng máy. — Tech Lead — S2
- [ ] Q-P13-10 — FR-181 "kiểu sidecar" chưa định nghĩa (tên? vị trí? định dạng?). Spec chỉ hỗ trợ `<file.ext>.literaw.json` + thư mục dự phòng. — BA — S2
