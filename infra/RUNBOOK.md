# Runbook hạ tầng LiteRAW (SPEC-D05)

Hiện chỉ có phần Sentry (T-D05-05); các mục vận hành còn lại thuộc T-D05-11.

## Sentry: checklist scrub (QA/Release Engineer)

**Không bật DSN trong bất kỳ bản build nào trước khi đánh dấu đủ các mục dưới đây.** Chỉ làm sau khi đóng các cổng ở spec §10.

Module `modules/sentry` chưa khai các cờ scrub, vì schema provider chưa được đối chiếu. Đặt thủ công trong UI, cho từng project `literaw-desktop-<env>`:

- [ ] Organization được tạo đúng vùng của `sentry_region` (mặc định EU; vùng không đổi được bằng project).
- [ ] Data scrubber: bật, gồm cả bộ scrubber mặc định.
- [ ] Scrub IP / không lưu địa chỉ IP: bật.
- [ ] Store native crash reports: bật (minidump chỉ gửi khi người dùng tick, SPEC-D06).
- [ ] Ảnh chụp màn hình cấu hình (không chứa dữ liệu thật) đã lưu làm bằng chứng AC-D05-06.

Người kiểm: ______  Ngày: ______  Env: ______

## Sentry: alert rule (chưa có trong Terraform)

Trước khi bật DSN, tạo 2 alert (P1) trong UI, hoặc bổ sung vào module sau khi đối chiếu schema:

- [ ] Crash-free sessions < 99% trên release mới (≥ 100 phiên).
- [ ] Issue mới ảnh hưởng > 5% người dùng.

`plan_assert.py` yêu cầu đúng 2 alert trong plan, nên plan sẽ không đạt cho tới khi module có đủ.

Tài liệu cần đọc (provider `jianyuan/sentry`, đúng bản được khoá):

- <https://github.com/jianyuan/terraform-provider-sentry/blob/main/docs/resources/metric_alert.md>
- <https://github.com/jianyuan/terraform-provider-sentry/blob/main/docs/resources/issue_alert.md>
- <https://github.com/jianyuan/terraform-provider-sentry/blob/main/docs/resources/project.md> (cờ scrub)
- <https://github.com/jianyuan/terraform-provider-sentry/blob/main/docs/index.md> (`base_url` cho vùng EU)
