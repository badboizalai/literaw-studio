---
id: CHG-006
title: Node N04R cho heal/clone/remove + section sidecar `heal`; tham số layer retouch dạng số nguyên 0–100
spec: SPEC-P02
status: Merged            # Draft|Review|Approved|Merged|Rejected
owner: Tech Lead (A/R) · Imaging Lead (C) · Retouch Lead (C)
---
# CHG-006 — N04R heal + sidecar `heal.ops[]` + tham số retouch nguyên

> Nguồn quyết định: DEC-063 (N04R + `heal.ops[]`), DEC-070 (node phân tích A05 — định nghĩa trực tiếp ở SPEC-P02 REQ-P02-23, DEC-156; CHG-001 chỉ có A01–A04), DEC-074 (thứ tự layer retouch), DEC-078 (tham số layer 0–100 nguyên), DEC-095 (`meta.context_id`, gộp theo REQ-L04-04/-10). Spec đích: SPEC-P02 (v0.3 → v0.4, sau CHG-001/003/005) và SPEC-P13 (v0.2 → v0.3, sau CHG-002/004). Đồng bộ SPEC-M06, R01–R03.

## Vì sao
- `path-to-node.md` §1 đặt mọi retouch ở **N15** (`retouch.layers[j].*`, sau grading/LUT). Heal/clone/remove (M06) là sửa **nội dung** ảnh: đặt ở N15 làm mọi lần kéo slider tone/màu phải tính lại patch (PatchMatch/Poisson đắt) và patch bị blend sau màu ⇒ lệch màu khi đổi preset.
- M06 chọn **N04R** (sau N04N denoise của CHG-005, trước N05 WB): patch tính một lần trên camera RGB tuyến tính, cache theo vùng; mọi chỉnh develop phía sau không chạm patch.
- Thao tác heal là danh sách có thứ tự (≤ 1000/ảnh) với offset nguồn tất định ⇒ cần section riêng `heal.ops[]` thay vì layer retouch tổng quát.
- R01–R03 cần thứ tự layer cố định (DEC-074) và tham số dạng số nguyên 0–100 (DEC-078) để preset/sync/diff ổn định.

## Ảnh hưởng
- **SPEC-P02:** bảng node, thứ tự topo, `params.schema.json` (`/heal/*` → N04R, `x-literaw.node`), `graph_types.rs`, mẫu ID node `^(N\d{2}[DNR]?|A\d{2})$`; dirty: `heal.ops[k]` đổi → chỉ vùng của op k và các op chồng lấn phía sau.
- **SPEC-P13:** `sidecar.schema.json` thêm section `heal` (cùng cấp `params/masks/retouch`), `json_pointer` pattern thêm `heal`; layer retouch: enum `type` theo DEC-074, tham số số nguyên 0–100; section `meta` thêm `context_id` (string|null, id ngữ cảnh L04, alias theo DEC-097); bump schema v2 → **v3** + migrate (v2 không có `heal` ⇒ rỗng; tham số retouch thực ⇒ làm tròn).
- **SPEC-M06:** dùng nguyên contracts `heal_types.rs`, `heal.schema.json`. **SPEC-R01–R03:** `skin_types.rs` v.v. khớp thứ tự và kiểu nguyên.
- **SPEC-P11:** halo N04R = bán kính vùng nguồn tối đa của op (giới hạn theo M06), tile planner dùng `source_bbox` op.
- **TC:** TC-UNIT-PIPE (đề xuất) dirty theo op; TC migrate v2→v3 (gồm `meta.context_id`); TC context_id của profile bị gỡ ⇒ `none` + warn, id giữ nguyên; golden heal trước/sau đổi WB (patch không đổi).

## Delta yêu cầu
### ADDED
- REQ-P02-40 (đề xuất) (Ubiquitous): Node **N04R Heal/Clone/Remove** SHALL nằm sau N04N và trước N05; đọc section `heal.ops[]`; cache high theo từng op với khoá nối chuỗi qua các op chồng lấn phía trước (M06).
- REQ-P02-41 (đề xuất) (Event): WHEN chỉ tham số develop từ N05 trở xuống đổi, N04R SHALL trúng cache.
- REQ-P13-36 (đề xuất) (Ubiquitous): Sidecar SHALL có section `heal` theo `heal.schema.json` (M06), tối đa 1000 op/ảnh; History SHALL ghi 1 entry/op.
- REQ-P13-37 (đề xuất) (Ubiquitous): Tham số layer retouch SHALL là số nguyên 0–100 (trừ trường góc/toạ độ do spec R0x định nghĩa); thứ tự layer SHALL theo DEC-074.
- REQ-P13-39 (đề xuất) (Ubiquitous): Sidecar SHALL có `meta.context_id` (string|null, mặc định null); ghi khi người dùng chọn ngữ cảnh (L04), SHALL KHÔNG đổi `params_hash` và không tạo entry History params (DEC-095).
- REQ-P13-40 (đề xuất) (Unwanted): IF `meta.context_id` trỏ tới profile đã bị gỡ/vô hiệu trong dữ liệu hiện hành THEN hệ thống SHALL giữ nguyên id trong sidecar, dùng `none` khi phân giải và ghi log `warn` (cảnh báo "ngữ cảnh bị tắt/không còn"; REQ-L04-10).
- REQ-P13-38 (đề xuất) (Event): WHEN đọc sidecar v2, hệ thống SHALL migrate sang v3 (thêm `heal` rỗng, `meta.context_id` = null, làm tròn tham số retouch), giữ bản `.bak`.

### MODIFIED
- Bảng node: N15 "Retouch layers" giữ cho R01–R05 (layer da/mắt/liquify) nhưng **không còn** chứa heal/clone/remove.
- Thứ tự topo (preview): `N00 → N01 → N02 → N04 → N04N → N04R → [pyramid] → N05 → …`.

## Rủi ro & phương án lui
- **Heal trước WB: người dùng chọn nguồn theo màu đã chỉnh** — UI hiển thị ảnh đã develop, toạ độ map ngược qua GeomMap (P10) về frame S; màu không ảnh hưởng thuật toán vì chạy trên dữ liệu tuyến tính.
- **Pyramid dựng sau N04R ⇒ mỗi op làm dựng lại pyramid vùng đó:** pyramid cập nhật theo tile bẩn (P11).
- **Lui:** đặt N04R sau N13 (trước N14) nếu đo thấy chi phí dựng lại pyramid quá lớn; chấp nhận lệch màu nhỏ.

## Tasks
- T-P02-CHG6-01 — Bảng node, schema `x-literaw.node`, `graph_types.rs`, topo, dirty theo op (Sonnet, medium).
- T-P13-CHG6-01 — Schema v3 (`heal`, retouch nguyên, enum layer) + migrate v2→v3 + test (Sonnet, medium).
- Sau duyệt: SPEC-P02 → v0.4, SPEC-P13 → v0.3.

## Duyệt
PM: ___  Tech Lead: ___  Imaging Lead: ___
