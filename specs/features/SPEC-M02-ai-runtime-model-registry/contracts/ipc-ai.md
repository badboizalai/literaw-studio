# Hợp đồng IPC AI runtime — SPEC-M02

| Mục | Nội dung |
|---|---|
| Mục đích | Chốt command/event/settings/lỗi của nhóm `ai_*` cho runtime, đối chiếu `07-engineering/05_API_CONTRACTS.md` §9 và SPEC-F04 |
| Trạng thái | Approved (CHG-0029) — khác biệt với 05_API_CONTRACTS ghi ở cột "Thay đổi" (đồng bộ tài liệu ở đợt sync sau; spec Q13) |
| Quy ước | tauri-specta (REQ-F04-01), payload camelCase, command ≤ 64 KB, event ≤ 16 KB (REQ-F04-08), lỗi `IpcError` + `common.error.<code_snake>` (DEC-011) |

## 1. Commands
| Command | Input | Output | Lỗi | Thay đổi so với 05_API_CONTRACTS §9 |
|---|---|---|---|---|
| `ai_models_list` | – | `ModelStatusDto[]` = `{id, task, version, sizeBytes, state:'absent'\|'downloading'\|'ready'\|'update'\|'revoked'\|'blocked', precision:('fp32'\|'fp16')[], licenses:{code, weights, dataset}, attribution, bundled}` | – | thêm `revoked`, `blocked`, `licenses` 3 lớp, `bundled` |
| `ai_model_ensure` | `{modelId}` | `{state}`; nếu absent → event `ai://model-required` | `E_MODEL_REQUIRED`, `E_AI_FAILED{reason:'license_gate'\|'revoked'}` | như cũ |
| `ai_model_download` | `{modelId}` | `{jobId}` (≤ 20 ms) → `job://progress{kind:'download', done, total, etaS?, current: modelId}` (`done`/`total` = byte; JobKind đóng REQ-F04-21, payload F04 không thêm trường) → terminal `job://done`\|`job://failed`\|`job://cancelled` → `ai://model-ready` | `E_MODEL_DOWNLOAD{reason}`, `E_NETWORK_OFF`, `E_MODEL_INTEGRITY` | tiến trình qua `job://*` thay `ai://download-progress` |
| ~~`ai_model_cancel`~~ | – | – | – | bỏ: hủy tải dùng `job_cancel{jobId}` chung (REQ-F04-11), không alias |
| `ai_model_delete` | `{modelId}` | `{freedBytes}` | `E_AI_FAILED{reason:'bundled'}` (không xóa model bundled) | thêm output |
| `ai_model_import_offline` | `{path}` (đã chọn qua dialog) | `{modelIds[]}` | `E_MODEL_INTEGRITY`, `E_INVALID_ARG` | trả mảng |
| `ai_get_runtime` | – | `{initialized, provider:'directml'\|'cpu'\|null, adapter:{name, vramMb, integrated}?, vramBudgetMb?, loaded:string[], degraded:boolean, health:{badConfigs:number}}` | – | thêm `initialized`, `degraded` (không `winml` — ADR-013) |
| `ai_list_adapters` | – | `{luidHash, name, vramMb, integrated, blocked:boolean, blockReason?}[]` | – | mới (FR-176) |
| `ai_reset_health` | – | `{}` (xóa `ai-health.json`, "Thử lại GPU") | – | mới |
| `ai_cache_purge` | – | `{freedBytes}` ("Xóa dữ liệu phân tích khuôn mặt") | – | mới (BLK-011) |
- `luidHash` = blake3(LUID) rút gọn — không lộ định danh phần cứng ra log/telemetry.
- Settings đi qua `settings_set` chung (U09): `ai.provider` (`auto|gpu|cpu`), `ai.adapter` (`follow_pipeline` mặc định | id ổn định; CHG-009), `ai.force_fp32` (bool), `privacy.air_gapped` (bool), `cache.ai_max_mb` (int, 512–20480, mặc định 2048). Thay đổi phát `settings://changed`.

## 2. Events
| Event | Payload | Tần suất | Ghi chú |
|---|---|---|---|
| `ai://model-required` | `{modelId, sizeBytes, license:{code, weights, dataset}, attribution, offline:boolean}` | theo yêu cầu | UI mở dialog đồng ý (REQ-M02-06) |
| `ai://model-ready` | `{modelId, version}` | 1/lần tải/nhập | |
| `ai://model-state` | `{modelId, state}` | theo thay đổi | mới — revoked/blocked/update |
| `ai://runtime-changed` | `{provider, adapterName?, reason:'init'\|'user'\|'cpu_fallback'\|'fp32_fallback'\|'device_lost', modelId?}` | ≤ 1/model/phiên cho fallback | mới; UI hiện toast một lần (REQ-M02-13). Namespace `ai://*` do F04 `events.md` dành cho M02; tiến trình dài vẫn qua `job://*` (DEC-030). Khác `dev://degraded{reason:'ai_cpu_fallback'}` (theo phiên, do P02 phát khi ủy quyền VRAM — REQ-P02-29): M02 không phát `dev://*` |
| `job://progress` `kind:'download'` | F04 `{jobId, kind, done, total, etaS?, current: modelId}` | ≤ 10/s | thay `ai://download-progress` (DEC-030); tốc độ do UI suy từ `done` |

## 3. Mapping lỗi (AiError → IpcError)
| AiError | ErrorCode | messageKey | params |
|---|---|---|---|
| ModelRequired | `E_MODEL_REQUIRED` | `common.error.model_required` | `modelId`, `sizeMb` |
| Integrity | `E_MODEL_INTEGRITY` | `common.error.model_integrity` | `modelId` |
| Download | `E_MODEL_DOWNLOAD` | `common.error.model_download` | `reason` ∈ {`network`,`http_<code>`,`disk`,`timeout`} |
| Offline | `E_NETWORK_OFF` | `common.error.network_off` | – |
| Gate / ProviderUnavailable / Vram / UnsupportedOp / Panic / Runtime | `E_AI_FAILED` | `common.error.ai_failed` | `reason` ∈ {`license_gate`,`revoked`,`provider`,`vram`,`unsupported_op`,`panic`,`runtime`} |
| Cancelled | `E_CANCELLED` | `common.error.cancelled` | – |
- Không thêm ErrorCode mới (tận dụng `reason`); nếu UX cần thông điệp riêng cho `license_gate`/`revoked` → key con `common.error.ai_failed_reason.<reason>` (vi+en).

## 4. Bảo mật & riêng tư
- Không command nào nhận/trả pixel ảnh hoặc landmark qua JSON (dữ liệu lớn qua kênh nhị phân của M03/M04 nếu cần hiển thị overlay).
- `ai_model_import_offline.path` chỉ chấp nhận đường dẫn vừa được chọn qua `dialog:allow-open` (runtime scope, 07_SEC §3.1).
- Log: chỉ `modelId`, provider, mã lỗi, thời gian; không đường dẫn đầy đủ (Constitution 1.4, DEC-025).
