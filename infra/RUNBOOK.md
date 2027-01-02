# Runbook hạ tầng LiteRAW (SPEC-D05)

Hiện chỉ có phần Sentry (T-D05-05); các mục vận hành còn lại thuộc T-D05-11.

## Sentry: checklist scrub (QA/Release Engineer)

**Không bật DSN trong bất kỳ bản build nào trước khi đánh dấu đủ các mục dưới đây.** Chỉ làm sau khi đóng các cổng ở spec §10.

Provider Sentry 0.14.13 không có các cờ scrub trong resource `sentry_project`. Đặt thủ công trong UI, cho từng project `literaw-desktop-<env>`:

- [ ] Organization được tạo đúng vùng của `sentry_region` (mặc định EU; vùng không đổi được bằng project).
- [ ] Data scrubber: bật, gồm cả bộ scrubber mặc định.
- [ ] Scrub IP / không lưu địa chỉ IP: bật.
- [ ] Store native crash reports: bật (minidump chỉ gửi khi người dùng tick, SPEC-D06).
- [ ] Ảnh chụp màn hình cấu hình (không chứa dữ liệu thật) đã lưu làm bằng chứng AC-D05-06.

Người kiểm: ______  Ngày: ______  Env: ______

## Sentry: cấu hình theo vùng và alert

Root cấu hình provider cho organization ở vùng `sentry_region`, mặc định EU, và
truyền cùng giá trị vào module. Với Sentry SaaS, API mặc định
`https://sentry.io/api/` định tuyến theo organization. Biến vùng không di chuyển
dữ liệu của organization đã tạo.

Cả hai alert P1 vẫn là điều kiện trước khi bật DSN:

- Crash-free sessions < 99% trên release mới, với ít nhất 100 phiên. Schema
  `sentry_metric_alert` có ngưỡng tỷ lệ nhưng không có điều kiện số phiên tối thiểu.
- Issue mới ảnh hưởng > 5% người dùng. `sentry_issue_alert` hỗ trợ số người dùng
  tuyệt đối và tỷ lệ phiên bị ảnh hưởng, nhưng thiếu tỷ lệ người dùng bị ảnh hưởng.

`plan_assert.py` vẫn yêu cầu hai alert. Cần xác nhận cách triển khai đúng hai
điều kiện trước khi dùng plan thật cho AC-D05-06.

- <https://registry.terraform.io/providers/jianyuan/sentry/0.14.13/docs/resources/metric_alert>
- <https://registry.terraform.io/providers/jianyuan/sentry/0.14.13/docs/resources/issue_alert>
- <https://registry.terraform.io/providers/jianyuan/sentry/0.14.13/docs/resources/project>
