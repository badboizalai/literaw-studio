---
id: CHG-0042
title: Sửa tiêu chí "pos→K→pos sai ≤ 1 px" của thang mired
spec: SPEC-U03
status: Approved
owner: UX Lead (duyệt theo ủy quyền chủ dự án, 2026-12-23)
---
# CHG-0042 — AC-U03-09 không đạt được với bước 50 K ở đầu thấp thang mired

## Vì sao
REQ-U03-12 và P05 plan §2.5 cố định: μ tuyến tính 500→83,33 trên p ∈ [0; 0,8], T làm tròn 50 K. Bước đầu tiên 2000→2050 K đổi μ 12,20 mired, tức Δp = 2,34 % hành trình. Làm tròn T nên `|toPos(fromPos(p)) − p|` lên tới nửa bước = 1,17 %: khoảng 2,9 px trên track 250 px. Muốn ≤ 1 px thì track phải ≤ 85 px. Không cách hiện thực nào đạt được cả hai.

## Đề xuất
Thay trong AC-U03-09: "mỗi vị trí ánh xạ hai chiều ổn định (pos→K→pos sai ≤ 1 px)" thành "mọi giá trị trên lưới 50 K round-trip chính xác (K→pos→K); `fromPos(toPos(fromPos(p))) == fromPos(p)`".

## Ảnh hưởng
Không đổi mã: `ui/src/lib/develop/controls/scales.ts` (T-U03-03) đã thỏa tiêu chí đề xuất (TC-UNIT-DEVUI-009 duyệt toàn lưới).
