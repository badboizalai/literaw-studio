---
id: CHG-0066
title: Duyệt SPEC-U06-user-guide-viewer (đóng câu hỏi mở, đồng bộ hợp đồng, Draft→Approved)
spec: SPEC-U06-user-guide-viewer
status: Approved
owner: Tech Lead
---
# CHG-0066 — Duyệt SPEC-U06-user-guide-viewer (Gate S1/S2)

> Thực hiện theo ủy quyền duyệt của chủ dự án (tiền lệ `8dd2b61` / `CHG-0001`, `CHG-0053`). Đóng Q-U06-01…07. `spec.md`, `plan.md` lên v0.2 `Approved`, `tasks.md` `Active`. Phạm vi: hoàn tất v1, không thêm tính năng. Không sửa spec `Approved` nào, không sửa `specs/README.md` hay `06_CONSISTENCY_DECISIONS.md` (đợt sync sau).

## 1. Quyết định đóng câu hỏi mở

| Câu hỏi | Quyết định | Căn cứ |
|---|---|---|
| **Q-U06-01** (tên tệp en) | Tệp en dùng cùng tên và anchor với vi. Đổi tên `en/01-quick-start.md` và `en/13-ai-and-privacy.md` ở T-U06-11. | DEC-102, Q-F05-06, REQ-U05-10 |
| **Q-U06-02** ("≥ 40 bài") | "Bài" = mục H2 có anchor. Hiện có 47. | DEC-102 |
| **Q-U06-03** (renderer) | markdown-it lúc build, `html:false` + allowlist; không DOMPurify lúc chạy. | DEC-102 |
| **Q-U06-04** (IPC `guide_*`) | Không dùng, bỏ khỏi API. | DEC-104; mã chưa có command nào tên này |
| **Q-U06-05** (công thức) | `{recipe=<id>}` + tệp JSON; tên ở key `common.guide.recipe.<id>`, cũng là nhãn History. | Đề xuất của spec; REQ-P13-17 lưu `label_key` |
| **Q-U06-06** (ngăn kéo) | Ngăn kéo không modal trong vùng `right`: đứng cạnh panel phải khi vùng làm việc còn ≥ 480 px, nếu không thì phủ panel phải. | Đề xuất của spec; REQ-U01-02. **Chưa có ý kiến UX Lead**, xem lại ở T-U06-13 |
| **Q-U06-07** (F1) | Mở bài của module hiện tại, chỉ khi F05 không dùng phím đó. Menu mở trang chủ. | Đề xuất của spec; DEC-101 |

**Hoãn sau v1:** tạm hiện panel ẩn khi "Dùng thử"; `[[try:…]]` ngoài module Chỉnh sửa; guide cửa sổ rời; video; cập nhật guide qua mạng; xuất PDF (IMP-GUIDE-007); phản hồi "Trang này có hữu ích không?". Ctrl+K (FR-170) và từ điển thuật ngữ (FR-169) vẫn ngoài phạm vi như bản nháp.

## 2. Đồng bộ với mã đã merge và spec Approved

- **"Dùng thử":** bản nháp cần `PanelRegistry.revealTemporarily` và tra ngược `toolKey`, cả hai không có ở U01. Nay tra bằng `manifest.develop.json` (U03) và `PanelRegistry.visible`; control ẩn ở chế độ hiện tại thì nút vô hiệu và nêu chế độ cần chọn. T-U06-08 thêm `data-help-key` cho `Slider`, `Toggle`, `ColorWheel`.
- **F1:** `AppShell` không đăng ký F1 với `ShortcutRegistry` vì F05 giữ phím này, và registry không có phạm vi `guide`. Thêm REQ-U06-25/AC-U06-15 để bài của module không ghi đè bài của control ở lần nhấn F1 thứ hai.
- **Phím đơn:** `AppShell` nghe phím trên `window`, nên đang đọc guide mà nhấn `1` sẽ gắn sao cho ảnh. REQ-U06-11 chặn phím đơn trong ngăn.
- **Bố cục:** bản nháp vừa thay panel phải vừa đòi slider panel phải dùng được khi guide mở. REQ-U06-12 nay có hai chế độ rõ ràng theo ngưỡng 480 px.
- **Nhãn History:** `dev_set_params` nhận key i18n (`label = nameKey`), không nhận chữ đã dịch.
- **Bản en:** bản nháp chỉ bắt buộc 4 tệp en, nhưng `HELP-ANCHOR-EN` của U05 đòi mọi `guide_anchor` có ở en từ S8. Nâng `GUIDE-PARITY` lên mọi tệp; thêm T-U06-14, T-U06-15 cho phần dịch.
- **Đường dẫn:** UI là Vite thuần → `ui/public/guide/**`, không phải `ui/static/`. Build chạy qua plugin Vite như `i18nPlugin()`. Catalog lấy ở `ui/tests/fixtures/param_catalog.{raw,rgb}.json`. E2E đặt trong `e2e/help/`.
- **`GUIDE-TRY`:** đối chiếu manifest Develop thay cho `help-keys.json`, vì tệp đó thiếu key động (ghi ở `verification.md` của U05).
- **`settings.ui.guide_width`:** đi qua `extra` của `UiSettings`, không cần CHG cho U01.
- **`tasks.md`:** 15 task `Todo`, đủ Depends (id có thật), Files, Routing, Test trước. Bước `guide:lint` trong CI chỉ bật ở T-U06-11, khi nội dung đã sạch lỗi E.

## 3. Rủi ro còn lại

1. **Dịch en:** 10 tệp chưa có bản en, cần người duyệt. U05 (T-U05-13) chờ phần này để bật mức S8.
2. **Chờ task khác:** trình xem (T-U06-05) chờ T-U01-05, T-U01-07 và T-U09-02, đều còn `Todo`. T-U06-01…04, -11, -14 làm được ngay.
3. **Ngăn phủ panel phải ở 1366×768:** ở màn hình này không vừa đọc vừa kéo slider được nếu không thu panel trái.
4. **Dependency mới:** `markdown-it`, `minisearch` (MIT theo tài liệu của dự án); kiểm license thật khi thêm ở T-U06-01 và T-U06-03.
5. **Đợt sync tài liệu:** 05_API_CONTRACTS §11 (`guide_*`), 06_USER_GUIDE_STRUCTURE (bảng §3 thiếu bài 13 và còn `en/01-quick-start`, vị trí `media/`, `locale_status`), tên tệp en trong `tasks.md` của M01, M02, M04 (`en/05-masks.md`, `en/13-ai-and-privacy.md`), `docs/08-qa` (TC-*-GUIDE-*), `06_CONSISTENCY_DECISIONS.md`, `specs/README.md`.
