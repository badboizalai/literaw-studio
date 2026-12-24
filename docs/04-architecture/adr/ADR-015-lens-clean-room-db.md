---
id: ADR-015
status: proposed
date: 2026-12-25
deciders: []              # Tech Lead, Legal (ghi công CC BY-SA, V-P10-Q03)
---
# ADR-015 — Hiệu chỉnh ống kính clean-room; DB Lensfun tách rời

## Bối cảnh
SPEC-P10 cần hiệu chỉnh méo, tối góc và quang sai màu theo ống kính. Thư viện lensfun là LGPL-3.0; dữ liệu DB lensfun là CC BY-SA 3.0. Link động thư viện LGPL trên Windows kéo theo nghĩa vụ pháp lý không phù hợp cho bản 1.0 (Hiến chương 8.2, 9; `01_OSS_CATALOG` §4, §16). DEC-057 và Q-P10-03 đã chốt hướng, ADR này ghi lại quyết định.

## Quyết định (đề xuất)
1. **Không link thư viện lensfun** ở 1.0. Các mô hình méo, tối góc, TCA được tự cài đặt từ tài liệu công khai (trang "Lens calibration", mô tả định dạng DB).
2. **Không đọc mã** lensfun (LGPL), RapidRAW (AGPL) hoặc darktable (GPL) khi cài đặt (clean-room, Hiến chương 9).
3. **DB XML lensfun được phân phối như dữ liệu tách rời** trong `resources/lensfun-db/` kèm `ATTRIBUTION.md` và `LICENSE.txt` (CC BY-SA 3.0). Ứng dụng đọc bằng parser riêng.
4. **Ghi công** trong mục Giới thiệu (`edit.optics.db_attribution`). Bản DB đã sửa phải chia sẻ theo cùng giấy phép (share-alike).
5. **Người dùng ghi đè** bằng DB riêng trong `%APPDATA%\LiteRAW\lensfun-db\` (DEC-132, `AppPaths`).

## Hệ quả
- (+) Không có nghĩa vụ LGPL trong installer; DB có thể thay thế mà không build lại app.
- (−) Công thức chuẩn hóa bán kính phải được xác minh bằng ảnh thật (spike `T-P10-18`, `V-P10-Q01`) trước khi chốt `T-P10-07`.
- (−) Nghĩa vụ share-alike và ghi công áp dụng cho bản DB; Legal cần ký (`V-P10-Q03`).

## Liên kết
DEC-057, DEC-132; Q-P10-01, Q-P10-03; REQ-P10-01, REQ-P10-14; SPEC-P10-optics-geometry; `T-P10-17`, `T-P10-18`; CHG-0019.
