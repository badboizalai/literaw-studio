---
id: CHG-0057
title: ParamChange mang label_params (cộng thêm)
spec: SPEC-P02-processing-graph-params
status: Approved
owner: Tech Lead (phiên chính duyệt theo ủy quyền chủ dự án, 2026-12-24)
---
# CHG-0057 — `ParamChange.label_params`

## Lý do
SPEC-L01 ghi entry History `preset_apply` với `label_params {preset_id, preset_hash, amount, groups}`. History (P13) chỉ nhận dữ liệu từ `ParamChange`, hiện không có trường này.

## Thay đổi đề xuất
`ParamChange` (`contracts/params_types.rs`): thêm `label_params: Option<serde_json::Map<String, Value>>`, giá trị chuỗi/số/bool như schema sidecar P13. `apply_merge_patch` và `dev_set_params` giữ nguyên chữ ký và đặt `None`; chỉ đường áp preset trong `EditSession` đặt `Some`.

## Ảnh hưởng
- Không đổi IPC, `params.schema.json` hay `PARAMS_SCHEMA_VERSION`.
- Phía P13: CHG-0056. Hiện thực ở T-L01-05, sau khi được duyệt.
