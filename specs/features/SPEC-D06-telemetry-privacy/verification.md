---
id: VER-D06
spec: SPEC-D06
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-D06

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-D06-01 | REQ-D06-01, -02 | TC-UNIT-TEL-001, TC-INT-TEL-001 | Đạt TC-UNIT-TEL-001 (mặc định tắt, 4 trường có kiểu, hiệu lực theo major) và TC-INT-TEL-001 (`priv_get_consent` trả tắt khi cài mới và khi sửa tay `crash_reports` mà thiếu `consent_version`; proxy 0 kết nối, không có outbox). Luồng chạy trong test, chưa kiểm trong app thật | `cargo test -p literaw-core --test settings_migrate` (7/7), `cargo test -p literaw-app --test privacy_defaults` (3/3), `cargo test -p literaw-app --test privacy_consent` (8/8), `cargo test -p literaw-app --test privacy_ipc` (4/4), `cargo test -p literaw-app --test no_network` (3/3). |
| AC-D06-02 | REQ-D06-03, -04, -06 | TC-E2E-TEL-001, TC-UNIT-TEL-002 | Đạt TC-UNIT-TEL-002 (`ConsentStore`, nhật ký đồng ý, chặn `settings_set`, rút đồng ý ở `settings_reset("privacy")`, đặt lại khi tăng major); `priv_set_consent` đã gọi `ConsentStore::set` và phát `settings://changed`; UI gọi lệnh này từ T-D06-09: phần component của TC-E2E-TEL-001 đạt (công tắc tắt sẵn, Esc/Enter/"Để sau" giữ tắt và ghi 1 lần, chờ wizard đóng, hoãn khi mở kèm tệp) bằng `pnpm -C ui exec vitest run tests/privacy` (10/10); phần E2E Playwright chờ T-D06-10 | `cargo test -p literaw-core --test settings_migrate` (7/7), `cargo test -p literaw-app --test privacy_consent` (8/8), `cargo test -p literaw-app --lib ipc::settings` (2/2). |
| AC-D06-03 | REQ-D06-05 | TC-INT-TEL-002 | Đạt ở thư viện: tắt báo lỗi khi đang gửi tới mock đọc chậm hoặc ngừng đọc → ngắt ≤ 1 s, mock không nhận đủ body, không request mới; đang chờ giữa hai lần thử → không thử tiếp. Tín hiệu phiên chờ T-D06-13; chưa kiểm trong app thật | `cargo test -p literaw-app --test privacy_crash` (9/9): `withdrawing_consent_cuts_a_request_in_flight`, `withdrawing_consent_between_attempts_stops_the_retries`. |
| AC-D06-04 | REQ-D06-07, -11 | TC-UNIT-TEL-003, TC-UNIT-TEL-004, TC-INT-TEL-008 | Hoãn sau v1 (CHG-0110) | |
| AC-D06-05 | REQ-D06-08, -09 | TC-UNIT-TEL-005, TC-INT-TEL-004 (phần chuẩn bị) | Đạt phần guard, minidump, schema và chuẩn bị envelope. Tên tệp trong thư viện → `pii_blocked`, mock 0 request, lỗi không chứa giá trị trùng. | `cargo test -p literaw-telemetry`: `privacy_no_pii` 8 đạt, `bundle` 3 đạt. `privacy_envelope` xác nhận thay mã băm bằng `<h:0>` và chặn tên tệp runtime, địa chỉ IP. `privacy_crash`: `pii_and_oversize_are_refused_without_a_request`. |
| AC-D06-06 | REQ-D06-10 | TC-UNIT-TEL-006 | Hoãn sau v1 (CHG-0110) | |
| AC-D06-07 | REQ-D06-12, -19 | TC-INT-TEL-003 | Đạt phần đồng ý: DSN vắng hoặc sai → không khả dụng, `needsPrompt=false`, bật → `E_INVALID_ARG`; thống kê luôn không khả dụng; Air-gapped tắt hiệu lực nhưng giữ lựa chọn đã lưu. Khi gửi: Air-gapped → `E_NETWORK_OFF`, thiếu đồng ý hoặc DSN → `E_CONSENT_REQUIRED`, 0 request. Chờ T-D06-13 (tín hiệu phiên), T-D06-10 (E2E). Phần UI (ẩn công tắc khi DSN vắng, chú thích Air-gapped) đạt ở T-D06-09, `ui/tests/privacy/consent.test.ts` | `cargo test -p literaw-app --test privacy_ipc` (4/4); `privacy_crash`: `air_gapped_or_missing_consent_sends_nothing`. |
| AC-D06-08 | REQ-D06-13, -14, -15 | TC-INT-TEL-004 | Đạt ở thư viện với mock loopback: không tự gửi; chỉ kèm minidump đã che khi chọn, tệp gốc giữ nguyên; > 5 MB → `too_large`; 503 → 3 lần rồi `network`, báo cáo vẫn chờ; 4xx và redirect → 1 lần, không theo. Nút gửi chờ T-D06-14; chưa gửi tới Sentry thật (chưa có DSN staging) | `cargo test -p literaw-telemetry --test privacy_envelope`: 6 đạt. Event chỉ lấy trường F06 cho phép, attachment chỉ có khi được chọn cho báo cáo native, bản sao UTF-8/UTF-16LE đã che, tệp gốc giữ nguyên và gzip vượt 5 MiB bị từ chối. `cargo test -p literaw-app --test privacy_crash`: 9 đạt. |
| AC-D06-09 | REQ-D06-16 | TC-INT-TEL-005 | Đạt phần tuần tự hóa. Luồng khởi động và đồng ý chờ T-D06-13. | `privacy_envelope` kiểm ba trạng thái trong mục `sessions`, `started` làm tròn xuống giờ và thiếu `did`/`sid`. |
| AC-D06-10 | REQ-D06-17 | TC-INT-TEL-006, TC-E2E-TEL-002 | Đạt TC-INT-TEL-006: JSON của `crash::preview` trùng hash với body mock nhận sau giải nén; lần gửi có trong danh sách đã gửi, giữ 90 ngày. UI chờ T-D06-14 (TC-E2E-TEL-002). | `privacy_envelope` xác nhận `event_id` ổn định và hash JSON xem trước trùng hash byte giải nén sau lần dựng độc lập. `privacy_crash`: `a_sent_report_matches_its_preview_and_is_listed`, `sent_entries_expire_after_90_days`. |
| AC-D06-11 | REQ-D06-18 | TC-INT-TEL-007 | Đạt ở thư viện: thư mục `crash/` chỉ còn `ledger.json` (không đổi) và `crash-sent.jsonl`, đồng ý giữ nguyên, trả `eventIds` đã gửi, không request mới. UI xác nhận chờ T-D06-14 | `privacy_crash`: `deleting_my_data_keeps_the_ledger_the_sent_list_and_the_choice`. |
| AC-D06-12 | REQ-D06-20 | TC-UNIT-TEL-007 | Đạt phần khóa i18n vi/en, trích dẫn Luật 91/2025/QH15 + NĐ 356/2025 và mục sổ hướng dẫn; chờ Legal ký mục §5 và cung cấp thông tin liên hệ thay `{contact}` | `cargo test -p literaw-telemetry --test privacy_locale` (2 đạt); `pnpm i18n:check` (0 lỗi); `pnpm guide:lint` (0 lỗi). |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-TEL-001…007, TC-INT-TEL-001…008, TC-E2E-TEL-001…002, TC-PERF-TEL-001 (khớp tiền tố RTM `TC-INT-TEL-*`, `TC-E2E-TEL-*`). TC-INT-UPD-010 (08-qa) được thay bằng TC-INT-TEL-001/004.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Kết nối khi tắt | 0 | | Win CI + proxy | |
| Dừng gửi khi rút đồng ý | ≤ 1 s | < 1 s (test khẳng định) | CI + mock | Đạt với mock |
| Crash report | ≤ 5 MB sau nén | lớn hơn bị từ chối, 0 request | mock | Đạt với mock |
| `track_*`, băng thông thống kê | Hoãn sau v1 | — | — | — |

## 3. Golden/Ảnh
- Không áp dụng. **Privacy review thủ công:** bắt 3 payload thật (crash không minidump, crash có minidump, 1 tín hiệu phiên) trên staging; Tech Lead + Legal xác nhận không PII — đính kèm (đã che) vào bằng chứng. Cần DSN staging (SPEC-D05).

## 4. i18n / Tooltip / Guide / A11y
- [x] vi/en `common.privacy.*`  - [x] tooltip 3 tool-leaf `common.settings.privacy.*`  - [x] guide `12-cau-hoi-thuong-gap#quyen-rieng-tu`, `#du-lieu-gui-di`, `#xoa-du-lieu`  - [ ] không dark pattern (UX review)  - [ ] axe 0 lỗi nghiêm trọng

## 5. Hiến chương / Pháp lý (cổng đặt `LITERAW_SENTRY_DSN` cho beta/prod)
- [ ] Điều 1.2–1.4, 5, 10, 11, 12.1 đạt; CLAUDE.md quy tắc 7 đạt (mặc định tắt, không dữ liệu ảnh).
- [ ] Legal ký văn bản đồng ý/chính sách theo Luật 91/2025/QH15 + NĐ 356/2025 (BLK-011).
- [ ] Legal đóng phần Q-21 cho báo lỗi: vùng Sentry, chuyển dữ liệu ra nước ngoài, DPIA, thời hạn lưu 90 ngày (DEC-146).
- [ ] Legal chấp nhận minidump đã che khi người dùng tick (Q-F06-03).

Chưa đủ 4 mục thì build phát hành không có DSN và công tắc báo lỗi ẩn (REQ-D06-12).

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-D06-01…06 đã đóng (CHG-0110); phần pháp lý của Q-21 còn mở.
- Chưa có thông tin liên hệ của bên kiểm soát dữ liệu (`11-legal/02` §12); `common.privacy.contact` đang dùng placeholder `{contact}` (T-D06-08).
- **Hoãn sau v1 (CHG-0110):** REQ-D06-07, REQ-D06-10, REQ-D06-11, AC-D06-04, AC-D06-06, T-D06-02, T-D06-05; phần thống kê của FR-194.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  Legal: ___
