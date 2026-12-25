---
id: CHG-0068
title: Hợp nhất SkinBand v1 (P05) sang protect_weight Lab D50 (DEC-037, DEC-058)
spec: SPEC-P05
status: Draft
owner: Imaging Lead
---
# CHG-0068 — Hợp nhất `SkinBand` v1 (P05) sang `protect_weight` Lab D50

## Vì sao
Hiện tại pipeline đang tồn tại tạm thời hai định nghĩa dải da:
- `SPEC-P05` (Approved) dùng `SkinBand` v1 trên Oklab tâm 58° tại N10/N11.
- `SPEC-P08` (Approved, `CHG-0017`, `DEC-037`, `DEC-058`) sở hữu và xuất `literaw_color::skin::protect_weight` trên CIELAB D50 (Bradford từ D65, chuẩn hóa Y = 0,18, raised-cosine bất đối xứng quanh 48°) tại N13.

Theo `Q-P08-07` (`CHG-0017`) và `DEC-058`, sau khi hoàn tất hiệu chỉnh `IMP-COL-008`, cần hợp nhất `SkinBand` v1 của `SPEC-P05` sang dùng chung `literaw_color::skin::protect_weight` để bảo đảm nhất quán giữa các nút N10/N11 và N13.

## Đề xuất (áp sau khi duyệt và sau `IMP-COL-008`)
1. Thay `SkinBand` v1 (Oklab 58°) trong `SPEC-P05` bằng `literaw_color::skin::protect_weight` (CIELAB D50, `DEC-037` / `DEC-058`), đồng bộ cả CPU và WGSL shader.
2. Cập nhật `spec.md`, `plan.md`, `verification.md` của `SPEC-P05` và chạy lại bộ golden da (G3) để xác nhận không hồi quy.

## Tác động
- Chỉ thay đổi hành vi bảo vệ da ở N10/N11 sau khi `IMP-COL-008` chốt tham số hiệu chỉnh.
- Không đổi schema `DevelopParams`.

## Trạng thái
Bản nháp (Draft) tạo từ `T-P08-15`, chờ duyệt của Imaging Lead sau `IMP-COL-008`.
