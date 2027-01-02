---
id: CHG-0110
title: "Duyệt SPEC-D06-telemetry-privacy (đóng câu hỏi mở Q-D06-01..06, thu phạm vi v1, Draft→Approved)"
spec: SPEC-D06-telemetry-privacy
status: Approved
owner: Tech Lead
---
# CHG-0110 — Duyệt SPEC-D06-telemetry-privacy (Gate S1/S2)

> Thực hiện theo ủy quyền duyệt của chủ dự án (tiền lệ `8dd2b61` / `CHG-0001`, `CHG-0107`). Phạm vi do chủ dự án chốt: hoàn thành v1 trước, không thêm tính năng; phần không cần cho v1 đánh dấu hoãn. `spec.md` và `plan.md` v0.2 chuyển `Approved`, `tasks.md` chuyển `Active` (mọi task `Todo`), `verification.md` giữ `Draft`. Không sửa `spec.md` `Approved` nào, không sửa `specs/README.md` hay `06_CONSISTENCY_DECISIONS.md` (đợt đồng bộ sau).
>
> **Không có xác nhận nào của Legal trong CHG này.** Phần pháp lý được khóa bằng cổng DSN (mục 4).

## 1. Quyết định đóng câu hỏi mở

| Câu hỏi | Quyết định | Căn cứ |
|---|---|---|
| **Q-D06-01** (vị trí xử lý, DPIA, Q-21) | v1 chỉ báo lỗi qua Sentry; thống kê sử dụng hoãn sau v1. Vùng Sentry nằm trong DSN, không nằm trong mã. DSN beta/prod chỉ đặt sau khi Legal ký verification §5; không có DSN thì công tắc ẩn. | Mặc định của Q-21 trong `01_CONCEPT_CLARITY.md`; DEC-147. |
| **Q-D06-02** (thời hạn lưu) | Theo DEC-146; v1 chỉ còn báo lỗi 90 ngày, Legal xác nhận cùng văn bản. | DEC-146. |
| **Q-D06-03** (crate `sentry`, HTTP client) | `sentry` `default-features=false`, không feature transport, chỉ dùng kiểu envelope; gửi bằng `reqwest` + rustls có sẵn trong `literaw-app::net`. | Đề xuất của spec. Làm rõ DEC-148 chứ không nới: không có integration nào, chỉ một HTTP client, guard và xem trước chạy trên đúng byte gửi, ngắt được khi rút đồng ý. |
| **Q-D06-04** (thời điểm hỏi) | Hỏi 1 lần sau wizard U07; thông báo crash chỉ có liên kết tới mục Quyền riêng tư. | DEC-144. |
| **Q-D06-05** (`raw_make`) | Không gửi ở v1. | `crash-report.schema.json` của F06 không có trường này; phương án thận trọng nhất. |
| **Q-D06-06** (NĐ 13/2023) | Đã xong ở NFR-050, 05_OBS, 04_INFRA; còn `11-legal/02_PRIVACY_POLICY_DRAFT.md` do Legal sửa. | DEC-026, BLK-011. |

## 2. Quyết định khi đối chiếu mã đã merge và spec Approved

- **Gửi khi người dùng bấm, không tự gửi.** Bản nháp vừa yêu cầu tự gửi lúc khởi động vừa yêu cầu tick minidump từng báo cáo. REQ-F06-10 và prop `onSend` của `CrashNotice.svelte` đã merge là gửi theo nút bấm, nên chọn cách này.
- **Minidump chỉ gửi bản sao đã che.** Bản nháp cấm đường dẫn/username trong payload nhưng lại gửi `.dmp` nguyên bản. Q-F06-03 đã chốt "chỉ gửi khi đồng ý, scrub", nên ghi đè cùng độ dài các giá trị đã biết (UTF-8 và UTF-16LE).
- **Mã băm đường dẫn thay bằng `<h:0>`.** `main.rs` tạo `Redactor` với salt toàn số 0, nên mã băm 32 bit của tên phổ biến dò ngược được nếu gửi đi.
- **Đồng ý chỉ ghi qua `priv_set_consent`.** `settings_set` nhận trường `privacy.*` lạ vào `extra`, tức là bật được mà không có nhật ký; nay bốn trường đồng ý bị từ chối ở `settings_set`. `settings_reset("privacy")` rút đồng ý và ghi nhật ký. Bật trong tệp sửa tay mà thiếu `consent_version` thì không có hiệu lực.
- **"Để sau" ghi `consent_version`**, vì bản nháp yêu cầu chỉ hỏi 1 lần nhưng vẫn để `null`. Người dùng đã qua wizard trước khi có D06 được hỏi ở lần khởi động kế.
- **Trạng thái phiên** lấy từ `CrashLedger`; `crashed` khác `abnormal` (mất điện, bị tắt) để không làm sai tỉ lệ crash-free. Mục `sessions` tổng hợp không có `did`/`sid`.
- **Vị trí mã:** `ConsentStore` ở `literaw-app` (cần `SettingsStore`); `literaw-telemetry` giữ không mạng, không phụ thuộc `literaw-core`. Mục Cài đặt là `sections/Privacy.svelte`, `order = 80`; hộp thoại nạp bằng `import()`.
- **IPC:** bỏ event `app://privacy-changed` (dùng `settings://changed` có sẵn); thêm `priv_crash_preview`; `priv_preview_outbox` trả `{session, sent[]}`; `priv_get_catalog`, `priv_reset_id` hoãn. Không thêm mã lỗi hay `JobKind`, nên không cần CHG cho SPEC-F04.
- **Settings:** CHG này cho phép T-D06-03 thêm `telemetry`, `crash_reports`, `consent_version`, `consent_at` vào khối `privacy` (`x-owner = SPEC-D06`) và sinh lại `SPEC-U09/contracts/settings.schema.json`. Thay đổi cộng thêm, `schema_version` giữ 2.
- **i18n:** key danh mục sự kiện 5 đoạn của bản nháp trái `locale.schema.json`; hoãn cùng danh mục. v1 có 3 tool-leaf thay vì 5.
- **Xóa dữ liệu:** crash report không mang ID người dùng, nên máy chủ không tìm được theo người. App lưu `event_id` đã gửi trong 90 ngày để người dùng yêu cầu xóa.

## 3. Phần hoãn sau v1

- **Thống kê sử dụng:** REQ-D06-07, REQ-D06-10, REQ-D06-11, AC-D06-04, AC-D06-06, T-D06-02, T-D06-05, `contracts/telemetry-event.schema.json`. Chưa có endpoint và Q-21 chưa đóng; bản nháp cũng đã ẩn công tắc này. Hệ quả: **FR-194 (S, MVP) chỉ đạt phần "không gửi gì trước khi đồng ý"** ở v1; AC-MVP-13 cần ghi chú tương ứng.
- Xóa phía máy chủ theo `telemetry_id`, `raw_make`.

## 4. Rủi ro còn mở

1. **Legal (Q-21, BLK-011):** chưa có xác nhận bằng văn bản. Không có thì v1 phát hành với báo lỗi ẩn, và NFR-031 (M) không đo được qua Sentry.
2. **SPEC-D05 còn Draft:** chưa có DSN staging nên chưa làm được privacy review trên payload thật (T-D06-11). Mã vẫn kiểm được bằng mock.
3. **Khoảng trống của F06:** `main.rs` không gọi `install_panic_hook`, nên app thật chưa tạo `*-panic.json` dù T-F06-05 ghi Done. T-D06-13 nối lại.
4. **Dữ liệu còn sót:** tên riêng lạ trong thông điệp panic/log và dữ liệu stack của minidump không che hết được; giảm thiểu bằng xem trước, tự bấm gửi và tick riêng.
5. **Liên hệ của bên kiểm soát dữ liệu** chưa có trong `11-legal/02` §12; cần trước khi bật DSN.

## 5. Đợt đồng bộ tài liệu sau

`specs/README.md`, `06_CONSISTENCY_DECISIONS.md` (làm rõ DEC-148), `05_API_CONTRACTS.md` §12, `06_DATA_MODEL_FORMATS.md` §7, `05_OBSERVABILITY.md` §2 (mẫu mã `sentry::init` trái DEC-148), `05_ACCEPTANCE_CRITERIA_MVP.md` (AC-MVP-13), `08-qa` (TC mới).
