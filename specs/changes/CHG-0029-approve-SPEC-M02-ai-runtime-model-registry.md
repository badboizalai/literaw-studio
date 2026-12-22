---
id: CHG-0029
title: Duyệt SPEC-M02-ai-runtime-model-registry (đóng câu hỏi mở Q1..Q14, đồng bộ hợp đồng, Draft→Approved)
spec: SPEC-M02-ai-runtime-model-registry
status: Approved
owner: Tech Lead
---
# CHG-0029 — Duyệt SPEC-M02-ai-runtime-model-registry (Gate S1/S2)

> Thực hiện theo ủy quyền duyệt của chủ dự án (tiền lệ `8dd2b61` / `CHG-0001`, `CHG-0022`). Đã đóng toàn bộ câu hỏi mở Q1…Q14 trong `specs/features/SPEC-M02-ai-runtime-model-registry/spec.md`. Đã đối chiếu chéo với mã đã merge (`crates/literaw-app/src/ipc/{jobs,events}.rs`, `crates/literaw-core/src/graph/cache.rs`, `Cargo.lock`), ADR-013 (Accepted có điều kiện 2026-12-17), các DEC liên quan và các spec `Approved` (`SPEC-F00`, `SPEC-F03`, `SPEC-F04`, `SPEC-P02`, `SPEC-P11`). Sau đó chuyển `SPEC-M02` sang `Approved` (`spec.md` v0.3, `plan.md` v0.2; `tasks.md` → `Active` theo luật speclint), 16 task giữ `Todo`. Không sửa spec đã `Approved` nào. Không sửa `specs/README.md` hay `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md` (để đợt đồng bộ sau).

## 1. Quyết định đóng câu hỏi mở (Q1…Q14)

| Câu hỏi | Quyết định | Căn cứ & tác động |
|---|---|---|
| **Q1** (backend, fallback, precision, phiên bản) | Dùng `ort =2.0.0-rc.15` (`load-dynamic`, `api-24`, `directml` ở Windows) với ONNX Runtime 1.24.4 và DirectML 1.15.4. Thứ tự thử là `DML(dGPU) → DML(iGPU) → CPU`. DirectML chỉ dùng khi entry lock có `requirements.providers ∋ directml`, và chỉ thêm giá trị này sau khi model qua gate parity trên GPU thật. Trước đó **CPU fp32 là mặc định**. fp16 chỉ chạy trên DML sau parity; `ai.force_fp32` mặc định `true`. **1.0 không dùng WinML và `tract`.** | ADR-013 §1–6, DEC-008, DEC-052; U09 `settings.schema.json` (`force_fp32` mặc định `true`). Tác động: REQ-M02-11/12/18, AC-M02-07; `Provider` chỉ còn `DirectMl`/`OrtCpu`; enum `requirements.providers` = {`directml`,`cpu`}; `ai_get_runtime.provider` bỏ `winml`. Điều kiện của ADR-013 được biểu diễn bằng dữ liệu lock theo từng model, nên bật từng model không cần CHG. |
| **Q2** (schema lock v2) | **Theo đề xuất:** mở CHG vào SPEC-F00 ở T-M02-01 để nâng schema lên v2, giữ tên duy nhất `models/models.lock.json`. `speclint models` nhận cả v1 và v2. | DEC-001. F00 là spec Approved nên chỉ sửa schema sau khi CHG đó được duyệt. |
| **Q3** (domain CDN) | `{MODELS_HOST}` = `models.<var.domain>`, lấy từ allowlist `config/<env>.toml`. Test và tài liệu dùng `models.literaw.example`. | DEC-029, DEC-141. Tên thật chốt cùng BLK-003, không phải đổi spec. |
| **Q4** (đóng gói Track A) | **Theo đề xuất: đóng gói sẵn** khi entry `ship: true`. Track A tổng ≤ 25 MB; installer theo NFR-021 (≤ 150 MB). Hiện mọi entry còn `ship:false`, nên chưa bundle gì. Selfie Multiclass chỉ ship khi có xác nhận văn bản của Legal; nếu không, lùi về Selfie Segmenter 2 lớp. | Hiến chương 1.1, ADR-013 §8, DEC-052. |
| **Q5** (ngân sách §5) | Giữ số trong §5 làm mục tiêu chấp nhận. Đường CPU dựa trên số đo F03; đường GPU xác nhận ở T-M02-16. Nếu lệch thì mở CHG. | Giống cách xử lý hạng mục đo ở CHG-0001. |
| **Q6** (tổng VRAM) | **Không tạo `GpuMemoryArbiter`.** M02 báo `ai_resident_vram` cho P11 `MemoryBudget`, và P11 trừ phần này khỏi ngân sách preview. Model nạp tuần tự, giải phóng theo LRU; model kém ưu tiên vượt ngân sách thì chạy CPU. | SPEC-P11 REQ-P11-10 (Approved), DEC-035, REQ-P02-29. Tác động: REQ-M02-14, plan §2.6, `VramBudgeter::resident_mb`, T-M02-08 phụ thuộc T-P11-06. |
| **Q7** (Tier C) | **Theo đề xuất:** AI chạy theo yêu cầu, không tự phân tích khi mở ảnh, ưu tiên CPU. | NFR-025. |
| **Q8** (thu hồi) | **Theo đề xuất:** chặn chạy mới nhưng giữ mask đã cache để vẫn render/export được. Người dùng xóa được bằng `ai_cache_purge`. | Hiến chương 2, 07_SEC §5. Nếu Legal yêu cầu buộc tính lại thì mở CHG riêng. |
| **Q9** (crash native driver) | Chấp nhận rủi ro ở 1.0; worker process cho AI (IMP-AI-013) để v1.1. Ba biện pháp giảm rủi ro: CPU là mặc định, blocklist, và ghi mục `pending` vào `ai-health.json` trước khi tạo session GPU. Mục `pending` còn sót lúc khởi động được coi là cấu hình hỏng. | DEC-052. DEC-018/ADR-014 chỉ áp cho LibRaw. Tác động: REQ-M02-12, plan §2.5, T-M02-06 (test `pending`). |
| **Q10** (hủy giữa một `run`) | Chỉ bắt buộc hủy giữa stage/tile trong ≤ 200 ms. `RunOptions::terminate` là tùy chọn, dùng nếu `ort` đã ghim có hỗ trợ. | REQ-M02-16, T-M02-09. |
| **Q11** (khóa ký model) | Dùng `ed25519-dalek` (đã có trong BOM, ADR-010) với chữ ký thô trên đúng byte của file lock; **không** dùng `minisign-verify` (ngoài BOM). Khóa model tách riêng khỏi khóa updater/license; nhúng 2 public key; khóa riêng để ở GitHub environment `release`. | ADR-010, OSS catalog. Tác động: plan §2.3, T-M02-02/04. |
| **Q12** (crate ngoài BOM) | `reqwest`/rustls, `sha2`, `windows` đã có trong `Cargo.lock`. `zstd`, `ort`, `ed25519-dalek` và `wiremock` (dev) chỉ được thêm sau khi T-M02-02 xác minh license và `cargo deny check` xanh. | CLAUDE.md quy tắc 4, DEC-027. |
| **Q13** (tên event) | Tiến trình tải đi qua `job://progress{kind:'download', current: modelId}` (đơn vị byte) cùng các event terminal `job://*`. Giữ `ai://model-required` và `ai://model-ready`; thêm `ai://runtime-changed` và `ai://model-state`. Bỏ `ai://download-progress` và `model://*`. Hủy tải dùng `job_cancel` (bỏ alias `ai_model_cancel`). | `JobKind` đã merge là tập đóng (REQ-F04-21) và chưa có `model_download`/`ai.model_download`; payload `JobProgress` F04 không có trường thêm. DEC-030 áp cho tác vụ dài; F04 `events.md` dành namespace `ai://*` cho M02. M02 không phát `dev://degraded`; event đó do P02 phát (REQ-P02-29). |
| **Q14** (04_AI §2 lỗi thời) | Sửa `docs/04-architecture/04_AI_SUBSYSTEM.md` §2–3 theo lock v2 trong T-M02-01 (đã thêm vào `Files`). | DEC-004, BLK-008. |

## 2. Đồng bộ với mã đã merge & spec Approved

- **Khóa cache AI (DEC-069):** REQ-M02-20 và AC-M02-12 chuyển sang dùng `AiCachePort` và `CacheKey` mà P02 đã merge (`analysis_key`/`mask_key`, `literaw-core::graph::cache`). Khóa không chứa provider/precision, nên đổi provider vẫn hit cache. `ai_runtime.rs` bỏ `AiCacheKey`/`ai_cache_key`; `AiResultCache` giờ chỉ hiện thực `AiCachePort` và thêm `purge_all`. T-M02-10 phụ thuộc T-P02-18.
- **Settings (CHG-009):** REQ-M02-11 đổi `performance.ai_provider` → `ai.provider`. Khóa `privacy.air_gapped` khớp D06.
- **Đường dẫn file:** `src-tauri/**` (không tồn tại) → `crates/literaw-app/src/{net,ipc}/**`. `contracts/ipc-schema.json` → `SPEC-F04/contracts/ipc-schema.json` + `ui/src/lib/ipc/bindings.ts` (đầu ra của `gen-contracts`). Guide đổi từ `docs/guide/**/12-*` sang `docs/05-ux/user-guide/{vi,en}/13-*`, vì số `12` đã là trang câu hỏi thường gặp.
- **i18n:** `app.about.models.*` → `common.settings.about.models.*` (locale không có nhánh gốc `app`; Cài đặt U09 có mục `about`). Các key lỗi `common.error.{model_required,model_integrity,model_download,network_off,ai_failed}` đều đã có ở vi/en. Mọi mã lỗi trong `ipc-ai.md` đều có trong `error-codes.json`.
- **Notices (DEC-149):** T-M02-14 bỏ generator riêng `tools/speclint/src/models/notices.rs`; khối notices cho model do `tools/notices` (D07) sinh, nên T-M02-14 phụ thuộc T-D07-03.
- **REQ-M02-18:** graph optimization level dùng mặc định của ORT (`Level3`), giống cấu hình đo parity. ADR-013 không quy định mức này.
- **Truy vết:** AC-M02-15 dùng nhầm `TC-UNIT-AIRT-005` (trùng TC của provider) nên đổi sang `TC-UNIT-AIRT-009`. REQ-M02-26/AC-M02-15 được gán vào T-M02-04. Xóa tham chiếu treo `Q-15`. `verification.md` cập nhật hàng TC tương ứng.
- **`tasks.md`:** thêm các Depends ngoài M02, tất cả đều tồn tại: `T-P11-06`, `T-P02-18`, `T-F04-04/05/06/08`, `T-D07-03`. Đồ thị mermaid vẽ lại cho khớp `Depends`. T-M02-14 và T-M02-16 có thêm mục "Test trước". Mọi task đều có Files, Routing/effort và trạng thái `Todo`.

## 3. Rủi ro còn lại & hạng mục theo dõi

1. **GPU chưa có số đo.** 1.0 có thể chỉ chạy CPU nếu DirectML không qua gate parity (ADR-013 §2.6.3). Selfie trên CPU sát ngưỡng 100 ms nên phải chạy nền và dùng cache (DEC-052).
2. **Crash native trong driver** vẫn có thể làm sập app khi người dùng chọn GPU. Mục `pending` chỉ ngăn crash lặp lại; muốn cô lập triệt để cần IMP-AI-013 (v1.1).
3. **`dev://degraded{reason:'ai_cpu_fallback'}`** (REQ-P02-29) chưa có trong `DegradeReason` đã merge, mới có `ai_unavailable`. P02 sẽ thêm ở T-P02-20; M02 không phát event này.
4. **Tài liệu lệch** (05_API_CONTRACTS §9, 04_AI §2–3, `specs/README.md`, 06_CONSISTENCY_DECISIONS) chờ đợt sync và T-M02-01.
5. **Phụ thuộc spec Draft:** D07 (`tools/notices`), U09 (UI Cài đặt), M03/M04 (entry lock thật). Nếu các spec này đổi khi duyệt, M02 cập nhật qua CHG.
