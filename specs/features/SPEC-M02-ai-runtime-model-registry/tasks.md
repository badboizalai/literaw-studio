---
id: TASKS-M02
spec: SPEC-M02
status: Active
---
# Tasks — SPEC-M02 (AI runtime)

Routing theo SDD §7.2: thiết kế lại/ADR = Opus high; FFI/concurrency/provider = Sonnet high (Opus nếu fail 2 lần); CRUD/IPC/UI = Sonnet medium; test từ AC/i18n = Haiku low–medium; chạy máy GPU thật, Legal, ký khóa = human. **DoD chung mọi task:** test viết trước (TC-ID trong comment); `cargo fmt`, `clippy -D warnings`; không `unwrap()` ngoài test; `// SAFETY:` cho mọi `unsafe` (DXGI/ort); không mã mạng trong `literaw-ai`; log không đường dẫn đầy đủ/không dữ liệu khuôn mặt; cập nhật `tasks.md`, RTM, `verification.md`; không sửa spec Approved (CHG). **Gate bắt đầu:** spec Approved (CHG-0029). Phụ thuộc ngoài M02 ghi trong `Depends` (F04/P02/P11 đã có mã hoặc spec Approved; D07 Draft).

```mermaid
flowchart LR
  01-->03-->04-->05-->09
  03-->06-->07-->09
  04-->08-->09-->10-->11
  02-->11-->12-->14-->16
  07-->12
  03-->13
  01-->15
  02-->15
  11-->15-->16
```

## T-M02-01 — CHG schema lock v2 vào SPEC-F00 + speclint `models` hỗ trợ v2
- **Refs:** REQ-M02-01, REQ-M02-05, Q2, Q14, DEC-001
- **Depends:** — (SPEC-F00 `license-models` đã có)
- **Files:** `specs/changes/CHG-0034-models-lock-v2/proposal.md`, `specs/features/SPEC-F00-monorepo-ci/contracts/speclint.rules.yaml`, `tools/speclint/speclint.rules.yaml`, `models/models.lock.schema.json`, `tools/speclint/src/{main,lib,models}.rs`, `tools/speclint/tests/{models.rs,gen_fixtures.py,fixtures/models/mixed/**}`, `specs/features/SPEC-F00-monorepo-ci/contracts/models.lock.schema.json` (chỉ sau khi CHG duyệt), `tools/speclint/src/models/**`, `tools/speclint/tests/models_v2.rs`, `docs/04-architecture/04_AI_SUBSYSTEM.md` (§2–3: bỏ mẫu `face-parsing-bisenet-r18`/`license{spdx,commercial_ok}`, `model://*` → theo lock v2 + `ipc-ai.md` — Q14)
- **Mô tả:** Soạn CHG theo `contracts/models.lock.v2.schema.delta.json`; sau duyệt: cập nhật schema (schema_version 1|2, `lock_seq`, `io`, `requirements`, `files[].url_path/bundled`, `revoked`, `blocklist`), luật "ship:true ở v2 phải có io/requirements/pre_post_impl"; `requirements.providers` ⊆ {`directml`,`cpu`}; subcommand `speclint models migrate-v2`; sửa doc 04_AI theo Q14.
- **Routing:** CHG: model=opus · effort=high · agent=spec-writer; code: model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-AIRT-007 (fixture v1 hợp lệ, v2 hợp lệ, v2 ship thiếu `io` → `MODEL_IO_MISSING`, `lock_seq` thiếu → fail)
- **DoD:** [x] CHG Approved trước khi sửa schema · [x] speclint xanh với lock F03 (v1 dev) và ví dụ v2
- **Trạng thái:** Done (PR #285)

## T-M02-02 — Xác minh license công cụ & crate ngoài BOM (license gate dev/runtime)
- **Refs:** Q11, Q12, plan §2.8, Constitution 8.1, ADR-010
- **Depends:** —
- **Files:** `docs/13-open-source/01_OSS_CATALOG.md` (§16 bổ sung — qua PR tài liệu), `deny.toml`, `models/scripts/requirements.lock`
- **Mô tả:** Xác minh license (nguồn chính) và chạy `cargo deny check` **trước khi** thêm vào `literaw-ai`/`literaw-app`: `reqwest`/rustls, `sha2`, `windows` (đã có trong `Cargo.lock`), `ed25519-dalek` (BOM, ADR-010 — Q11), `zstd` (mới), `ort =2.0.0-rc.15` (ADR-013), `wiremock` (dev); không dùng `minisign-verify` (Q11); Python: tf2onnx, onnx, onnxsim, onnxconverter-common, onnxruntime, ai-edge-litert. Ghi bảng + đề xuất cập nhật BOM (DEC-027).
- **Routing:** model=haiku · effort=low · agent=test-writer (soạn bảng) · human: Legal + Tech Lead duyệt
- **Test trước:** `cargo deny check licenses` xanh với crate mới (TC-INT-FND hiện có)
- **DoD:** [ ] Mỗi thành phần có license + link nguồn chính hoặc đánh dấu bị loại
- **Trạng thái:** Done (PR #179)

## T-M02-03 — `literaw-core::ai` traits + `LockEntry` serde + `license_gate` thuần
- **Refs:** REQ-M02-01, REQ-M02-02, REQ-M02-03, AC-M02-01, contracts/ai_runtime.rs
- **Depends:** T-M02-01
- **Files:** `crates/literaw-core/src/ai/{mod,tensor,backend,lock,gate,error}.rs`, `crates/literaw-core/tests/ai_gate.rs`
- **Mô tả:** Định nghĩa `InferenceBackend`, `Session`, `TensorView/Owned`, `Provider` (`DirectMl`, `OrtCpu` — không WinML/tract, ADR-013), `Precision`, `AiError` (thiserror) + map sang `ErrorCode`; parse lock v2 (serde, `deny_unknown_fields`); hàm thuần `license_gate`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-AIRT-001 (proptest bảng quyết định gate: verdict × ship × dev_only × approval(hạn) × revoked × profile × feature dev-models), TC-UNIT-AIRT-004 (mọi `AiError` map tới code có trong `error-codes.json` và key tồn tại vi/en)
- **DoD:** [x] `#![forbid(unsafe_code)]` ở module · [x] 100% nhánh gate được cover
- **Trạng thái:** Done (PR #203)

## T-M02-04 — `ModelRegistry` + `ModelStore` + sha256 verify + quarantine + lock bundled/cập nhật đã ký
- **Refs:** REQ-M02-01, REQ-M02-04, REQ-M02-05, REQ-M02-19, REQ-M02-26, AC-M02-02, AC-M02-03, AC-M02-11, AC-M02-15
- **Depends:** T-M02-03
- **Files:** `crates/literaw-ai/src/registry/{mod,store,lock_loader,signature}.rs`, `crates/literaw-ai/tests/registry.rs`, `crates/literaw-ai/build.rs` (include lock bundled)
- **Mô tả:** Nạp lock bundled (`include_bytes!`) và bản cập nhật cached (chọn `lock_seq` lớn hơn đã ký); `resolve()` theo thứ tự bundled → store; sha256 streaming lần đầu/tiến trình, cache `(size, mtime)`; sai → `.quarantine` + `Integrity`; `apply_signed_lock` (`ed25519-dalek`, chữ ký thô trên byte chính xác, 2 khóa riêng cho model, chống rollback, `min_app_version`); trạng thái `revoked` (mask cache giữ dùng được — Q8); `face_embed` chưa qua gate ≠ `Ready`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (security-sensitive → review Opus)
- **Test trước:** TC-UNIT-AIRT-002 (chữ ký sai/rollback/khóa dự phòng/`min_app_version`), TC-INT-AIRT-002 (1 byte sai → quarantine), TC-INT-AI-009, TC-INT-AIRT-010 (revoked: chặn chạy mới, mask cache vẫn đọc được), TC-UNIT-AIRT-009 (`face_embed` không qua gate → không `Ready`)
- **DoD:** [x] Khóa test riêng, không dùng khóa thật · [ ] review bảo mật Opus
- **Trạng thái:** Done (PR #247)

## T-M02-05 — `ModelDownloader` (resume, sha stream, retry, hủy, đĩa) với `ModelFetcher` giả
- **Refs:** REQ-M02-07, REQ-M02-08, AC-M02-05
- **Depends:** T-M02-04
- **Files:** `crates/literaw-ai/src/download/{mod,part}.rs`, `crates/literaw-ai/tests/download.rs`
- **Mô tả:** Theo plan §2.4: `.part` + `.part.meta` (ETag, offset), băm lại phần đã có khi resume, `If-Range`, kiểm size+sha256, `fsync` + rename; retry 1/2/4 s cho lỗi mạng/5xx, không retry 4xx; sai sha → tải lại từ đầu 1 lần; hủy giữ `.part`; kiểm dung lượng trống; hàng đợi 1 download.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-AIRT-006 (fetcher giả: cắt ở 40%/80%, ETag đổi → tải lại từ 0, 404, timeout, sha sai 2 lần, đĩa đầy, hủy ≤ 200 ms)
- **DoD:** [x] Không còn `.part` sau thất bại integrity · [x] tổng byte tải ≤ size × 1,05 khi resume
- **Trạng thái:** Done (PR #282)

## T-M02-06 — `ProviderSelector` (DXGI enum, blocklist, ai-health) + `OrtBackend` (DirectML/CPU) + canary
- **Refs:** REQ-M02-11, REQ-M02-12, REQ-M02-18, REQ-M02-22, REQ-M02-25, AC-M02-07, AC-M02-08, ADR-013
- **Depends:** T-M02-03 (ADR-013 Accepted có điều kiện — Q1)
- **Files:** `crates/literaw-ai/Cargo.toml`, `crates/literaw-ai/src/lib.rs`, `crates/literaw-ai/src/backend/mod.rs`, `crates/literaw-ai/src/provider/{mod,dxgi,blocklist,health}.rs`, `crates/literaw-ai/src/backend/ort_backend.rs`, `crates/literaw-ai/tests/provider.rs`
- **Mô tả:** Liệt kê adapter qua DXGI (`windows` crate, `unsafe` có SAFETY), bỏ WARP/Basic Render (trừ cfg test), áp blocklist, đọc/ghi `ai-health.json` (ghi `pending` trước tạo session GPU, `pending` sót lúc khởi động = `bad` — Q9); `ort =2.0.0-rc.15` (`default-features=false`, `std`, `load-dynamic`, `api-24`, `directml` chỉ Windows) + ORT 1.24.4 + DirectML 1.15.4 (ADR-013, DEC-008); DirectML chỉ khi `requirements.providers ∋ directml`, mặc định CPU fp32 (DEC-052); session options: không custom op, threads `clamp(cores−1,1,8)`, optimization `Level3`, deterministic CPU; canary so-với-CPU-tại-chỗ; fp16 (chỉ DML, `force_fp32=false`)→fp32→CPU. Port từ harness F03 (`spikes/ai-bench`) đã review, không copy mã spike chưa review.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-AIRT-005 (mock adapters: dGPU+iGPU, chỉ iGPU, blocklisted, health bad, health `pending` sót, entry chỉ `cpu`, force_fp32, pref cpu → bảng thứ tự kỳ vọng); TC-INT-AIRT-007 (Windows có GPU, nightly self-hosted)
- **DoD:** [ ] chạy trên WSL (CPU) và `windows-latest` (WARP: chỉ kiểm tra rơi về CPU) — mới chạy ORT CPU, DirectML và WARP trên máy Windows 11 thật; WSL với ORT thật và CI chưa · [x] log provider/node-per-EP mức debug
- **Trạng thái:** Done (PR #272)

## T-M02-07 — Fault injection + fallback runtime + `catch_unwind` + `ai://runtime-changed`
- **Refs:** REQ-M02-13, AC-M02-08, TC-INT-AI-007
- **Depends:** T-M02-06
- **Files:** `crates/literaw-ai/src/service/fallback.rs`, `crates/literaw-ai/src/fault.rs` (`cfg(any(test, feature="fault-injection"))`), `crates/literaw-ai/tests/fallback.rs`
- **Mô tả:** `LITERAW_AI_FAULT=canary_mismatch|run_error|nan|device_lost|panic`; NaN scan; chạy lại CPU 1 lần; đánh dấu degraded; phát event đúng 1 lần/model/phiên.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-AIRT-008 (1.000 lỗi ngẫu nhiên → 0 panic, kết quả = CPU parity)
- **DoD:** [x] feature `fault-injection` không có trong build release (kiểm bằng `cargo tree -e features` ở CI)
- **Trạng thái:** Done (PR #251)

## T-M02-08 — `VramBudgeter` + `SessionPool` (≤ 2 resident, idle 60 s, lazy DLL)
- **Refs:** REQ-M02-14, REQ-M02-15, AC-M02-09, Q6, DEC-035, REQ-P11-10
- **Depends:** T-M02-04, T-P11-06 (`MachineInfo.ai_resident_vram`)
- **Files:** `crates/literaw-ai/src/pool/{mod,budget}.rs`, `crates/literaw-ai/tests/pool.rs`
- **Mô tả:** DXGI `QueryVideoMemoryInfo` mỗi 5 s chỉ khi đã init; `ai_budget`; nạp tuần tự, model kém ưu tiên quá ngân sách → CPU (DEC-035); LRU unload; nạp `onnxruntime.dll` lazy (`ort` `load-dynamic`) lần đầu cần AI; `resident_mb()` báo cho P11 `MachineInfo.ai_resident_vram` (Q6 — không `GpuMemoryArbiter`).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-AI-008 (DLL chưa nạp khi idle; unload sau 60 s — dùng clock giả), TC-PERF-AIRT-001 (VRAM/RAM)
- **DoD:** [ ] RAM idle không đổi (đo ở `win-smoke`)
- **Trạng thái:** Done (PR #259)

## T-M02-09 — `InferenceService`: hàng đợi ưu tiên, latest-wins, hủy, ai-pool
- **Refs:** REQ-M02-16, AC-M02-10
- **Depends:** T-M02-05, T-M02-07, T-M02-08
- **Files:** `crates/literaw-ai/src/service/{mod,queue}.rs`, `crates/literaw-ai/tests/service.rs`, `crates/literaw-ai/benches/service.rs`
- **Mô tả:** BinaryHeap theo `Priority` + seq; coalesce theo `(session, task)`; `CancellationToken` kiểm giữa stage/tile (dùng `RunOptions::terminate` nếu `ort` ghim hỗ trợ — tùy chọn, không bắt buộc; Q10); tín hiệu hạ ưu tiên từ RenderScheduler (trait callback); đo overhead.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (concurrency)
- **Test trước:** TC-INT-AIRT-009 (job nền + tương tác; hủy ≤ 200 ms), TC-PERF-AIRT-003 (overhead ≤ 2 ms)
- **DoD:** [x] loom/không deadlock (test stress 10k yêu cầu) · [x] bench trong budget
- **Trạng thái:** Done (PR #290)

## T-M02-10 — `AiResultCache` (khóa blake3, zstd, LRU 2 GB, purge)
- **Refs:** REQ-M02-20, AC-M02-12, FR-177, REQ-P02-28, DEC-069
- **Depends:** T-M02-09, T-P02-18 (`AiCachePort`, `CacheKey`)
- **Files:** `crates/literaw-ai/src/cache/{mod,index}.rs`, `crates/literaw-ai/tests/cache.rs`
- **Mô tả:** `impl literaw_core::graph::AiCachePort` (đặt phần `impl` trong `literaw-core`, lưu trữ ở `literaw-ai` — CHG-0037) — khóa do P02 tính (không tự tính khóa); header 64 byte; zstd 3; index SQLite chung; temp+rename; LRU theo bytes; `purge_all`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-AIRT-003 (khóa P02 độc lập DevelopParams; đổi model version → miss, đổi provider/precision → hit (DEC-069); LRU; file hỏng → miss không panic)
- **DoD:** [x] fuzz 5 phút parser header (cargo-fuzz)
- **Trạng thái:** Done (PR #327)

## T-M02-11 — `literaw-app`: `net::HttpModelFetcher` + commands `ai_*` + events + Air-gapped + import offline
- **Refs:** REQ-M02-06, REQ-M02-07, REQ-M02-09, REQ-M02-10, REQ-M02-17, REQ-M02-23, contracts/ipc-ai.md
- **Depends:** T-M02-10, T-M02-02, T-F04-04, T-F04-05, T-F04-06
- **Files:** `crates/literaw-app/src/net/models.rs`, `crates/literaw-app/src/ipc/ai.rs`, `crates/literaw-app/src/ipc/{mod,commands,events}.rs` (đăng ký), `crates/literaw-app/tests/ai_ipc.rs`, `specs/features/SPEC-F04-typed-ipc/contracts/ipc-schema.json` + `ui/src/lib/ipc/bindings.ts` (sinh bởi `gen-contracts`)
- **Mô tả:** Fetcher HTTPS allowlist `{MODELS_HOST}` = `models.<domain>` từ `config/<env>.toml` (DEC-141), proxy, timeout; commands theo bảng (hủy qua `job_cancel` chung); `job://progress{kind:'download', current: modelId}`; Air-gapped → `E_NETWORK_OFF`; import `.lrmodels` (zip-slip, ≤ 1 GB, kiểm theo lock).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-AIRT-003 (luồng ensure→required→download→ready, terminal 1 lần), TC-INT-AIRT-004/005 (mock CDN `wiremock`), TC-INT-AIRT-006 (Air-gapped 0 kết nối; gói lạ bị từ chối; zip-slip)
- **DoD:** [x] `gen-contracts` diff = 0 · [x] không thêm permission Tauri `http`/`fs` rộng
- **Trạng thái:** Done (PR #340)

## T-M02-12 — UI: dialog tải model, Cài đặt AI, trạng thái/toast fallback (Svelte)
- **Refs:** REQ-M02-06, REQ-M02-13, REQ-M02-22, AC-M02-04, spec §6
- **Depends:** T-M02-11, T-M02-07, T-F04-08
- **Files:** `ui/src/lib/ai/{ModelDownloadDialog,AiSettings,AiStatusBadge}.svelte`, `ui/src/lib/ai/*.test.ts`
- **Mô tả:** Dialog (tên, dung lượng theo locale, 3 license, câu riêng tư, Tải/Hủy/Nhập offline), progress (aria), Cài đặt (provider, adapter, fp32, Air-gapped, Thử lại GPU, Xóa dữ liệu phân tích khuôn mặt), toast fallback một lần/phiên.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** Vitest + Testing Library: không gọi `ai_model_download` trước khi bấm Tải; focus trap; key i18n tồn tại (TC-UNIT-AIRT-008)
- **DoD:** [ ] không chuỗi hardcode · [ ] tooltip 4 trường mỗi control · [ ] tương phản AA
- **Trạng thái:** Done (PR #358)
- **Tồn đọng:** 3 component chưa được gắn vào app shell (chưa có trang Cài đặt/kho settings U09, chưa có plugin dialog cho `pickFile`); tooltip nút của dialog chỉ có `data-help-key`; toast fallback chưa có link guide (tooltip badge có). `ai.adapter` đang dùng `luidHash`, đổi sau khi khởi động lại Windows — cần id ổn định (CHG-0037).

## T-M02-13 — i18n vi/en + tooltip + mục sổ hướng dẫn "AI & quyền riêng tư"
- **Refs:** spec §6, Constitution 5–6, DEC-007, DEC-010, DEC-011
- **Depends:** T-M02-03
- **Files:** `locales/vi.json`, `locales/en.json`, `docs/05-ux/user-guide/vi/13-ai-va-quyen-rieng-tu.md`, `docs/05-ux/user-guide/en/13-ai-va-quyen-rieng-tu.md`
- **Mô tả:** Thêm key §6 (vi chuẩn, en cùng PR), tooltip ngắn ≤ 80 ký tự; guide anchors.
- **Routing:** model=haiku · effort=low · agent=i18n-translator; Opus review thuật ngữ
- **Test trước:** `pnpm i18n:check` (TC-UNIT-I18N hiện có) phải fail trước khi thêm key
- **DoD:** [ ] parity vi/en · [ ] tooltip ≤ 80 ký tự
- **Trạng thái:** Done (PR #318)
- **Câu hỏi mở:** `common.settings.about.models.*` (spec §6) bị schema i18n từ chối (nested too deep); chưa thêm, đã chốt `common.about.models.*` ở CHG-0104.

## T-M02-14 — About → Model AI & giấy phép + THIRD_PARTY_NOTICES model
- **Refs:** REQ-M02-21, AC-M02-13, Constitution 8.4
- **Depends:** T-M02-12, T-D07-03 (`tools/notices` đọc `models.lock.json` — DEC-149)
- **Files:** `ui/src/lib/about/ModelsLicenses.svelte`, `ui/src/lib/about/ModelsLicenses.test.ts`
- **Mô tả:** Bảng model ship (3 license, attribution) từ `ai_models_list`; key `common.about.models.*` (CHG-0104). Khối notices model do `tools/notices` (D07) sinh, M02 không viết generator riêng.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** Vitest bảng hiển thị 3 license từ mock `ai_models_list`; TC-E2E-AIRT-003 (tauri-driver mở About, đối chiếu lock)
- **DoD:** [ ] `THIRD_PARTY_NOTICES` có khối model (kiểm drift của D07)
- **Trạng thái:** Partial (PR #691)
- **Tồn đọng:** DoD `THIRD_PARTY_NOTICES` chờ T-D07-05 (`notices generate` còn là stub); TC-E2E-AIRT-003 cần Windows + tauri-driver (lock hiện chưa có entry `ship: true`); key là `common.about.models.*` thay cho đường dẫn ở spec §6 (CHG-0104, đã duyệt). Bản dev liệt kê mọi model trong lock; bản release chỉ nhúng `ship: true`.

## T-M02-15 — Pipeline model: `models/scripts/*`, workflow `model-qa.yml`, bước phát hành model trong `release.yml`
- **Refs:** REQ-M02-24, AC-M02-14, plan §2.8
- **Depends:** T-M02-11, T-M02-01, T-M02-02
- **Files:** `models/scripts/{fetch_upstream,convert,fp16,parity,canary}.py`, `models/scripts/requirements.lock`, `.github/workflows/model-qa.yml`, `.github/workflows/release.yml` (job `models`), `tools/sign-lock/` (nếu cần)
- **Mô tả:** Chuyển đổi tái lập từ upstream ghim (tái dùng script F03 đã review); so số học; canary CPU+WARP; upload R2 (bất biến) + ký lock + tăng `lock_seq` (environment `release`).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust; ký/khóa: human (QA/Release)
- **Test trước:** TC-INT-AIRT-011 (đổi 1 trọng số → fail)
- **DoD:** [ ] `python -I`, `--require-hashes` · [ ] không secret trong log · [ ] dữ liệu RESTRICTED không lên CI công khai
- **Trạng thái:** Done (PR #356)

## T-M02-16 — Perf & E2E ma trận GPU + tổng hợp verification
- **Refs:** spec §5, AC-M02-04, AC-M02-06, AC-M02-09, BLK-007
- **Depends:** T-M02-15, T-M02-14
- **Files:** `crates/literaw-ai/benches/*.rs`, `e2e/ai/*.spec.ts`, `specs/features/SPEC-M02-ai-runtime-model-registry/verification.md`
- **Mô tả:** Chạy TC-PERF-AIRT-001…004 trên M-I/M-B/M-A/CI; TC-E2E-AIRT-001…003; điền verification.
- **Routing:** chạy máy: human (QA) · tổng hợp: model=sonnet · effort=low
- **Test trước:** harness TC-PERF-AIRT-001…004 và TC-E2E-AIRT-001…003 viết trước và fail khi chưa có số đo; số GPU lệch §5 ⇒ CHG (Q5)
- **DoD:** [ ] mọi ô ngân sách có số hoặc lý do · [ ] model qua gate parity DML mới được thêm `directml` vào `requirements.providers` (DEC-052) · [ ] ký duyệt QA/TL
- **Trạng thái:** Partial (chờ Windows/QA và model ship)
