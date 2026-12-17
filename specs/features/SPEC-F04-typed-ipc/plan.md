---
id: PLAN-F04
spec: SPEC-F04
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-F04

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline & riêng tư | Đạt | IPC cục bộ; `detail` lỗi không hiển thị; log scrub qua F06 |
| 2 Không phá hủy | N/A | — |
| 3 Hiệu năng | Đạt (thiết kế) | Pixel không qua JSON; throttle + latest-wins; budget §5 spec |
| 5 i18n | Đạt | Lỗi chỉ mang `messageKey`; CI kiểm key cho mọi `ErrorCode` |
| 8 License gate | Đạt | tauri-specta/specta MIT (BOM #12); không thêm dep ngoài BOM trừ ghi chú §6 |
| 10 Test-first | Đạt | Contract snapshot + test mã lỗi trước khi viết command |
| 12 Độ tin cậy | Đạt | `catch_unwind` tại biên; không panic qua IPC |
| 13 Quy trình | Đạt | Spike T-F04-01 có timebox, không merge main |

## 2. Thiết kế
### 2.1 Vị trí mã
```
crates/literaw-app/src/
  ipc/mod.rs          # re-export; builder() -> tauri_specta::Builder
  ipc/error.rs        # ErrorCode, IpcError, Severity, From<CoreError>
  ipc/guard.rs        # ipc_guard(): catch_unwind + span + size check
  ipc/jobs.rs         # JobId, JobRegistry, JobHandle, events job://*
  ipc/frames.rs       # FrameHeader encode/decode, FrameKind
  ipc/version.rs      # API_VERSION const, app_get_info, app_get_state, app_ping
  commands/*.rs       # command theo nhóm (thuộc spec tính năng)
tools/gen-contracts/  # bin: export bindings.ts + ipc-schema.json + params.schema.json (P02) + sidecar.schema.json (P13)
ui/src/lib/ipc/
  bindings.ts         # @generated — KHÔNG sửa tay
  client.ts           # unwrap, LiteRawError, VersionGate, throttleLatest
  frames.ts           # parse FrameHeader
  mock.ts             # mockInvoke cho Vitest
src-tauri/capabilities/main.json
```
### 2.2 Luồng
```mermaid
sequenceDiagram
  participant UI as Svelte (client.ts)
  participant TA as Tauri IPC
  participant G as ipc_guard
  participant H as handler (spec tính năng)
  UI->>TA: invoke("dev_set_params", args) [throttleLatest]
  TA->>G: deserialize args (serde) — lỗi kiểu -> E_INVALID_ARG
  G->>G: span ipc.command + start timer
  G->>H: catch_unwind(AssertUnwindSafe(handler))
  H-->>G: Result<T, CoreError>
  G->>G: map CoreError -> IpcError; size check; record ms
  G-->>TA: Result<T, IpcError>
  TA-->>UI: {status:"ok",data}|{status:"error",error}
  UI->>UI: unwrap() -> T | throw LiteRawError
```
- Command async (`async fn`) chạy trên tokio (2 worker, 01_ARCH §5); handler CPU-bound phải `spawn_blocking`/rayon — `ipc_guard` cảnh báo nếu handler đồng bộ chiếm > 2 ms trên main thread (debug).
- `catch_unwind` với future: dùng `futures::FutureExt::catch_unwind` trên `AssertUnwindSafe(fut)` (crate `futures` — xem §6 dependency). Release build `panic = "unwind"` (01_ARCH §7).
- Lỗi deserialize tham số do Tauri sinh trước khi vào handler → bọc bằng kiểu tham số `Json<T>`? Không: Tauri trả lỗi dạng chuỗi. Giải pháp: client TS phân loại lỗi không có cấu trúc `IpcError` thành `E_INVALID_ARG` (`detail` = chuỗi gốc) — test TC-INT-IPC-003 bao phủ.

### 2.3 Mô hình lỗi
- `CoreError` (01_ARCH §7) + lỗi riêng từng crate → `impl From<CoreError> for IpcError` **một chỗ duy nhất** (`ipc/error.rs`), bảng ánh xạ tĩnh sinh `contracts/error-codes.json` (test so sánh).
- `messageKey = "common.error." + snake(code.strip_prefix("E_"))` — tính tự động, không lưu tay (tránh lệch).
- `params`: chỉ chứa giá trị hiển thị được, **không** chứa đường dẫn đầy đủ (dùng tên file đã rút gọn nếu cần; F06 scrub `detail`).
- `severity`: `info|warning|error|fatal`; `recoverable` theo bảng. `fatal` → UI dialog + gợi ý khởi động lại (01_ARCH §7: Recoverable/Degraded/Fatal).

### 2.4 Job
- `JobRegistry: DashMap<JobId, JobEntry{kind, token: CancellationToken, started, state}>` (hoặc `parking_lot::Mutex<HashMap>` để tránh thêm dep — chọn Mutex<HashMap>, số job nhỏ).
- `JobId` = ULID-like string `j_<base32(u64 counter ⊕ time)>` (không cần crate; tự sinh).
- Terminal guarantee: `JobHandle` có `Drop` — nếu bị drop mà chưa phát terminal → phát `job://failed{E_UNKNOWN}` (đảm bảo REQ-F04-10 kể cả khi panic).
- Progress throttle: tối đa 10 event/s/job (coalesce).
- (CHG-008) `JobEntry.state: JobState` ∈ `queued|running|paused|done|failed|cancelled`; chuyển trạng thái phát `job://queue-changed`; pause phát `job://paused{reason}`; `queued`/`paused` không phải terminal. `JobKind` mở rộng theo REQ-F04-21 (tên có dấu chấm, serde rename).

### 2.5 Version
- `paramsVersion: u32` do `EditSession` giữ (P02). Event session-scoped mang `{sessionId, version}`; client `VersionGate` per session.
- `API_VERSION: &str = env!("LITERAW_API_VERSION")` sinh từ `ipc-schema.json` hash + semver thủ công trong `Cargo.toml [package.metadata.literaw] api_version`.

### 2.6 Kênh nhị phân
- `Channel<InvokeResponseBody>`; gửi `InvokeResponseBody::Raw(Vec<u8>)` với header 16 byte (contracts/binary-frames.md). UI nhận `ArrayBuffer`, `frames.ts` parse + kiểm `magic/version`.
- Custom protocol `literaw://` đăng ký bằng `register_asynchronous_uri_scheme_protocol`; spec này chỉ định nghĩa quy ước URL + header HTTP (`ETag`, `Cache-Control`), handler cụ thể thuộc spec sở hữu.

### 2.7 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| tauri-specta (chọn) | Sinh cả command + event; MIT; đã trong BOM |
| ts-rs + viết tay wrapper | Thiếu event/command typing → vi phạm REQ-F04-01; giữ làm phương án lui (Q-F04-05) |
| JSON Schema → quicktype | Thêm bước, không có wrapper invoke |
| gRPC/protobuf qua custom protocol | Quá nặng cho app desktop |

## 3. Contracts
- IPC (tauri-specta): `contracts/ipc_types.rs`, `contracts/bindings.sketch.ts`, `contracts/events.md`.
- JSON Schema: `contracts/ipc-error.schema.json`; `contracts/error-codes.json`.
- Nhị phân: `contracts/binary-frames.md`.
- i18n keys: `common.error.*` (bảng trong error-codes.json).

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit (Rust) | Mapping CoreError→IpcError đủ biến thể; messageKey suy ra đúng; panic → E_UNKNOWN; size check; FrameHeader round-trip (proptest) | TC-UNIT-IPC-001, -002, -006, TC-UNIT-RAW-004 |
| Unit (TS, Vitest) | `unwrap`, `LiteRawError.toMessage`, `VersionGate`, `throttleLatest` (fake timers + rAF mock), frames parser | TC-UNIT-UI-002, TC-UNIT-UI-004, TC-UNIT-IPC-005 |
| Contract | Snapshot `ipc-schema.json` (insta); không bigint; diff bindings = 0; mọi ErrorCode có key vi/en | TC-INT-IPC-001, TC-INT-IPC-002, TC-UNIT-IPC-003, TC-UNIT-IPC-004 |
| Property | proptest sinh JSON ngẫu nhiên → gọi handler qua lớp deserialize → luôn `Err(E_INVALID_ARG)` hoặc `Ok`, không panic | TC-INT-IPC-003 |
| Integration | Job terminal guarantee (100 lần), cancel ≤ 200 ms, traffic không base64, reload webview, api mismatch, capability audit | TC-INT-IPC-004…011 |
| E2E | Đổi locale khi toast lỗi đang mở (cùng F05) | TC-INT-IPC-004 |
| Perf | round-trip, overhead guard, Channel throughput | TC-PERF-IPC-001…003 |
| Fuzz | Không cần (đầu vào đã qua serde; property test thay thế) | — |

## 5. Rollout
- Không feature flag: hạ tầng nền. `apiVersion` khởi đầu `0.1.0` (pre-1.0, minor có thể phá vỡ trong Phase 1–4; chốt `1.0.0` ở Beta).
- Tài liệu `05_API_CONTRACTS.md` cập nhật theo Q-F04-01..03 trong cùng PR của T-F04-02/T-F04-10.

## 6. Rủi ro & spike
| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| tauri-specta rc thay đổi API | TB | Ghim `=2.0.0-rc.N`, snapshot test, spike T-F04-01 |
| Event name `://` không hỗ trợ bởi derive | TB | Spike; CHG đổi quy ước |
| `futures`/`parking_lot`/`serde_json` chưa liệt kê trong BOM §16 | Thấp | Đều MIT/Apache; thêm vào BOM qua license gate (cargo-deny) trong T-F04-02 — **BOM §16 hiện không liệt kê crate nền (serde_json, futures, thiserror, tokio-util…)** |
| Lỗi deserialize của Tauri không có cấu trúc | Thấp | Client phân loại thành E_INVALID_ARG (§2.2) |
| Payload event lớn do spec khác vi phạm | TB | Test kích thước trong CI chung cho mọi event (TC-UNIT-IPC-006) |
**Spike T-F04-01** (timebox 1 ngày, nhánh `spike/f04-specta`, không merge): (a) build Tauri 2 + tauri-specta rc + Svelte; (b) event tên `dev://x`; (c) `Channel<InvokeResponseBody>` typing trong bindings; (d) hành vi `u64`; (e) `catch_unwind` với async command. Kết quả ghi vào `verification.md §6` + cập nhật Q-F04-04.
