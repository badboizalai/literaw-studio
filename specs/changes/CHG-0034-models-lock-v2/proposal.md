---
id: CHG-0034
title: Nâng schema models.lock lên v2 (SPEC-M02 Q2) và speclint models hỗ trợ v2
spec: SPEC-F00
status: Approved
owner: Tech Lead + AI Eng (duyệt theo ủy quyền chủ dự án, 2026-12-22)
---
# CHG-0034 — `models.lock.schema.json` schema_version 2

## Vì sao
SPEC-M02 (Approved, CHG-0029) cần thêm vào lock các thông tin: phân phối (`url_path`, `bundled`), I/O và canary, yêu cầu runtime, thu hồi, blocklist GPU và `lock_seq` để chống rollback (REQ-M02-01/05, Q2, DEC-001). Schema F00 hiện tại đặt `schema_version` là `const 1` và `additionalProperties: false` ở mọi cấp, nên lock v2 (`SPEC-M02/contracts/models.lock.m02.example.json`) không qua được `speclint models`. Schema của F00 là hợp đồng của spec Approved, nên phải sửa qua CHG (Q2).

## Ảnh hưởng
- SPEC-F00: `contracts/models.lock.schema.json`, `contracts/speclint.rules.yaml` (thêm mã lỗi).
- Mã: `tools/speclint` (`models`, subcommand `models migrate-v2`) và bản sao `models/models.lock.schema.json`, `tools/speclint/speclint.rules.yaml`. Hai bản sao này hiện giống hệt hợp đồng F00 và phải được giữ đồng bộ.
- Task: T-M02-01. TC-UNIT-AIRT-007.
- Tương thích: lock v1 hiện tại (F03, hai entry `dev_only`) vẫn hợp lệ ở profile `dev` mà không cần sửa. CI `spec-gate.yml` chạy `--profile dev` nên không bị ảnh hưởng.
- Không đổi REQ/AC của F00 hay M02, không đổi tên file lock (DEC-001).

## Delta yêu cầu

### MODIFIED — `contracts/models.lock.schema.json`
1. `schema_version`: `const 1` → `enum [1, 2]`.
2. Thêm thuộc tính cấp gốc (đúng theo `SPEC-M02/contracts/models.lock.v2.schema.delta.json` → `top_level`): `lock_seq` (integer ≥ 1), `min_app_version` (string), `blocklist[]` (`vendor_id`, `device_ids`, `driver_min`, `driver_max`, `precision`, `models`, `reason`).
3. Cấp gốc thêm `allOf: [{ if: schema_version = 2, then: required [lock_seq] }]`.
4. `$defs.model` thêm các thuộc tính tùy chọn: `revoked`, `revoked_reason_key`, `classes`, `pre_post_impl`, `io` (`inputs`, `outputs`, `norm`, `color`, `canary`), `requirements` (`min_vram_mb`, `ram_mb`, `opset`, `ort_min`, `providers` ∈ {`directml`, `cpu`}, `est_ms`). Thêm `$defs.tensor` đúng như delta.
5. `$defs.file` thêm `url_path` (pattern `^v1/<id>/<version>/<file>`) và `bundled` (boolean).
6. Mọi trường v1 giữ nguyên, kể cả các luật `allOf` RED/YELLOW/dev_only.

### ADDED — luật ngữ nghĩa trong `speclint models`
- **MODEL_IO_MISSING** (error): ở lock `schema_version = 2`, entry `ship: true` phải có `io`, `requirements` và `pre_post_impl`, và mỗi file phải có `url_path` hoặc `bundled: true`. Luật này đặt trong speclint, không đặt trong JSON Schema, để có mã lỗi riêng. Cơ chế `flagged` hiện có sẽ ẩn lỗi MODEL_SCHEMA trùng cho cùng entry.
- Profile `release` với lock `schema_version = 1` → **MODEL_SCHEMA** (error): bundle release chỉ nhận v2 (Q2). Profile `dev` nhận cả v1 và v2.
- Thiếu `lock_seq` ở v2 → MODEL_SCHEMA (do schema bắt).

### MODIFIED — `contracts/speclint.rules.yaml`
- Thêm dòng `MODEL_IO_MISSING: { level: error, desc: "schema_version 2: ship=true entry lacks io / requirements / pre_post_impl, or a file has neither url_path nor bundled=true" }`.

### ADDED — `speclint models migrate-v2 [--lock FILE] [--out FILE]`
- Sửa ở mức văn bản: thay `"schema_version": 1` bằng `"schema_version": 2`, thêm `"lock_seq": 1` nếu chưa có, rồi parse lại để kiểm. Cách này giữ nguyên thứ tự khóa và định dạng. `serde_json` trong workspace không bật `preserve_order`, và bật nó sẽ đổi thứ tự map cho mọi crate.
- Không tự điền `io`/`requirements`/`pre_post_impl` vì không có giá trị mặc định đúng. Mỗi entry `ship: true` còn thiếu được liệt kê dạng warn để người làm điền tay.
- Mặc định ghi ra stdout; `--out` ghi ra file.

### MODIFIED — `Files:` của T-M02-01 (tasks.md SPEC-M02, sửa cùng PR hiện thực)
Thêm: `specs/features/SPEC-F00-monorepo-ci/contracts/speclint.rules.yaml`, `tools/speclint/speclint.rules.yaml`, `models/models.lock.schema.json` (bản sao, đồng bộ với F00), `tools/speclint/src/main.rs` và `tools/speclint/src/lib.rs` (dispatch `migrate-v2`). Thay đường dẫn `specs/changes/CHG-nnnn-models-lock-v2.md` bằng thư mục `specs/changes/CHG-0034-models-lock-v2/proposal.md`, vì speclint SPEC_LOCKED chỉ đọc dạng `CHG-*/proposal.md`.

## Ghi chú nhất quán (không sửa trong CHG này)
- SPEC-M02 spec.md §Contracts nói `models.lock.m02.example.json` có “khối `signature`/`revocations`”, nhưng file mẫu không có hai khối này. Chữ ký là file `.sig` riêng (plan §2.3), còn thu hồi là trường `revoked` ở từng entry. Schema v2 theo file mẫu và delta, không thêm `signature`/`revocations`.
- plan §2.3 ghi `io{…, layout, …}`, nhưng delta đặt `layout` trong `$defs.tensor`. Schema theo delta.

## Rủi ro & phương án lui
- Rủi ro thấp: chỉ thêm trường tùy chọn và nới `schema_version`. Lock v1 không đổi kết quả kiểm.
- Lui: revert PR hiện thực. Lock v1 vẫn hợp lệ với schema cũ.

## Sau khi duyệt
Đặt `status: Approved`. Sau đó T-M02-01 sẽ: viết TC-UNIT-AIRT-007 trước (`tools/speclint/tests/models_v2.rs`: v1 hợp lệ, v2 hợp lệ, v2 ship thiếu `io` → MODEL_IO_MISSING, v2 thiếu `lock_seq` → fail), cập nhật schema và hai bản sao, hiện thực luật và `migrate-v2`, sửa `docs/04-architecture/04_AI_SUBSYSTEM.md` §2–3 (Q14), rồi chạy speclint với lock F03 (v1, dev) và file mẫu M02 (v2).
