---
id: CHG-0103
title: Thêm trường capability vào AiRef của M01
spec: SPEC-M01
status: Approved
owner: Tech Lead
---
# CHG-0103 — Thêm trường `capability` vào `AiRef`

## Vấn đề
`SPEC-P13/contracts/sidecar.schema.json#/$defs/ai_mask_ref` **bắt buộc** `capability` (`full|lite|cpu`).
`AiRef` đã merge của M01 (`crates/literaw-core/src/params/mask.rs`) không có trường này, nên T-M04-10 không ghi được
mask AI hợp lệ (DoD của task). Thêm nữa, `AiRef` không giữ trường lạ: `capability` có sẵn trong sidecar bị bỏ khi đọc rồi
ghi lại qua kiểu này (suy từ khai báo serde; chưa viết test tái hiện).
Đã được ghi trước ở CHG-0052 §3 mục 4, spec M04 Q9 và `SPEC-M05/contracts/ipc-seg.md`.

## Đề xuất
Thay đổi cộng thêm, không đổi yêu cầu hay hành vi tính toán:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AiCapability { Full, Lite, Cpu }

// trong AiRef
#[serde(default, skip_serializing_if = "Option::is_none")]
pub capability: Option<AiCapability>,
```

- `Option` để sidecar/lệnh cũ không có trường vẫn nạp được; không cần tăng phiên bản sidecar.
- Command ghi mask AI (M04, M05) **luôn** ghi giá trị: Full → `full`, Reduced/Basic → `lite`; M04 không ghi `cpu` (mask-format §6).
- Không suy đoán giá trị cho mask cũ thiếu trường: giữ vắng.

## Ảnh hưởng
- `crates/literaw-core/src/params/mask.rs`; không có nơi nào trong `crates/` khởi tạo `AiRef { .. }` bằng struct literal.
- `SPEC-M01/contracts/mask.schema.json` (sinh bằng `gen-contracts`) và `contracts/mask_types.rs`.
- Nếu `AiRef` xuất hiện trong `bindings.ts`/`ipc-schema.json` thì sinh lại cùng PR của T-M04-10.
- SPEC-M01 `spec.md` không đổi. P13 không đổi.

## Duyệt
Tech Lead duyệt ngày 2027-01-01 theo ủy quyền của chủ dự án: trường `Option<AiCapability>` như trên, kèm test đọc rồi ghi lại sidecar giữ nguyên `capability`. T-M04-10 tiếp tục phần IPC.
