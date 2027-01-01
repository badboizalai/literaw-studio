---
id: CHG-0104
title: Đường dẫn key i18n của About → Model AI & giấy phép
spec: SPEC-M02
status: Approved
owner: Tech Lead
---
# CHG-0104 — Đường dẫn key i18n của About → Model AI & giấy phép

## Vấn đề
SPEC-M02 §6 đặt `common.settings.about.models.{title,…}` (lá ở độ sâu 5). Schema locale (`tools/i18n-check/schema/locale.schema.json`) chỉ cho chuỗi trong `common` sâu tối đa 4, nên `pnpm i18n:check` từ chối (ghi ở T-M02-13).

## Đề xuất
Đổi §6 thành `common.about.models.{title,col_model,col_version,col_size,col_state,col_license_code,col_license_weights,col_license_dataset,attribution,empty,state_*}`. Tên mục trong Cài đặt là `common.settings.section.about`. Không đổi schema.

## Ảnh hưởng
Chỉ key i18n; không đổi hành vi hay yêu cầu. T-M02-14 đã dùng các key này; spec.md §6 sửa trong cùng PR duyệt.

## Duyệt
Tech Lead duyệt ngày 2027-01-01 theo ủy quyền của chủ dự án. Đổi số từ CHG-0101 vì số đó đã dùng cho SPEC-L03.
