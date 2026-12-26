---
id: CHG-0071
title: "SPEC-P02 — đồng bộ tài liệu nguồn sự thật schema, định dạng patch 01_ARCH §6.1, ngân sách iGPU, PERF-05 và danh mục TC docs/08-qa"
spec: SPEC-P02
status: Draft
owner: Tech Lead
---
# CHG-0071 — Đồng bộ tài liệu hậu kỳ SPEC-P02 (nguồn sự thật schema & các mâu thuẫn tài liệu)

## 1. Bối cảnh
Sau khi hoàn tất triển khai toàn bộ `T-P02-01`…`T-P02-16` và `T-P02-18`…`T-P02-24` của `SPEC-P02` (Approved), `T-P02-17` tổng hợp các mâu thuẫn tài liệu và hạng mục follow-up đã được chốt trong `SPEC-P02/spec.md §9` (`Q-P02-01`…`Q-P02-13`) và `verification.md §6` (`Q-P02-14`) để đề xuất cập nhật tài liệu kiến trúc/QA mà không sửa trực tiếp `SPEC-P02/spec.md`.

## 2. Đề xuất thay đổi

### 2.1. Nguồn sự thật schema (`Q-P02-01`)
- **`docs/01-project/01_REPO_STRUCTURE.md` (§143) & `IMP-FND-007` / `IMP-TIP-003`:** cập nhật từ "`params.schema.json` là nguồn → `tools/gen-schema` sinh Rust/TS" sang **Rust (`crates/literaw-core/src/params`) + `schemars` là nguồn sự thật**, đồng bộ với `CLAUDE.md`, `03_REPO_LAYOUT.md` và `REQ-P02-01`. `contracts/params.schema.json` và `contracts/params.d.ts` là artefact sinh bởi `cargo run -p gen-contracts` và kiểm drift trên CI.

### 2.2. Định dạng patch trong `01_ARCHITECTURE_OVERVIEW.md` (`Q-P02-02`)
- **`docs/04-architecture/01_ARCHITECTURE_OVERVIEW.md` (§6.1):** thay ví dụ patch `{path, value}` (và path sai `tone.exposure`) bằng hợp đồng thực tế:
  - IPC `dev_set_params`: **JSON Merge Patch (RFC 7396)** (`null` = về default, nguyên tử).
  - History (`ParamChange` / `06_DATA_MODEL_FORMATS` §2): **JSON Patch (RFC 6902)** kèm giá trị `old` sinh từ `ParamStore::diff`.

### 2.3. Ngân sách cache iGPU trong `02_IMAGE_PIPELINE.md` (`Q-P02-06`)
- **`docs/04-architecture/02_IMAGE_PIPELINE.md` (§5):** bổ sung công thức ngân sách cache cho iGPU (bộ nhớ chia sẻ) = `min(0,25 · RAM khả dụng, 1 GB)`, bên cạnh GPU rời `min(0,45 · VRAM, 1,5 GB)` và CPU `512 MB` (`REQ-P02-13`, đã có test tại `TC-UNIT-PIPE-003`).

### 2.4. Phân biệt ngưỡng thiết kế & ngưỡng CI trong `PERF-05` (`Q-P02-05`)
- **`docs/08-qa/06_PERFORMANCE_TEST_PLAN.md` (PERF-05):** ghi rõ **33 ms p95** là mục tiêu thiết kế (`NFR-004`), còn **66 ms p95** là ngưỡng fail hồi quy trên máy CI Tier B; cả hai đo bằng `TC-PERF-PIPE-002`.

### 2.5. Thuật ngữ, BOM và công thức evict (`Q-P02-07`, `Q-P02-10`, `Q-P02-14`)
- **Glossary:** bổ sung 2 mục phân biệt `paramsVersion` (bộ đếm revision runtime của phiên chỉnh sửa, API v1; dự kiến đổi `paramsRev` ở API v2) với `PARAMS_SCHEMA_VERSION` (phiên bản schema dữ liệu, hiện hành = 2).
- **`docs/13-open-source/01_OSS_CATALOG.md` (§16 BOM):** đối chiếu bổ sung các crate nền đã dùng bởi `literaw-core` (`blake3`, `serde_json`, `tokio-util`, `rayon`, `ryu`; `JsonMergePatch` và LRU tự viết).
- **`contracts/graph_types.rs` (`Q-P02-14`):** cập nhật chú thích công thức evict trong contract từ `age × (1+level)/(1+priority)` sang quy tắc bậc ưu tiên tuyệt đối (`base N04–N06 > N08 > mask atlas > khác`) → level lớn → LRU khớp với `AC-P02-10`.

### 2.6. Đăng ký danh mục TC mới vào `docs/08-qa/`
- **Unit (`02_UNIT_TEST_PLAN.md`):** `TC-UNIT-PARAM-001`…`008`, `TC-UNIT-PIPE-008`…`013`, `TC-UNIT-PIPE-020`…`024`.
- **Integration (`03_INTEGRATION_TEST_PLAN.md`):** `TC-INT-PIPE-020`…`023`.
- **Performance (`06_PERFORMANCE_TEST_PLAN.md`):** `TC-PERF-PIPE-001`…`003`.

## 3. Ảnh hưởng & kiểm chứng
- Không sửa `SPEC-P02/spec.md` (Approved), không đổi schema hay mã sản phẩm.
- `speclint check specs docs` 0 lỗi.

## 4. Trạng thái
Draft — chờ Tech Lead / QA duyệt để áp dụng cập nhật các tài liệu liên quan.
