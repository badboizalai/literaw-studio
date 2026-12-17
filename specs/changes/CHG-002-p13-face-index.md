---
id: CHG-002
title: Sidecar schema — thay face_index bằng face_ref; tham chiếu mask AI (maskset_hash); schema_version 1 → 2
spec: SPEC-P13
status: Merged            # Draft|Review|Approved|Merged|Rejected
owner: Tech Lead (A/R) · AI Lead (C) · QA (C)
---
# CHG-002 — Sidecar: `face_ref`, tham chiếu mask AI, schema v2

> Nguồn: DEC-034 (CHG-002 cho P13), DEC-033 (cache mask AI theo hash ảnh + model@version). Spec đích: SPEC-P13 v0.1 → v0.2. Phối hợp: CHG-001 (node A01–A04, section `ai`), SPEC-M03 (REQ-M03-15, Q7), SPEC-M04 (Q9, `mask-format.md` §6), SPEC-M01 (mask engine, brush delta).

## Vì sao
- `06_DATA_MODEL` mẫu mask AI dùng `"ai": {"task":"face_parsing","classes":["skin"],"model":"...","face_index":0}`. `face_index` là **chỉ số vị trí** trong danh sách mặt do detector trả về: không ổn định khi số mặt đổi, khi model/ngưỡng đổi, hoặc khi cache được tính lại trên máy khác (M03 Q7). Retouch layer (`skin_smooth`...) trỏ nhầm mặt → sai ảnh người dùng.
- M03 đề xuất `face_ref {faceId, bboxNorm}` ghép lại bằng IoU ≥ 0,5; M04 cần thêm `task: 'face_parts'|'person'`, `classes` mới (`face_skin`, `hair`...) và `maskset_hash` để biết mask nào đã được tính bằng model nào (DEC-033: mở trên máy khác/cache trống → tính lại, IoU ≥ 0,98).
- Sidecar hiện không có chỗ cho các trường này: `masks`/`retouch` chỉ tham chiếu phong bì P02 (`params.schema.json#/properties/masks`), P13 "không định nghĩa chi tiết mask/retouch" (§2 Ngoài phạm vi). Đây là thay đổi **phá vỡ** (đổi tên/nghĩa trường, đổi cấu trúc) ⇒ theo `migrations.md` §1: tăng `schema_version` + viết `migrate_v1_to_v2`.

## Ảnh hưởng (FR/NFR/US/TC/contracts/code bị tác động)
- **Spec P13:** `spec.md` §2, §3 (REQ-P13-02, -03, -04, -05), §4 (AC-P13-03), §9; `plan.md` (schema/migration); `verification.md` (ma trận migration).
- **Spec P02:** `params.schema.json` `$id` `…/params/1.json` → `…/params/2.json`, `PARAMS_SCHEMA_VERSION` 1 → 2 (REQ-P02-03; quy ước liên đới "PARAMS_SCHEMA_VERSION tăng ⇒ SIDECAR_SCHEMA_VERSION tăng"); phối hợp CHG-001 (cộng thêm `ai`). Các `$ref` trong `sidecar.schema.json` (dòng 45, 46, 100, 101) phải trỏ `params/2.json`.
- **FR/NFR:** FR-150/-152 (sidecar), FR-067/-104 (parsing/face), NFR-066 (đọc ngược ≥ 2 phiên bản chính), NFR-029/-030 (độ bền sidecar), quyền riêng tư (không lưu landmark, không lưu pixel).
- **Contracts:** `SPEC-P13/contracts/sidecar.schema.json`, `sidecar_types.rs`, `migrations.md` (§2 chữ ký, danh sách migration), fixtures `v1-full.literaw.json`, `v1-minimal.literaw.json` (giữ làm đầu vào), thêm `v2-full.literaw.json`, `v2-faces.literaw.json`; `SPEC-M03/contracts/ipc-face.md` §4, `SPEC-M04/contracts/mask-format.md` §6 (đổi trạng thái đề xuất → tham chiếu CHG-002).
- **TC:** TC-UNIT-SIDE-002/-016 (migration, proptest không panic), mới: TC-UNIT-SIDE-020 (migrate face_index), -021 (ghép faceId), -022 (round-trip v2), TC-UNIT-SIDE-023 (mở v2 bởi bản app v1 → readonly).
- **Code:** `literaw-core::sidecar::{schema,migrate}`, `literaw-ai::face` (ghép IoU), `SidecarStore`.

## Delta yêu cầu
### ADDED
- REQ-P13-27 (đề xuất) (Ubiquitous): Sidecar SHALL lưu tham chiếu mặt dưới dạng `face_ref` = `{ faceId: string (hex 16–32 ký tự), bboxNorm: [x, y, w, h] ∈ [0,1]⁴ (hệ toạ độ ảnh sau orientation) }`, **không** lưu `face_index`, **không** lưu landmark, **không** lưu ảnh/pixel mặt (khớp M03 plan §6). `faceId` do M03 cấp (ổn định trong cache của cùng `analysis_ctx_hash`); `bboxNorm` là khoá phụ để ghép lại khi `faceId` không còn.
- REQ-P13-28 (đề xuất) (Ubiquitous): Layer/mask AI trong `masks[]` và `retouch.layers[]` SHALL có dạng (khớp M04 `mask-format.md` §6):
  `"ai": { "task": "face_parts" | "person" | "subject" | "sky", "classes": [string], "model": "<id>@<version>", "capability": "full" | "lite" | "cpu", "face_ref"?: FaceRef, "maskset_hash"?: "blake3:<hex>" }`. `face_ref` bắt buộc khi `task = "face_parts"`; bị cấm khi `task ∈ {person, subject, sky}`. `maskset_hash` là tham chiếu **hash** tới entry `AiResultCache` (M02) — sidecar **không** chứa pixel mask AI.
- REQ-P13-29 (đề xuất) (Event): WHEN mở ảnh có `face_ref`, hệ thống SHALL ghép như sau theo thứ tự: (1) `faceId` trùng với một mặt trong `FaceSet` hiện tại; (2) nếu không, IoU(`bboxNorm`, hộp mặt) lớn nhất ≥ 0,5 (loại trừ mặt đã ghép; hoà → mặt có `confidence` cao hơn); (3) nếu không, layer SHALL ở trạng thái `unbound` (giữ nguyên dữ liệu, không áp dụng, UI báo "không tìm thấy khuôn mặt" — không xoá). Khi ghép thành công qua (2), lần ghi sau SHALL cập nhật `faceId`/`bboxNorm` mới (và ghi `info` có path, không có tên tệp/đường dẫn).
- REQ-P13-30 (đề xuất) (Event): WHEN `maskset_hash` có trong sidecar nhưng entry cache không có (máy khác, cache bị xoá) hoặc hash khác (model/provider khác — DEC-033), hệ thống SHALL tính lại mask (A03), dùng kết quả mới, đánh dấu "đã tính lại" (cờ runtime, không bắt buộc ghi đĩa) và cập nhật `maskset_hash` ở lần ghi kế tiếp; edit người dùng trên mask (`adjust`, `invert`, `opacity`, `feather`, brush delta RLE của M01) SHALL được giữ nguyên.
- REQ-P13-31 (đề xuất) (Ubiquitous): Section `ai` ở gốc `params` (CHG-001: `ai.face`, `ai.parsing`) SHALL được lưu theo quy tắc sparse (REQ-P13-03); các trường không biết trong `ai.*` SHALL được giữ (REQ-P13-04).
- REQ-P13-32 (đề xuất) (Ubiquitous): `SIDECAR_SCHEMA_VERSION` = 2; `sidecar.schema.json` `$id` …/sidecar/2.json; `json_pointer` của History/Snapshot SHALL vẫn cho phép `/params|/masks|/retouch` (không đổi). Entry History đã lưu (v1) chứa path `.../ai/face_index` SHALL được migrate cùng (REQ-P13-34).

### MODIFIED
- REQ-P13-02: trước → "`schema_version` (u32, hiện tại 1) …" → sau → "`schema_version` (u32, hiện tại **2**) …".
- REQ-P13-03: trước → "`masks`, `retouch` lưu ở gốc tài liệu theo phong bì P02" → sau → thêm: "mask/retouch AI SHALL tuân REQ-P13-28 (đề xuất); P13 SHALL validate dạng `ai` (task, face_ref, maskset_hash) nhưng không validate nội dung `classes` (thuộc M01/M04/R0x)".
- REQ-P13-05 (đề xuất) (migration): trước → chuỗi `v(n)→v(n+1)`, có ví dụ giả v1→v2 trong test → sau → bổ sung **migration thật** `migrate_v1_to_v2` (REQ-P13-34); ví dụ giả v1→v2 trong `migrations.md` §5 SHALL bị thay bằng migration này.
- AC-P13-03: trước → "fixture v1 + migration giả v1→v2 trong test" → sau → "fixture v1 (`v1-full`, `v1-minimal`, thêm `v1-face-index`) + `migrate_v1_to_v2` thật; snapshot `insta` khớp; tệp gốc không đổi tới khi có thay đổi".
- §2 Ngoài phạm vi (dòng "Schema chi tiết mask/retouch (M01/R0x)"): trước → "P13 chỉ lưu theo phong bì P02" → sau → "P13 lưu thêm **phong bì tham chiếu AI** (`face_ref`, `maskset_hash`); nội dung mask/retouch vẫn thuộc M01/R0x".

### REMOVED
- Trường `ai.face_index` (số nguyên) trong mask AI/retouch layer — lý do: không ổn định (M03 Q7); thay bằng `face_ref`. Loader v2 SHALL từ chối ghi mới `face_index`; khi gặp ở tệp v2 do sửa tay SHALL coi là trường lạ (giữ nguyên, không dùng, `warn`).
- Trường `task: "face_parsing"` + `classes: ["skin"]` (06_DATA_MODEL) — thay bằng `task: "face_parts"`, `classes: ["face_skin"]` (M04 plan §6).

## Migration impact
- **`migrate_v1_to_v2(doc)`** (REQ-P13-34 (đề xuất), thuần, `fn(Value)->Result<Value,MigrateError>`, theo `migrations.md` §2):
  1. Với mỗi mask/layer có `ai.face_index = k`: bỏ `face_index`; sinh `face_ref` = `{ faceId: "legacy:k", bboxNorm: null }` ⇒ trạng thái `unbound-legacy` tới lần mở đầu tiên; `task: "face_parsing"` → `"face_parts"`; `classes: ["skin"]` → `["face_skin"]`; thêm `"capability": "full"`.
  2. Khi session mở ảnh và M03 chạy xong `FaceSet`, layer `legacy:k` SHALL được ghép theo **thứ tự mặt trong FaceSet cũ** (chỉ số k của FaceSet hiện tại, nếu `k < n_faces`) rồi ghi `faceId`/`bboxNorm` thật ở lần lưu kế tiếp; nếu `k ≥ n_faces` → `unbound` (không xoá).
  3. Áp cùng biến đổi cho `history[].patch` (path `.../face_index`) và `snapshots[].state.{masks,retouch}`; entry History không thể biến đổi sạch SHALL bị bỏ kèm `warn` (không mất params hiện tại).
  4. Đặt `schema_version = 2`; **không** đổi `params` (CHG-001 chỉ cộng thêm `ai`); `PARAMS_SCHEMA_VERSION` 1 → 2 chỉ để đồng bộ `$id` (không có migrate params nào khác trong v2).
- **Quy trình ghi:** theo `migrations.md` §3: nạp + migrate trong bộ nhớ, tệp v1 giữ nguyên tới khi có thay đổi; trước ghi v2 đầu tiên, sao `.bak` (REQ-P13-10) — `.bak` giữ bản v1 để lui.
- **Đọc xuôi/ngược:** app 1.0 cũ (đọc v1) mở sidecar v2 → `readonly` + `E_SIDECAR_NEWER` (REQ-P13-06), không phá. Vì app chưa phát hành trước 1.0 nên rủi ro thực tế thấp; nếu có sidecar `schema_version: 0` (beta) vẫn qua chuỗi v0→v1→v2 (Q mở trong `migrations.md` §1).
- **Dữ liệu người dùng:** không mất ảnh/mask; retouch gắn mặt có thể thành `unbound` nếu số mặt thay đổi; có test cho ca này (TC-UNIT-SIDE-021).
- **Fixture/CI:** thêm fixture `v1-face-index.literaw.json`, `v2-faces.literaw.json`; CI chạy toàn chuỗi migration trên mọi fixture (NFR-066); proptest `migrate_v1_to_v2` không panic với Value tùy ý (TC-UNIT-SIDE-016 mở rộng).
- **Schema version bump:** `SIDECAR_SCHEMA_VERSION` 1 → **2**; `PARAMS_SCHEMA_VERSION` 1 → **2** (đồng bộ, CHG-001).

## Rủi ro & phương án lui
- Ghép mặt sai (hai mặt gần nhau, faceId đổi): ghép IoU ≥ 0,5 + `confidence`; test với ảnh đám đông (M03 test set); người dùng có thể "gán lại mặt" (UX spec R0x) — nằm ngoài CHG này.
- Migration mất dữ liệu History: lui bằng `.bak` v1 và `.corrupt-<ts>`; test snapshot.
- Hai app version cùng thư mục (NAS): bản cũ chỉ đọc (readonly) — chấp nhận.
- `maskset_hash` lệch → tính lại tốn thời gian (A03 ≤ 0,5–1,6 s theo tier): chấp nhận, chạy nền (CHG-001 REQ-P02-30 (đề xuất)).
- **Lui toàn bộ:** nếu Rejected, giữ `face_index` + cảnh báo "không ổn định" trong R0x; không khuyến nghị.
- Cần xác nhận với Tech Lead: có phát tán sidecar v0 (beta) hay không (migrations.md §1).

## Tasks (liên kết tasks.md)
- T-P13-CHG2-01 — Cập nhật `sidecar.schema.json` (+ `$id` v2, `face_ref`, `ai`), `sidecar_types.rs` (`FaceRef`, `AiMaskRef`), `migrations.md` (v1→v2). Sonnet, medium.
- T-P13-CHG2-02 — Hiện thực `migrate_v1_to_v2` + fixture + `insta` snapshot + proptest (TC-UNIT-SIDE-016/-020/-023). Sonnet, high / Haiku (fixture).
- T-P13-CHG2-03 — `FaceRefResolver` (ghép faceId/IoU, trạng thái `unbound`) cùng M03 (liên kết T-M03-08) và M04 (T-M04-10).
- T-P13-CHG2-04 — Đồng bộ `params/2.json` (liên kết T-P02-CHG1-02), cập nhật `ipc-face.md` §4 và `mask-format.md` §6.
- Sau merge: SPEC-P13 → v0.2; chuyển CHG sang `changes/archive/`.

## Duyệt
PM: ___  Tech Lead: ___
