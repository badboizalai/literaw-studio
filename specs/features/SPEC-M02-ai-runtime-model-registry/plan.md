---
id: PLAN-M02
spec: SPEC-M02
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-M02 (AI runtime, registry, tải lười, license gate, provider)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Model bundled/tải một lần có đồng ý; `literaw-ai` không có mã mạng; Air-gapped; không gửi tensor/landmark/mask (REQ-M02-09/17) |
| 2 Không phá hủy | ✔ | Thu hồi model không xóa chỉnh sửa/mask cache (REQ-M02-19); file model ghi nguyên tử |
| 3 Hiệu năng | ✔ | Lazy load, không tăng RAM idle; VRAM budget; unload idle; ưu tiên hàng đợi |
| 5–6 i18n/tooltip | ✔ | Key `common.settings.ai.*`, dialog, lỗi `common.error.*` (DEC-011) |
| 8 License gate | ✔ | 3 license + verdict + approval kiểm ở CI (F00) **và** runtime (`LicenseGate`) |
| 9 Clean-room | ✔ | Chỉ dùng ORT/`ort`/DirectML (MIT) + tài liệu công khai; không đọc mã GPL (darktable-ai) |
| 12 Ổn định & ký | ✔ | Canary + fallback + `catch_unwind`; lock ký ed25519, chống rollback; file model sha256 |
| 13 Quy trình | ✔ | ADR-013 Accepted (có điều kiện) — Q1; schema v2 qua CHG vào SPEC-F00 ở T-M02-01 trước khi sửa schema — Q2 |

## 2. Thiết kế
### 2.1 Thành phần (C4 component — crate `literaw-ai`; trait ở `literaw-ai::runtime`, re-export `literaw-core::ai`)
```mermaid
flowchart TD
  subgraph app[literaw-app]
    CMD[commands ai_*] --> SVC
    NET[net::HttpModelFetcher<br/>allowlist host, proxy, timeout 10s] 
    SET[Settings: ai.provider, ai.adapter (follow_pipeline), ai.force_fp32, privacy.air_gapped]
  end
  subgraph ai[literaw-ai]
    SVC[InferenceService<br/>priority queue, cancel, catch_unwind] --> POOL[SessionPool<br/>≤2 resident, idle 60s]
    SVC --> RC[AiResultCache<br/>impl AiCachePort, khóa P02, zstd, 2GB LRU]
    POOL --> SEL[ProviderSelector<br/>DXGI enum, blocklist, canary, ai-health.json]
    POOL --> BUD[VramBudgeter<br/>DXGI QueryVideoMemoryInfo 5s]
    POOL --> REG[ModelRegistry]
    REG --> GATE[LicenseGate]
    REG --> STORE[ModelStore<br/>%LOCALAPPDATA%/LiteRAW/models]
    REG --> LOCK[LockLoader<br/>bundled include_bytes + signed update]
    DL[ModelDownloader<br/>Range resume, sha256 stream, atomic rename] --> STORE
    DL -->|trait ModelFetcher| NET
    SEL --> BK{{InferenceBackend}}
    BK --> ORT_DML[OrtBackend DirectML]
    BK --> ORT_CPU[OrtBackend CPU]
  end
  subgraph core[literaw-core]
    TR[trait InferenceBackend, Session, TensorView]
  end
  M03[SPEC-M03 FaceAnalyzer] --> SVC
  M04[SPEC-M04 PersonParser] --> SVC
```
- **Trait ở `literaw-ai::runtime`** (`literaw-core::ai` re-export, CHG-0037) để M03/M04 test bằng mock backend (không cần GPU) — 01_REPO_STRUCTURE §3.
- **`unsafe`** chỉ trong `literaw-ai::provider::dxgi` (COM DXGI) và nơi `ort` yêu cầu; mỗi chỗ có `// SAFETY:`.

### 2.2 Luồng nạp model (ensure → session)
```mermaid
sequenceDiagram
  participant F as Feature (M03/M04)
  participant S as InferenceService
  participant R as ModelRegistry
  participant G as LicenseGate
  participant St as ModelStore
  participant P as SessionPool
  F->>S: request(task, model_id, inputs, priority, cancel)
  S->>R: resolve(model_id, prefs)
  R->>G: check(entry, build_profile, now)
  G-->>R: Allowed | Denied(reason)
  R->>St: locate(file for precision) (bundled → store)
  alt absent
    R-->>F: Err(ModelRequired{size, license}) → UI dialog
  else present
    R->>St: verify sha256 (lần đầu/tiến trình, cache theo (path,size,mtime))
    R-->>S: ResolvedModel{path, io, requirements}
    S->>P: get_or_create(model, provider, precision)
    P->>P: canary nếu (model, adapter, driver, prec) chưa có trong ai-health.json
    S->>P: run(inputs) [ai-pool]
    P-->>S: outputs | Err → fallback chain (§2.5)
  end
```

### 2.3 Lock v2 & chữ ký
- Bundled: `models/models.lock.json` (lọc `ship: true` bởi `license-models --profile release`, REQ-F00-16) nhúng `include_bytes!` vào `literaw-ai` → toàn vẹn nhờ Authenticode của exe (không cần chữ ký riêng cho bản bundled).
- Cập nhật từ mạng (tùy chọn, cùng lịch update check): `GET {MODELS_HOST}/v1/models.lock.json` + `.sig` (ed25519 trên **byte chính xác** của file, không canonical hóa lại; xác minh bằng `ed25519-dalek` — ADR-010, đã có trong BOM; không dùng định dạng minisign — Q11). Kiểm: chữ ký với `MODELS_PUBKEYS` (2 khóa: hiện tại + dự phòng, như updater 07_SEC §4) → `lock_seq` tăng nghiêm ngặt → `schema_version` hỗ trợ → mọi entry mới qua `LicenseGate` (bản cập nhật không thể nới quyền: entry không có trong bundled chỉ được thêm nếu `ship: true` và qua gate). Lưu `%LOCALAPPDATA%/LiteRAW/models/models.lock.json` + `.sig`; khi khởi động chọn bản có `lock_seq` lớn hơn trong {bundled, cached-đã-ký}.
- Thu hồi: `revoked: true` + `revoked_reason_key` (i18n) trong entry; kill-switch chỉ chặn **chạy mới** (REQ-M02-19).
- Trường v2 (chi tiết `contracts/models.lock.v2.schema.delta.json`): `lock_seq`, `files[].url_path`, `files[].bundled`, `io{inputs,outputs,norm,layout,canary}`, `requirements{min_vram_mb, ort_min, opset, providers, est_ms}`, `revoked`, `classes`, `pre_post_impl` (tên adapter Rust ở M03/M04, để kiểm tương thích).

### 2.4 Tải lười
- `ModelDownloader` (trong `literaw-ai`, không I/O mạng trực tiếp) gọi `ModelFetcher::get_range(url, from, if_range_etag) -> Stream<Bytes>` do `literaw-app::net` hiện thực (allowlist host, proxy hệ thống, TLS rustls, connect timeout 10 s, read timeout 30 s, header `User-Agent: LiteRAW/<ver>` không định danh người dùng, không cookie).
- Thuật toán mỗi file: kiểm dung lượng trống ≥ `size × 1,1 + 100 MB` (thiếu → `E_MODEL_DOWNLOAD{reason:'disk'}`; không dùng `E_EXPORT_DISK` vì khác ngữ cảnh) → mở `<name>.part` (+ `<name>.part.meta` lưu ETag, offset, sha256 state không lưu được → **tính lại sha256 phần đã có** khi resume, chi phí nhỏ) → stream ghi + băm → kiểm `size`, `sha256` → `fsync` → rename nguyên tử → cập nhật `state.json` (absent/ready/update).
- Retry: 3 lần backoff 1/2/4 s cho lỗi mạng/5xx; 4xx (404/403) không retry → `E_MODEL_DOWNLOAD{reason:'http_<code>'}`.
- Một download tại một thời điểm (hàng đợi FIFO); hủy: dừng stream, giữ `.part` (resume lần sau) trừ khi người dùng chọn "Xóa".
- Nhập offline: gói `.lrmodels` = zip (không nén lại ONNX) chứa `manifest.json` {id, version, files[{name, sha256}]}; giải nén vào thư mục tạm cùng ổ, kiểm sha256 với **lock đang hiệu lực** (không tin `manifest.json`), rename. Chặn zip-slip (tên file chỉ `[A-Za-z0-9._-]`), giới hạn tổng kích thước ≤ 1 GB.

### 2.5 Chọn provider & fallback
```
// adapter pipeline đã biết hoặc người dùng chọn adapter: [DmlGpu(adapter đó), Cpu] (CHG-0037)
providers_auto = [DmlGpu(dGPU lớn nhất), DmlGpu(iGPU), Cpu]        // ADR-013; DmlGpu chỉ khi entry.requirements.providers ∋ "directml" (DEC-052)
filter: bỏ adapter trong blocklist(vendor_id, device_id, driver_range) ; bỏ adapter WARP/"Microsoft Basic Render" (trừ CI test)
for each (prov, prec) in candidates(model):           // prec: fp16 chỉ cho DmlGpu nếu model có file fp16 & tier ≥ B & !force_fp32 (mặc định true), rồi fp32; Cpu luôn fp32
    if ai_health.is_bad(model, prov.adapter, driver, prec): continue
    sess = try create(prov, prec)            // lỗi → health.mark_bad, continue
    if !canary_ok(sess): health.mark_bad; continue
    return sess
error: E_AI_FAILED{reason:'provider'} (không xảy ra với CPU EP trừ lỗi model)
```
- Canary: input cố định sinh xác định từ `io.canary.seed` (PCG32 → tensor), so output với `io.canary.expected_sha256_fp32` (CPU bit-exact) **hoặc** thống kê (`mean`, `max_abs` so CPU tham chiếu tính tại chỗ lần đầu) với `tol` (fp16: max_abs ≤ 1e-2 cho logits, landmark ≤ 0,5 px trên 256²). Đề xuất dùng so-với-CPU-tại-chỗ (không phụ thuộc bản CPU EP).
- `ai-health.json`: `{vendor_id, device_id, driver_version, model_id@ver, prec, status: pending|ok|bad, at, adapter}` (khớp theo năm trường đầu; `adapter` chỉ để chẩn đoán — CHG-0037); ghi `pending` (fsync) trước khi tạo session GPU/canary, đổi `ok`/`bad` sau; `pending` còn lại lúc khởi động = crash native ⇒ coi là `bad` (Q9); reset khi driver đổi; nút "Thử lại GPU" trong Cài đặt.
- Runtime fault (REQ-M02-13): bắt `Err`/NaN (scan output `is_finite`, SIMD) → chạy lại CPU một lần → phát `ai://runtime-changed` → đánh dấu `degraded` cho phiên.
- `catch_unwind` bao quanh `run` ở `InferenceService` (panic Rust trong binding) → `E_AI_FAILED{reason:'panic'}`; crash native trong driver: chấp nhận rủi ro ở 1.0 (worker process AI = IMP-AI-013, v1.1), giảm bằng CPU mặc định (DEC-052) + blocklist + `pending` trong `ai-health.json` (Q9).
- Thread: `ai-pool` = 1 luồng điều phối + ORT intra-op; DirectML dùng queue riêng (04_AI §4). Nếu `render-thread` báo frame > 50 ms khi AI chạy → hạ ưu tiên job nền (tín hiệu từ P02 `RenderScheduler`).

### 2.6 VRAM/RAM
- `VramBudgeter` đọc DXGI `QueryVideoMemoryInfo(LOCAL)` mỗi 5 s **chỉ khi runtime đã khởi tạo**; `ai_budget = min(0.4·Budget, 1.2 GB)`; nạp tuần tự + LRU, model kém ưu tiên quá ngân sách → CPU (DEC-035); báo VRAM AI đang giữ cho P11 (`MachineInfo.ai_resident_vram`) để `MemoryBudget` trừ khỏi preview — không có `GpuMemoryArbiter` riêng (Q6, REQ-P11-10).
- Ước lượng VRAM model = `requirements.min_vram_mb` (đo ở F03/model-qa) — ORT không báo chính xác; sau khi tạo đo delta `CurrentUsage` để hiệu chỉnh.
- `SessionPool`: LRU theo `last_used`; tối đa 2 resident (04_AI §1); idle > 60 s → drop; áp lực (Budget giảm, `DXGI_ERROR_DEVICE_REMOVED`) → drop toàn bộ session GPU.

### 2.7 AiResultCache (khung chung)
- Khóa REQ-M02-20: `CacheKey` do P02 tính (`analysis_key`/`mask_key`, đã merge ở `literaw-core::graph::cache`); `analysis_ctx_hash` (orientation, lens profile hash, cạnh dài 2048, `impl_version` A01) — **không** gồm `DevelopParams` sáng tạo, provider hay precision (DEC-033, DEC-069) → kéo slider không làm bẩn mask. M02 chỉ lưu/đọc theo khóa (`AiCachePort`).
- Bản ghi: header 64 byte (`magic`, version, key, task, payload_kind, bytes, created_at) + payload zstd (level 3). Định dạng payload: M03 `FaceSet` (bincode/serde, ≤ 64 KB/ảnh), M04 `MaskSet` (`SPEC-M04/contracts/mask-format.md`).
- Thư mục `cache/ai/<key[0..2]>/<key>.lrai`; index SQLite chung với thumbnail cache (`ai_cache(key, bytes, last_used)`); LRU 2 GB (FR-177 cho chỉnh). Ghi temp+rename.
- Không chứa ảnh gốc; mask/landmark là dữ liệu nhạy cảm (sinh trắc) → chỉ local, xóa được trong Cài đặt → "Xóa dữ liệu phân tích khuôn mặt" (BLK-011, Luật 91/2025 + NĐ 356/2025 — DEC-026).

### 2.8 Pipeline chuyển đổi & phát hành model (chung cho M03/M04/M05…)
| Bước | Công cụ | License (theo hiểu biết — xác minh ở T-M02-02, dev-only) | Ghi chú |
|---|---|---|---|
| Tải upstream ghim (URL + sha256) | `models/scripts/fetch_upstream.py` | — | Chỉ nguồn chính thức (02_AI_MODEL_LICENSE_MATRIX §2: không dùng mirror) |
| Giải nén `.task` (zip) | Python `zipfile` | PSF | |
| TFLite → ONNX (opset 17) | `tf2onnx` (hoặc công cụ F03 chọn) | Apache-2.0 **?** | Kế thừa từ `spikes/ai-bench/scripts/export_onnx.py` (F03) |
| Đơn giản hóa graph | `onnxsim` (onnx-simplifier) | Apache-2.0 **?** | Tùy chọn; chỉ nếu parity giữ |
| fp16 | `onnxconverter-common` (`keep_io_types=True`, block-list op nhạy cảm) | MIT **?** | |
| Kiểm | `onnx.checker`, `onnxruntime` (Python) | Apache-2.0 / MIT | |
| Reference | `ai-edge-litert` / `tflite-runtime` | Apache-2.0 **?** | Parity |
- Môi trường: venv riêng, `requirements.lock` với `--require-hashes`, chạy `python -I`; tooling **không phân phối**.
- Workflow `model-qa.yml` (DEC-006 bổ sung tên; Q trong tasks): nightly + PR chạm `models/**`: chuyển đổi lại → so số học với file trong lock (parity ngưỡng F03 §5) → canary CPU, WARP rơi về CPU → model-qa metrics (accuracy set chỉ chạy trên runner tự host có dữ liệu RESTRICTED — `07_TEST_DATA_MANAGEMENT` §6; CI công khai chỉ dùng ảnh tổng hợp/CC0).
- Phát hành: job `release.yml` (bước `models`): upload file vào R2 `literaw-models` theo `v1/<id>/<version>/<file>` (bất biến, `Cache-Control: public, max-age=31536000, immutable`), ký `models.lock.json` bằng khóa `MODELS_SIGNING_KEY` (environment `release`, reviewer bắt buộc), tăng `lock_seq`.

## 3. Contracts
- `contracts/ai_runtime.rs` (Rust traits/struct; chốt từ F03 `inference-backend.md`).
- `contracts/models.lock.v2.schema.delta.json` + `contracts/models.lock.m02.example.json`.
- `contracts/ipc-ai.md` (command/event/settings/error).
- `contracts/cdn-layout.md` (URL, chữ ký, gói offline, blocklist, ai-health).
- i18n keys: §6 spec.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit | `LicenseGate` bảng quyết định (verdict × ship × dev_only × approval hạn × revoked × profile) — proptest; verify chữ ký + `lock_seq`; cache key (độc lập DevelopParams và provider/precision, phụ thuộc model@version — DEC-069); i18n key lỗi | TC-UNIT-AIRT-001…004 |
| Unit | Provider selection với DXGI giả (mock adapters, blocklist, health) — bảng kỳ vọng | TC-UNIT-AIRT-005 |
| Unit | Downloader với `ModelFetcher` giả: resume, cắt kết nối, sai sha, 404, hủy, đĩa đầy | TC-UNIT-AIRT-006 |
| Integration | lock gate thực với file; sha256 sai → quarantine; tải từ mock CDN (`wiremock`/`axum` test server — dev-dep, license gate); Air-gapped; import offline; provider auto/cpu; fault-injection fallback; ưu tiên & hủy; thu hồi; model-qa | TC-INT-AIRT-001…011, TC-INT-AI-007/008/009 |
| Perf | Khởi tạo runtime, session cold, canary, sha256, overhead run, VRAM/RAM | TC-PERF-AIRT-001…004 |
| E2E | Dialog tải model vi/en (tauri-driver), chặn mạng đếm kết nối, About → Model AI | TC-E2E-AIRT-001…003 |
| Security | Lock sai chữ ký/rollback; zip-slip gói offline; ONNX lạ bị từ chối | TC-UNIT-AIRT-002, TC-INT-AIRT-006 |
- Fault injection: biến môi trường `LITERAW_AI_FAULT` chỉ biên dịch khi `cfg(any(test, feature = "fault-injection"))`; bản release không có.
- GPU thật: chạy trên ma trận M-I/M-B/M-A (BLK-007) ở nightly self-hosted; CI công khai = WARP + CPU (`ci-smoke`).

## 5. Rollout
- Feature flag `ai_runtime_v2` (Cargo feature) trong S4 đến khi AC M02 xanh; M03/M04 dùng mock backend trước.
- Migration: lock v1 (dev, F03) → v2: script `speclint models migrate-v2` thêm trường mặc định; bundle release chỉ chấp nhận v2.
- Settings mới có default; sidecar không đổi (M04 định nghĩa tham chiếu mask).
- Tương thích ngược cache: `AiResultCache` version trong header; khác → miss.

## 6. Rủi ro & spike
| Rủi ro | Giảm thiểu |
|---|---|
| DirectML không qua gate parity / cần WinML sau này | CPU fp32 mặc định (DEC-052); trait `InferenceBackend` cho phép thêm `WinMlBackend` qua CHG không đổi M03/M04 (ADR-013 §4) |
| DXGI budget sai trên iGPU (shared memory) | Dùng `NON_LOCAL` + giới hạn cứng 512 MB cho iGPU; đo ở M-I |
| `ort` RC đổi API | Ghim `=`; một module adapter `ort_backend.rs` cô lập |
| Driver crash native | Blocklist + health file + Q9 |
| CDN/R2 ngừng | Model Track A bundled; gói offline; mirror thứ hai (Q3) |
| Hash file khác do chuyển đổi không tái lập | So số học, không so byte; file phát hành là artefact đã ký, không build lại phía client |
