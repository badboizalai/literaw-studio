# Chính sách phiên bản & migration sidecar — SPEC-P13

Status: Draft · v0.4 (áp CHG-002/004/006/008) · Owner: Tech Lead · Liên quan: `06_DATA_MODEL §1.3`, NFR-066, REQ-P02-03, REQ-P13-04/05/06.

## 1. Hai loại thay đổi
| Loại | Ví dụ | `schema_version` | Hành động |
|---|---|---|---|
| **Tương thích** (thêm trường tùy chọn, thêm giá trị enum mới ở trường mà bản cũ bỏ qua được, thêm section params mới có default trung tính) | thêm `effects.halation.tint` | **không tăng** | Bản cũ giữ trường lạ (REQ-P13-04) và ghi lại nguyên văn; bản mới đọc được. |
| **Phá vỡ** (đổi tên/đơn vị/nghĩa, đổi cấu trúc, xóa trường, đổi default có nghĩa) | `wb.temp_k` → `wb.temperature` (mired) | **tăng +1** | Viết `migrate_vN_to_vN+1`, fixture, snapshot, cập nhật `params.schema.json` `$id` nếu params đổi. |

Quy ước liên đới: `PARAMS_SCHEMA_VERSION` (P02) tăng ⇒ `SIDECAR_SCHEMA_VERSION` tăng (một chuỗi migration duy nhất ở P13). Preset (L0x) có chuỗi riêng nhưng dùng lại hàm migration params (`migrate_params_vN`).

## 2. Hợp đồng hàm migration
- Chữ ký: `fn migrate_vN_to_vN1(doc: serde_json::Value) -> Result<serde_json::Value, MigrateError>`.
- **Thuần**: không I/O, không đồng hồ, không ngẫu nhiên, không đọc cài đặt; xác định.
- Chỉ thao tác `Value` (không dùng struct typed hiện tại — struct sẽ thay đổi trong tương lai).
- Giữ nguyên mọi trường không liên quan, kể cả trường lạ và `ext`.
- Áp cả cho `history.entries[*].patch` (đổi path/value) và `snapshots[*].state`; nếu không chuyển được entry history → bỏ history (giữ params/snapshot) + `warn` — không bao giờ fail cả tệp vì history.
- Đặt `schema_version = N+1` ở cuối; nếu có trường `$schema`, cập nhật thành `https://literaw.app/schema/sidecar/{N+1}.json`.
- Lỗi → `MigrateError{from, path, reason}` → loader xử lý như tệp hỏng (REQ-P13-07) nhưng **không đổi tên** tệp gốc (tệp không hỏng, chỉ chưa chuyển được) → mở readonly + báo lỗi; ghi log.

## 3. Quy trình ghi đĩa sau migration
1. Nạp + migrate trong bộ nhớ; tệp gốc giữ nguyên.
2. Thay đổi đầu tiên → `.bak` = bytes gốc (version cũ) → ghi version mới (REQ-P13-05/10).
3. Hạ cấp app: bản cũ gặp version mới → readonly (REQ-P13-06); người dùng có thể khôi phục thủ công từ `.bak` (FAQ hướng dẫn).

## 4. Hỗ trợ đọc ngược
- NFR-066: đọc ngược ≥ 2 phiên bản chính → giữ mọi hàm migration từ v1 vĩnh viễn (chi phí thấp); CI chạy toàn chuỗi trên fixture mỗi version.
- Bản beta (trước 1.0) nếu đã phát tán sidecar `schema_version: 0` → thêm `migrate_v0_to_v1` + fixture `v0-beta.literaw.json` (Q: Tech Lead xác nhận có phát tán hay không).

## 5. Fixture & test
| Thư mục | Nội dung |
|---|---|
| `crates/literaw-io/tests/fixtures/sidecars/v1/` | `minimal`, `full` (bản sao `contracts/fixtures/*`), `unicode-names`, `unknown-fields`, `out-of-range`, `history-200`, `snapshots-20`, `newer-v99`, `corrupt-truncated`, `corrupt-not-json`, `huge-9mb` (sinh lúc test) |
| `…/v2/`, `…/v3/` | tương tự, + `v1-face-index` làm đầu vào; kết quả kỳ vọng migrate v1→v2→v3 (`insta` snapshot) |

Test bắt buộc mỗi version mới: (a) `migrate(vN fixture)` snapshot; (b) `validate(sidecar.schema.json vN+1)` sau migrate; (c) round-trip `load → save → load` ổn định; (d) proptest: migrate không panic trên Value tùy ý (trả Err có kiểm soát) — TC-UNIT-SIDE-002, TC-UNIT-SIDE-016.

## 6. Migration thật hiện hành
- **`migrate_v1_to_v2`** (CHG-002/004; REQ-P13-34, -35): mỗi mask/layer có `ai.face_index = k` → bỏ `face_index`, `face_ref = {faceId:"legacy:k", bboxNorm:null}` đặt ở cấp mask/layer (anh em `ai`, DEC-151), `task: face_parsing → face_parts`, `classes: [skin] → [face_skin]`, thêm `capability: "full"`; `meta.rating = -1` → `rating = 0` + `flag = reject` (log `info`); áp cho `history[].patch` (path `.../face_index`) và `snapshots[].state.{masks,retouch}`; entry không biến đổi sạch → bỏ + `warn`; `params` không đổi (`PARAMS_SCHEMA_VERSION` 1 → 2 chỉ đồng bộ `$id`); đặt `schema_version = 2` (và `$schema` → `…/sidecar/2.json` nếu có).
- **`migrate_v2_to_v3`** (CHG-006; REQ-P13-38): thêm `heal` rỗng, `meta.context_id = null`, làm tròn tham số retouch thực thành nguyên 0–100; đặt `schema_version = 3` (và `$schema` → `…/sidecar/3.json` nếu có).
- Không có migration cho `meta.last_batch_id` / `history[].batch_id` (trường tuỳ chọn, CHG-008 — không tăng version).
- Fixture bổ sung: `v1-face-index`, `v2-full`, `v2-faces`; CI chạy toàn chuỗi trên mọi fixture (NFR-066); proptest `migrate_v1_to_v2`/`v2_to_v3` không panic (TC-UNIT-SIDE-016).

## 7. Ví dụ minh họa kỹ thuật (giả định, đã được thay bằng migration thật ở §6)
`v1 → v2`: đổi `params.wb.temp_k` (Kelvin) thành `params.wb.temperature_mired`:
```text
if let Some(k) = doc.pointer("/params/wb/temp_k").and_then(as_f64) {
    set("/params/wb/temperature_mired", round(1e6 / k, 1)); remove("/params/wb/temp_k");
}
for entry in history.entries: for op in entry.patch where op.path == "/params/wb/temp_k": chuyển value/old tương tự, đổi path.
for snap in snapshots: chuyển state.params.wb tương tự.
doc["schema_version"] = 2
```
