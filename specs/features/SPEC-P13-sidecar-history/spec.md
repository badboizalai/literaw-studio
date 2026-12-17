---
id: SPEC-P13
title: Sidecar `.literaw.json` (JSON Schema 2020-12, version + migration, autosave nguyên tử) + History/Undo/Snapshot
status: Approved
version: 0.4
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
  - Schema chi tiết mask/retouch (M01/R0x). P13 lưu thêm **phong bì tham chiếu AI** (`face_ref`, `maskset_hash` — REQ-P13-27…30) và section `heal` (schema của M06); nội dung mask/retouch/heal vẫn thuộc M01/R0x/M06.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-P13-01 | Ubiquitous | Sidecar SHALL nằm cạnh ảnh với tên `<tên tệp gốc kèm đuôi>.literaw.json` (vd. `IMG_0001.RAF.literaw.json`), UTF-8 không BOM, JSON pretty indent 2, kết thúc bằng `\n`, hợp lệ theo `contracts/sidecar.schema.json` (Draft 2020-12). | 06_DATA_MODEL §1, ADR-007 |
| REQ-P13-02 | Ubiquitous | Sidecar SHALL chứa `schema_version` (u32, hiện tại **3**), `app{name,version}`, `source{filename, size, fast_hash, kind, camera, orientation}`; SHALL không chứa đường dẫn tuyệt đối, tên người dùng OS hay tên máy. | Constitution 1.4, TC-INT-IO-013 |
| REQ-P13-03 | Ubiquitous | `params` SHALL lưu sparse theo P02 (trường bằng default bị bỏ); `masks`, `retouch`, `heal` lưu ở gốc tài liệu (06 §1.1) theo phong bì P02 (params/2), không lồng trong `params` (DEC-160); mask/retouch AI SHALL tuân REQ-P13-28 — P13 SHALL validate dạng `ai` (task, face_ref, maskset_hash) nhưng không validate nội dung `classes` (thuộc M01/M04/R0x); loader SHALL điền default. | 06 §1.2, REQ-P02-04 |
| REQ-P13-04 | Ubiquitous | Loader SHALL giữ nguyên mọi trường không biết (ở mọi cấp, kể cả trong `params` do bản app mới hơn cùng `schema_version` thêm) và ghi lại chúng không đổi khi lưu. | 06 §1.2–1.3 (forward-compat) |
| REQ-P13-05 | Event | WHEN mở ảnh có sidecar `schema_version` < hiện tại, loader SHALL áp chuỗi migration thuần `v(n)→v(n+1)` trong bộ nhớ (gồm migration thật `migrate_v1_to_v2` — REQ-P13-34 — và `migrate_v2_to_v3` — REQ-P13-38); tệp trên đĩa chỉ được ghi (ở version hiện tại) khi có thay đổi đầu tiên, sau khi đã tạo `.bak` từ bản gốc. | 06 §1.3, NFR-066 |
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
| REQ-P13-23 | Ubiquitous | `meta` (rating **0..5**, flag ∈ {pick, reject, null}, color_label, keywords, caption, `context_id`, `last_batch_id`; trạng thái loại SHALL chỉ biểu diễn bằng `flag = reject`) SHALL lưu trong sidecar, cập nhật qua `SidecarStore::update_meta` (không cần session mở), không tạo entry History; khi ảnh bị đổi tên/di chuyển/xóa qua app, sidecar (+ `.bak`) SHALL đi kèm (xóa → Recycle Bin). | FR-013, FR-018 |
| REQ-P13-24 | Optional | WHERE thư mục ảnh không ghi được, hệ thống SHALL cho phép lưu sidecar dự phòng tại `%LOCALAPPDATA%/LiteRAW/sidecars/<fast_hash>.literaw.json` và tự nạp bản này khi mở ảnh có cùng `fast_hash` (ưu tiên sidecar cạnh ảnh nếu có). | TC-INT-IO-004, FR-181 |
| REQ-P13-25 | Ubiquitous | Đường dẫn ảnh/sidecar SHALL hỗ trợ Unicode (NFC/NFD), > 260 ký tự, UNC; tên sidecar SHALL được tạo từ đúng tên tệp gốc (không chuẩn hóa lại). | NFR-027, TC-UNIT-SIDE-006, TC-INT-IO-005 |
| REQ-P13-26 | Ubiquitous | Loader SHALL từ chối tệp > 8 MB (`E_SIDECAR_CORRUPT{reason:'too_large'}`), độ sâu JSON > 64, và SHALL không panic với đầu vào tùy ý (fuzz). | NFR-032 (áp dụng parser), Constitution 12.1 |
| REQ-P13-27 | Ubiquitous | Sidecar SHALL lưu tham chiếu mặt dưới dạng `face_ref` = `{ faceId: string (hex 16–32 ký tự), bboxNorm: [x, y, w, h] ∈ [0,1]⁴ (hệ toạ độ ảnh sau orientation) }`, **không** lưu `face_index`, **không** lưu landmark, **không** lưu ảnh/pixel mặt (khớp M03 plan §6). `faceId` do M03 cấp (ổn định trong cache của cùng `analysis_ctx_hash`); `bboxNorm` là khoá phụ để ghép lại khi `faceId` không còn. | CHG-002, DEC-034, M03 Q7 |
| REQ-P13-28 | Ubiquitous | Layer/mask AI trong `masks[]` và `retouch.layers[]` SHALL có dạng (khớp M04 `mask-format.md` §6): `"ai": { "task": "face_parts" \| "person" \| "subject" \| "sky", "classes": [string], "model": "<id>@<version>", "capability": "full" \| "lite" \| "cpu", "maskset_hash"?: "blake3:<hex>" }`; `face_ref` SHALL nằm ở **cấp mask/layer** (anh em với `ai`, không lồng trong `ai` — DEC-151): bắt buộc khi `ai.task = "face_parts"`; bị cấm khi `ai.task ∈ {person, subject, sky}`. `maskset_hash` là tham chiếu **hash** tới entry `AiResultCache` (M02) — sidecar **không** chứa pixel mask AI. Trường `ai.face_index` và `task: "face_parsing"` bị loại (loader từ chối ghi mới; gặp ở tệp sửa tay → coi là trường lạ: giữ, không dùng, `warn`). | CHG-002, DEC-033 |
| REQ-P13-29 | Event | WHEN mở ảnh có `face_ref`, hệ thống SHALL ghép theo thứ tự: (1) `faceId` trùng một mặt trong `FaceSet` hiện tại; (2) nếu không, IoU(`bboxNorm`, hộp mặt) lớn nhất ≥ 0,5 (loại trừ mặt đã ghép; hoà → mặt có `confidence` cao hơn); (3) nếu không, layer SHALL ở trạng thái `unbound` (giữ nguyên dữ liệu, không áp dụng, UI báo "không tìm thấy khuôn mặt" — không xoá). Khi ghép qua (2), lần ghi sau SHALL cập nhật `faceId`/`bboxNorm` mới (log `info` có path, không có tên tệp/đường dẫn). | CHG-002, REQ-M03-15 |
| REQ-P13-30 | Event | WHEN `maskset_hash` có trong sidecar nhưng entry cache không có (máy khác, cache bị xoá) hoặc hash khác (model/provider khác — DEC-033), hệ thống SHALL tính lại mask (A03), dùng kết quả mới, đánh dấu "đã tính lại" (cờ runtime) và cập nhật `maskset_hash` ở lần ghi kế tiếp; edit người dùng trên mask (`adjust`, `invert`, `opacity`, `feather`, brush delta RLE của M01) SHALL được giữ nguyên. | CHG-002, DEC-033 |
| REQ-P13-31 | Ubiquitous | Section `ai` ở gốc `params` (`ai.face`, `ai.parsing` — CHG-001) SHALL được lưu theo quy tắc sparse (REQ-P13-03); trường không biết trong `ai.*` SHALL được giữ (REQ-P13-04). | CHG-002 |
| REQ-P13-32 | Ubiquitous | `SIDECAR_SCHEMA_VERSION` = 3 (v2: CHG-002; v3: CHG-006 — REQ-P13-38); `sidecar.schema.json` `$id` …/sidecar/3.json, `$ref` params trỏ `params/2.json` (đồng bộ P02). `json_pointer` của History/Snapshot SHALL cho phép `/params`, `/masks`, `/retouch`, `/heal`. Entry History v1 chứa path `.../ai/face_index` SHALL được migrate cùng (REQ-P13-34). | CHG-002, CHG-006 |
| REQ-P13-34 | Event | WHEN nạp sidecar v1, `migrate_v1_to_v2` (thuần, `fn(Value)->Result<Value,MigrateError>`) SHALL: (1) với mỗi mask/layer có `ai.face_index = k`: bỏ `face_index`, sinh `face_ref = { faceId: "legacy:k", bboxNorm: null }` ở cấp mask/layer (DEC-151) (trạng thái `unbound-legacy`), `task: "face_parsing"` → `"face_parts"`, `classes: ["skin"]` → `["face_skin"]`, thêm `capability: "full"`; (2) khi M03 xong `FaceSet`, layer `legacy:k` SHALL được ghép theo thứ tự mặt trong FaceSet hiện tại nếu `k < n_faces` (ghi `faceId`/`bboxNorm` thật ở lần lưu kế tiếp), ngược lại `unbound` (không xoá); (3) áp cùng biến đổi cho `history[].patch` và `snapshots[].state.{masks,retouch}` — entry History không biến đổi sạch SHALL bị bỏ kèm `warn` (không mất params hiện tại); (4) đặt `schema_version = 2`, không đổi `params`. | CHG-002 |
| REQ-P13-35 | Event | WHEN đọc sidecar v1 có `meta.rating = -1`, `migrate_v1_to_v2` SHALL chuyển thành `rating = 0` và `flag = reject`, ghi log mức `info`. | CHG-004, DEC-043 |
| REQ-P13-36 | Ubiquitous | Sidecar SHALL có section `heal` (cùng cấp `params/masks/retouch`; phong bì = P02 `params/2.json#/properties/heal`, schema op theo `heal.schema.json` M06 — DEC-160), tối đa 1000 op/ảnh; History SHALL ghi 1 entry/op. | CHG-006, DEC-063 |
| REQ-P13-37 | Ubiquitous | Tham số layer retouch SHALL là số nguyên 0–100 (trừ trường góc/toạ độ do spec R0x định nghĩa); thứ tự layer SHALL theo DEC-074. | CHG-006, DEC-074, DEC-078 |
| REQ-P13-38 | Event | WHEN đọc sidecar v2, hệ thống SHALL migrate sang v3 (`migrate_v2_to_v3`: thêm `heal` rỗng, `meta.context_id` = null, làm tròn tham số retouch thực), giữ bản `.bak`. | CHG-006 |
| REQ-P13-39 | Ubiquitous | Sidecar SHALL có `meta.context_id` (string\|null, mặc định null); ghi khi người dùng chọn ngữ cảnh (L04); SHALL KHÔNG đổi `params_hash` và không tạo entry History params. | CHG-006, DEC-095 |
| REQ-P13-40 | Unwanted | IF `meta.context_id` trỏ tới profile đã bị gỡ/vô hiệu THEN hệ thống SHALL giữ nguyên id trong sidecar, dùng `none` khi phân giải và ghi log `warn` (cảnh báo "ngữ cảnh bị tắt/không còn"; REQ-L04-10). | CHG-006 |
| REQ-P13-41 | Ubiquitous | `meta.last_batch_id?` (ULID/UUID) SHALL được ghi cùng lần ghi nguyên tử với params và entry History của lô (`SidecarStore::apply_batch_patch(patch, batch_id)`, không qua `update_meta`); SHALL không làm đổi `schema_version`; loader SHALL giữ nguyên khi không biết. Entry History của lô SHALL có `batch_id?` cùng giá trị và `label_key = common.history.paste_settings`. | CHG-008, DEC-106 |
| REQ-P13-42 | Event | WHEN hoàn tác lô `batchId`, `SidecarStore` SHALL khôi phục params trước lô cho ảnh có `meta.last_batch_id == batchId`; ảnh có `last_batch_id` khác (đã chỉnh/đồng bộ tiếp) SHALL giữ nguyên và được báo `edited_after_batch`. | CHG-008, DEC-106 |
| REQ-P13-43 | Ubiquitous | Sidecar SHALL có trường `process_version` (u32 ≥ 1, mặc định 1) ghi tại lần ghi đầu của ảnh và giữ nguyên khi chỉnh tiếp; loader SHALL chọn bộ hằng DRT/hệ số tone (SPEC-P05) theo `process_version`, nên ảnh cũ không đổi màu khi thuật toán tone đổi sau Beta; thiếu trường ⇒ coi là 1 (thêm tùy chọn, không tăng `schema_version`); giá trị lớn hơn bản app hỗ trợ ⇒ `readonly` như REQ-P13-06. DRT/hệ số bị đóng băng trước Beta (S8). | Q-P05-13 REQ-P05 DRT |

## 4. Tiêu chí chấp nhận
- **AC-P13-01** (REQ-P13-01, -02, -03) — Given session đã chỉnh 3 section, When lưu, Then tệp `IMG_0001.RAF.literaw.json` hợp lệ schema, sparse (không có trường bằng default), không chứa `:\`, `\\`, `/home/`, tên người dùng; `load(save(s)) == s`.
  - Kiểm chứng: TC-UNIT-SIDE-007, TC-INT-IO-013
- **AC-P13-02** (REQ-P13-04) — Given fixture có `params.tone.future_knob`, `ext.plugin_x`, và trường gốc `"ai_meta": {...}`, When mở, sửa `tone.shadows`, lưu, Then 3 trường lạ còn nguyên giá trị và vị trí cấp.
  - Kiểm chứng: TC-UNIT-SIDE-008
- **AC-P13-03** (REQ-P13-05) — Given fixture v1 (`v1-full`, `v1-minimal`, `v1-face-index`; và v0-beta nếu có) + `migrate_v1_to_v2`/`migrate_v2_to_v3` thật, When nạp, Then snapshot `insta` khớp; tệp gốc không đổi tới khi có thay đổi; sau thay đổi có `.bak` = bản gốc byte-identical.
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
- **AC-P13-18** (REQ-P13-23) — Given ảnh chưa mở session, When `lib_set_rating(4)`, Then sidecar có `meta.rating: 4` (miền 0..5; loại chỉ bằng `flag = reject`, `rating = -1` bị từ chối bởi schema) sau ≤ 2 s, History không đổi; When xóa ảnh qua app, Then ảnh + sidecar + `.bak` vào Recycle Bin.
  - Kiểm chứng: TC-UNIT-SIDE-015, TC-UNIT-SIDE-024
- **AC-P13-19** (REQ-P13-25) — Given `D:\Ảnh cưới\Chị Hạnh (NFD)\…\IMG 0001.RAF` dài > 260 ký tự, When lưu, Then sidecar `IMG 0001.RAF.literaw.json` tạo đúng cạnh ảnh, đọc lại được.
  - Kiểm chứng: TC-UNIT-SIDE-006, TC-INT-IO-005
- **AC-P13-20** (REQ-P13-26) — Given fuzz loader 1 giờ (nightly 10 phút), Then 0 panic/timeout; tệp 9 MB → `too_large`.
  - Kiểm chứng: TC-UNIT-SIDE-016
- **AC-P13-21** (NFR-013) — Given 200 ảnh, When sync 1 thay đổi tới 200 sidecar, Then hoàn tất < 3 s (Tier B SSD).
  - Kiểm chứng: TC-INT-IO-012, TC-PERF-SIDE-001
- **AC-P13-22** (NFR-030, TC-E2E-006) — Given đang kéo slider, When kill -9, Then sidecar hợp lệ và chứa trạng thái ≤ 2 s trước crash (≤ 1 s nếu đã dừng kéo ≥ 1 s).
  - Kiểm chứng: TC-INT-IO-002, TC-E2E-006
- **AC-P13-23** (REQ-P13-27, -28, -29) — Given fixture `v2-faces` (3 layer `face_parts` có `face_ref`) và FaceSet mới có thêm/bớt mặt, When mở, Then ghép theo `faceId` rồi IoU ≥ 0,5; không ghép được → `unbound` (dữ liệu giữ nguyên, không xoá); tệp ghi không chứa `face_index`, landmark hay pixel mặt; `face_ref` thiếu ở `task=face_parts` hoặc có ở `task=person|subject|sky` → bị loại bởi validate.
  - Kiểm chứng: TC-UNIT-SIDE-021, TC-UNIT-SIDE-022
- **AC-P13-24** (REQ-P13-30, -31, -32) — Given sidecar có `maskset_hash` không có trong cache / khác model, When mở, Then mask được tính lại, edit người dùng (brush delta, feather, opacity) giữ nguyên, `maskset_hash` cập nhật ở lần ghi kế; `ai.face`/`ai.parsing` lưu sparse, trường lạ trong `ai.*` còn nguyên; `schema_version = 3`.
  - Kiểm chứng: TC-UNIT-SIDE-022, TC-UNIT-SIDE-008
- **AC-P13-25** (REQ-P13-34, -35, -38) — Given `v1-face-index` (có `face_index`, `rating = -1`, History chứa path `.../face_index`), When nạp, Then qua `migrate_v1_to_v2` → `migrate_v2_to_v3`: `face_ref = legacy:k`, `task`/`classes` đổi, `rating = 0` + `flag = reject`, `heal` rỗng, `meta.context_id = null`, tham số retouch làm tròn; entry History không chuyển được bị bỏ kèm `warn`; tệp gốc không đổi tới khi có thay đổi, `.bak` = v1 byte-identical; proptest migrate không panic trên Value tùy ý; app v1/v2 mở tệp v3 → `readonly` + `E_SIDECAR_NEWER`.
  - Kiểm chứng: TC-UNIT-SIDE-016, TC-UNIT-SIDE-020, TC-UNIT-SIDE-023, TC-UNIT-SIDE-024
- **AC-P13-26** (REQ-P13-36, -37, -39, -40) — Given 1000 op `heal` và layer retouch có tham số thực, When lưu/nạp, Then ≤ 1000 op, 1 entry History/op, tham số retouch là số nguyên 0–100, thứ tự layer theo DEC-074; đổi `meta.context_id` không đổi `params_hash`, không tạo entry History; `context_id` trỏ profile đã gỡ → id giữ, resolve `none`, log `warn`.
  - Kiểm chứng: TC-UNIT-SIDE-025 (đề xuất)
- **AC-P13-27** (REQ-P13-41, -42) — Given lô `B1` áp cho 3 ảnh, trong đó 1 ảnh được chỉnh tiếp bởi lô `B2`, When hoàn tác `B1`, Then 2 ảnh khôi phục params trước lô, ảnh thứ 3 giữ nguyên và báo `edited_after_batch`; `apply_batch_patch` ghi params + `meta.last_batch_id` + 1 entry History trong một lần ghi nguyên tử; loader cũ giữ `last_batch_id` (round-trip trường lạ).
  - Kiểm chứng: TC-UNIT-SIDE-026 (đề xuất), TC-INT-BAT (U08)
- **AC-P13-28** (REQ-P13-43) — Given sidecar không có `process_version` và sidecar `process_version: 1`, When mở rồi ghi lại, Then cả hai render bằng bộ DRT v1 và sau ghi có `process_version: 1`; Given app giả lập có DRT v2, Then ảnh `process_version: 1` vẫn dùng DRT v1 (ΔE00 = 0 so với golden cũ), ảnh mới ghi `process_version: 2`; `process_version: 99` ⇒ readonly.
  - Kiểm chứng: TC-UNIT-SIDE-027 (đề xuất)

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
- `contracts/fixtures/v1-minimal.literaw.json`, `contracts/fixtures/v1-full.literaw.json` — fixture v1 hợp lệ (giữ làm đầu vào migration); CHG-002 thêm `v1-face-index.literaw.json`, `v2-full.literaw.json`, `v2-faces.literaw.json` (tạo khi hiện thực T-P13-CHG2-02).
- IPC (F04): `dev_undo`, `dev_redo` → `{paramsVersion, labelKey}`; `dev_history_list` → `{entries:{i,labelKey,labelParams?,t,source}[], head}`; `dev_history_goto{index}`; `dev_snapshot_create{name}` → `{snapshotId}`; `dev_snapshot_list|restore|rename|delete`; `dev_save_sidecar` → `{path}` (đường dẫn chỉ trả cho UI, không log); event `dev://sidecar-state`, `dev://history-changed`.

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: P02 (DevelopParams, ParamStore, ParamChange), P01 (`fast_hash`), F04 (IPC/lỗi/event), F06 (log che path). Tiêu thụ: U02 (meta), L0x (preset/sync), U0x (History panel), IMP-IO-011.
- Rủi ro: OneDrive/antivirus giữ handle làm rename thất bại → retry/backoff; đo trên Windows CI.
- Rủi ro: tệp tạm trong thư mục người dùng gây khó chịu (đồng bộ Dropbox) → tên ẩn `.~<name>.tmp`, xóa ngay khi xong.
- Rủi ro: khóa mềm trên NAS không tin cậy (đồng hồ lệch) → dùng heartbeat tương đối + "Tiếp quản" thủ công.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-P13-01 — Autosave: 01_ARCH (800 ms) vs FR-153/NFR-030 (debounce 1 s) vs Concept §3 (≤ 2 s). Spec: debounce 1 s + max-wait 2 s. Cần đồng bộ 01_ARCH. — Tech Lead — S2 → **Chốt 2026-12-17:** Debounce 1 s + max-wait 2 s; 01_ARCH sửa 800 ms → 1 s (follow-up).
- [x] Q-P13-02 — NFR-030 "mất tối đa 1 s thao tác khi crash" không đạt được khi đang kéo liên tục với debounce 1 s; spec cam kết ≤ 2 s (≤ 1 s sau khi dừng). Sửa NFR-030 hoặc thêm journal append-only (WAL) cho history? — PM + Tech Lead — S2 → **Chốt 2026-12-17:** Cam kết ≤ 2 s khi đang kéo liên tục (≤ 1 s sau khi dừng); NFR-030 sửa theo (follow-up). Không thêm WAL ở MVP.
- [x] Q-P13-03 — Undo "không giới hạn" (FR-150) vs 200 entry (06 §2) vs "N" (TC-UNIT-SIDE-005). Spec: ≥ 1 000 entry + 16 MB/phiên; lưu 50. Sửa 06 §2. — Tech Lead + PM — S2 → **Chốt 2026-12-17:** Theo spec: ≥ 1 000 entry + 16 MB/phiên, lưu 50; 06 §2 sửa 200 → theo spec (follow-up).
- [x] Q-P13-04 — Bố cục tài liệu: 06 §1.1 đặt `masks`, `retouch` ngang hàng `params`; P02 đặt trong `DevelopParams`. Spec giữ bố cục 06 trên đĩa và ánh xạ khi nạp; cân nhắc gộp vào `params` ở schema v2. — Tech Lead — S2 → **Chốt 2026-12-17:** Giữ bố cục 06 trên đĩa (`masks`, `retouch` ngang hàng `params`), ánh xạ khi nạp; gộp vào `params` xét ở schema v2.
- [x] Q-P13-05 — Namespace nhãn History: 06 §2 dùng `history.wb.set` (không tồn tại trong locales), API dùng `labelKey`; spec dùng tool-leaf + `common.history.*`. — Content + Tech Lead — S2 → **Chốt 2026-12-17:** Dùng tool-leaf + `common.history.*` (`labelKey`); 06 §2 sửa `history.wb.set` (follow-up).
- [x] Q-P13-06 — TC-UNIT-SIDE-004 kỳ vọng "backup `.bak`" khi sidecar hỏng; spec giữ `.bak` (bản tốt trước) và lưu bản hỏng thành `.corrupt-<ts>` để không mất `.bak`. Cập nhật TC. — QA — S2 → **Chốt 2026-12-17:** Giữ `.bak` (bản tốt trước), bản hỏng lưu `.corrupt-<ts>`; TC-UNIT-SIDE-004 cập nhật (follow-up).
- [x] Q-P13-07 — Ví dụ sidecar 06 §1.1 dùng model `face-parsing-bisenet-r18` — thuộc danh sách ĐỎ (CelebAMask-HQ phi thương mại, BLK-008). Fixture của spec dùng tên model giả định trung lập; sửa ví dụ 06. — Legal + AI Lead — S2 → **Chốt 2026-12-17:** Fixture dùng tên model trung lập; 06 §1.1 thay `face-parsing-bisenet-r18` (danh sách ĐỎ) bằng tên trung lập (follow-up).
- [x] Q-P13-08 — `source.filename` lưu basename có thể chứa tên khách hàng (vd. "Chi Hanh.RAF") — chấp nhận vì sidecar nằm cạnh ảnh của chính người dùng, nhưng **không** được đưa vào gói chẩn đoán/log (F06). Xác nhận Legal (Luật 91/2025). — Legal — trước Beta → **Chốt 2026-12-17:** Chấp nhận lưu basename trong sidecar (cạnh ảnh của người dùng) nhưng cấm đưa vào gói chẩn đoán/log (F06); Legal xác nhận trước Beta như mục xác minh V-P13-Q08.
- [x] Q-P13-09 — Khóa mềm `.lock` tạo thêm tệp trong thư mục người dùng; thay thế: lock trong SQLite cục bộ (chỉ chống 2 process cùng máy) + cảnh báo NAS. Tauri single-instance đã chặn 2 process cùng máy. — Tech Lead — S2 → **Chốt 2026-12-17:** Giữ `.lock` mềm cạnh sidecar (cảnh báo khi trên NAS/mạng); Tauri single-instance chặn 2 process cùng máy; không dùng lock SQLite vì không bảo vệ trường hợp ổ chia sẻ.
- [x] Q-P13-10 — FR-181 "kiểu sidecar" chưa định nghĩa (tên? vị trí? định dạng?). Spec chỉ hỗ trợ `<file.ext>.literaw.json` + thư mục dự phòng. — BA — S2 → **Chốt 2026-12-17:** MVP chỉ hỗ trợ `<file.ext>.literaw.json` + thư mục dự phòng; "kiểu sidecar" khác (FR-181) hoãn v1.1, FR-181 sửa theo (follow-up).
