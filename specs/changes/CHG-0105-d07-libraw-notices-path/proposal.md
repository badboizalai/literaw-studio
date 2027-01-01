---
id: CHG-0105
title: Đổi thư mục thông báo LibRaw để không trùng submodule trên Windows
spec: SPEC-D07
status: Approved
owner: Tech Lead
---
# CHG-0105 — Đổi thư mục thông báo LibRaw để không trùng submodule trên Windows

## Vấn đề
SPEC-D07 đặt `SOURCE-OFFER.txt` và `REPLACE_DLL.md` ở `third_party/LibRaw/`. Submodule LibRaw nằm ở `third_party/libraw/`. Hệ tệp Windows không phân biệt hoa thường nên `git submodule update` báo thư mục đích không rỗng và checkout thất bại (CI `win-smoke` và `raw-determinism (windows-latest)` của PR #714).

## Đề xuất
Trong repo, dùng `third_party/libraw-notices/`. Đường dẫn trong gói cài (`licenses/LibRaw/SOURCE-OFFER.txt`) giữ nguyên.

## Ảnh hưởng
Chỉ đường dẫn nguồn trong plan, tasks, verification và test của `tools/notices`. Không đổi yêu cầu.

## Duyệt
Tech Lead duyệt ngày 2027-01-01 theo ủy quyền của chủ dự án.
