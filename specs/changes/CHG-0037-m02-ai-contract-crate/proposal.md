---
id: CHG-0037
title: SPEC-M02 — đặt trait và kiểu AI ở literaw-ai (core re-export) để hết phụ thuộc vòng
spec: SPEC-M02
status: Approved
owner: Tech Lead
---
# CHG-0037 — Vị trí crate của hợp đồng AI runtime

## 1. Vấn đề

Hai spec Approved đòi hai chiều phụ thuộc ngược nhau:

| Spec | Yêu cầu | Cạnh |
|---|---|---|
| SPEC-M02 (CHG-0029): spec §2, plan §2.1, `ai_runtime.rs` | Trait và kiểu ở `literaw-core::ai`, hiện thực `ort` ở `literaw-ai` | `ai → core` |
| SPEC-M03 (CHG-0032): plan §2, `face_types.rs` | `AnalysisSource` ở `literaw-ai::face`, hiện thực ở `literaw-core::analysis`; "ai không phụ thuộc core" | `core → ai` |

`01_REPO_STRUCTURE.md` §2 và `tools/check-crate-graph.sh` chỉ cho phép `core → ai`. Khi làm T-M02-03, cạnh này chưa được dùng nên còn gỡ được (verification.md §6). Từ T-M03-04 (#216), `literaw-core::analysis` đã `use literaw_ai::face`, nên không gỡ được nữa.

Thử trên main `e903d5c`: thêm `literaw-core` vào `literaw-ai/Cargo.toml` rồi chạy `cargo check -p literaw-ai`:

```
error: cyclic package dependency: package `literaw-core v0.1.0` depends on itself. Cycle:
    ... `literaw-core` ... of package `literaw-ai v0.1.0`
    ... `literaw-ai` ... of package `literaw-core v0.1.0`
```

Bị chặn: T-M02-06 (`OrtBackend` hiện thực `InferenceBackend`), T-M02-04 (registry dùng `ModelLock`, `license_gate`) và các task M02 sau trong `literaw-ai`.

## 2. Đề xuất (phương án A)

1. Chuyển nguyên trạng `crates/literaw-core/src/ai/` sang `crates/literaw-ai/src/runtime/`. Module này không dùng gì khác của core.
2. `literaw-core/src/lib.rs`: thay `pub mod ai;` bằng `pub use literaw_ai::runtime as ai;`. Đường dẫn `literaw_core::ai::*` giữ nguyên cho test và `literaw-app`.
3. `literaw-ai/Cargo.toml`: thêm `serde`, `serde_json` (đã có trong workspace).

Đồ thị crate, `check-crate-graph.sh` và SPEC-M03 không đổi. M03/M04 vẫn test được bằng mock backend.

Đã thử rồi hoàn tác: 6 tệp chuyển không sửa nội dung, thêm 4 dòng, bớt 1 dòng ở 3 tệp khác. `cargo test -p literaw-ai -p literaw-core --test ai_gate --test regions --test analysis`: 20 đạt, 0 lỗi. Chưa chạy toàn bộ workspace.

### Phương án khác

- **B. Đảo cạnh thành `ai → core`:** phải chuyển `AnalysisSource` sang core và gỡ cả `core → retouch` (vì `retouch → ai`), sửa SPEC-M03, script và tài liệu. Executor A01/A02 của T-M03-08 đặt trong core cũng cần chỗ khác.
- **C. Crate mới chỉ chứa hợp đồng:** sạch, nhưng thêm một crate và sửa đồ thị F00. Chưa cần khi A đủ dùng.

## 3. Delta khi duyệt

- SPEC-M02 `spec.md` §2, `plan.md` §2.1 và §3, `contracts/ai_runtime.rs`: "trait ở `literaw-core`" → "trait ở `literaw-ai::runtime`, `literaw-core::ai` re-export". Không đổi REQ/AC.
- T-M02-10: `AiCachePort` và `CacheKey` ở core, nên `impl AiCachePort for AiResultCache` phải nằm trong `literaw-core`; phần lưu trữ của `AiResultCache` vẫn ở `literaw-ai`.
- Việc chuyển module nên là một PR riêng, merge trước T-M02-04 và T-M02-06, vì cả hai cùng cần.

## 4. Câu hỏi mở cho T-M02-06 (nên chốt cùng lúc)

1. **Khóa `ai-health.json`:** LUID đổi sau mỗi lần khởi động lại Windows. Nếu so khớp theo `adapter` (hash LUID) thì mục `bad`/`pending` mất tác dụng ở lần khởi động sau, trái AC-M02-08. Đề xuất: so khớp theo `vendor + device + driver + model + precision`, `adapter` chỉ để chẩn đoán.
2. **`follow_pipeline` (REQ-M02-25) và thứ tự dGPU → iGPU (REQ-M02-11):** đề xuất khi biết adapter pipeline hoặc người dùng đã chọn adapter thì chỉ thử adapter đó rồi CPU; chưa biết thì theo dGPU → iGPU → CPU.
3. **DoD "`windows-latest` (WARP chỉ test)":** ADR-013 §6 ghi WARP bị DML từ chối (`C0262002`). Đề xuất: trên WARP chỉ kiểm tra việc rơi về CPU.
4. **`Files` còn thiếu:** `crates/literaw-ai/Cargo.toml`, `crates/literaw-ai/src/lib.rs`, `crates/literaw-ai/src/backend/mod.rs`.

## 5. Quyết định (2026-12-22)

Duyệt phương án A và cả bốn đề xuất ở mục 4. Module đã chuyển trong PR này; T-M02-06 mở lại (Todo).
