---
id: CHG-0023
title: Follow-up SPEC-F04/SPEC-P02 — DegradeReason LutMissing/AiUnavailable, halo sharpen, key i18n curve param
spec: SPEC-F04 + SPEC-P02
status: Approved
owner: Tech Lead
---
# CHG-0023 — Follow-up SPEC-F04 và SPEC-P02

> Duyệt ủy quyền bởi Tech Lead thay mặt chủ dự án. Nguồn: CHG-0015, CHG-0017, CHG-0018.

## Vì sao
Ba follow-up đã chốt khi duyệt SPEC-P06/P08/P09 nhưng thuộc spec đã Approved (SPEC-F04, SPEC-P02).

## Thay đổi
1. **SPEC-F04** `DegradeReason` thêm `LutMissing` (`"lut_missing"`, SPEC-P08 Q-P08-04) và `AiUnavailable` (`"ai_unavailable"`, SPEC-P09 Q-P09-06): `events.rs`, `bindings.ts`, `contracts/events.md`, `contracts/ipc_types.rs` (bổ sung luôn `GpuSwitch` còn thiếu trong bản nháp). UI chưa hiển thị lý do degrade nên chưa thêm key i18n.
2. **SPEC-P02** halo N10D = `max(⌈3σ⌉, 4)` khi `sharpen.mask > 0`, `⌈3σ⌉` khi `mask = 0` (SPEC-P09 REQ-P09-13): `registry.rs::halo_sharpen`, `contracts/path-to-node.md`.
3. **SPEC-P02** 5 lá `curve.parametric.*` ánh xạ sang `edit.curve.param_{highlights,lights,darks,shadows,splits}` (SPEC-P06 Q-P06-03): `params/mod.rs`, `params.schema.json`, `locales/vi.json`, `locales/en.json`. Giữ `edit.curve.parametric` (nhãn nhóm).

## Kiểm thử
`event_size.rs` (giá trị wire), `denoise_tca_n10d.rs` (halo mask = 0 và > 0), `pnpm i18n:check` (mọi key của schema có ở vi/en), `speclint`.
