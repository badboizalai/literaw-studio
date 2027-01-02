# 01 — Quy trình phát hành
- **Mục đích**: Release train, versioning, changelog, beta, go/no-go, hotfix.
- **Chủ sở hữu**: QA/Release Engineer + PM. **Trạng thái**: Draft
- **Liên kết**: `../09-devops/01_CI_CD.md`, `../09-devops/03_AUTO_UPDATE.md`, `02_SUPPORT_OPS.md`

## 1. Release train
| Loại | Tần suất | Nội dung | Kênh |
|---|---|---|---|
| Nightly | hằng đêm | build tự động, nội bộ | internal |
| Beta | 2 tuần/lần (cuối sprint) | tính năng mới, kiểm thử cộng đồng | beta |
| Minor stable (1.x.0) | ~6–8 tuần | tính năng + preset/trend pack | stable (staged) |
| Patch (1.x.y) | khi cần | sửa lỗi | stable |
| Trend pack (nội dung) | theo mùa (Tết, mùa cưới, mùa kỷ yếu) | preset/LUT, không đổi code | stable |

Quy tắc đóng băng: code freeze T-3 ngày trước ngày phát hành; chỉ nhận fix blocker. Phát hành tránh thứ Sáu chiều và dịp lễ lớn.

## 2. Versioning
SemVer: MAJOR (đổi định dạng/giấy phép/phá vỡ tương thích), MINOR (tính năng), PATCH (sửa lỗi). Beta: `1.3.0-beta.N`. Quy tắc `schema_version` sidecar độc lập (xem `02_PACKAGING_WINDOWS.md`).

## 3. Changelog (git-cliff)
Conventional Commits (`feat:`, `fix:`, `perf:`, `i18n:`, `preset:`, `docs:`, `chore:`). Mỗi commit hướng người dùng thêm trailer `User-Facing:` (vi) để sinh ghi chú tiếng Việt.
```toml
# cliff.toml
[changelog]
header = "# Nhật ký thay đổi\n"
body = """
## {{ version }} — {{ timestamp | date(format="%d/%m/%Y") }}
{% for group, commits in commits | group_by(attribute="group") %}
### {{ group | upper_first }}
{% for c in commits %}- {{ c.message | upper_first }}{% endfor %}
{% endfor %}"""
[git]
conventional_commits = true
filter_unconventional = true
commit_parsers = [
  { message = "^feat",   group = "Tính năng mới" },
  { message = "^preset", group = "Preset & Trend" },
  { message = "^fix",    group = "Sửa lỗi" },
  { message = "^perf",   group = "Hiệu năng" },
  { message = "^i18n",   group = "Ngôn ngữ" },
  { message = "^(chore|ci|test|docs)", skip = true },
]
```
```bash
git cliff --tag v1.2.0 --unreleased -o CHANGELOG.md
```
Bản dịch EN: `CHANGELOG.en.md` do Product duyệt; ghi chú trong updater lấy từ đây (`notes`, `notes_en`).

## 4. Chương trình Beta
- Closed beta 30–50 photographer VN (Phase 6, 3 tuần), tuyển qua group Facebook/Zalo; ký NDA nhẹ + đồng ý điều khoản beta. **[Cần luật sư xem điều khoản]**
- Chỉ gửi build đã ký và qua cổng SPEC-D02 §10 cho tester, kể cả beta kín.
- Phân nhóm: cưới/studio, chân dung, du lịch/đường phố, creator; có máy ảnh Fuji X-Trans, Sony, Canon, Nikon (đủ đa dạng RAW).
- Kênh phản hồi: group Zalo kín + form (Google Form/Tally) + nút "Báo lỗi" trong app (đính kèm gói chẩn đoán).
- Chỉ số thoát beta: crash-free ≥ 99,5%; 0 lỗi P0/P1 mở; mở RAW p95 ≤ 1,5s; RAM idle ≤ 400 MB; NPS ≥ 40; ≥ 70% tester hoàn thành ≥ 3 công việc thật.
- Tặng licence trọn đời/giảm giá cho tester tích cực.

## 5. Checklist Go/No-Go
| # | Hạng mục | Tiêu chí | Chủ | Go? |
|---|---|---|---|---|
| 1 | Test tự động | PR/nightly xanh, golden-image pass | QA | |
| 2 | Lỗi mở | 0 P0, 0 P1, P2 có workaround | QA | |
| 3 | Hiệu năng | đạt NFR so với baseline | Tech Lead | |
| 4 | Tương thích RAW | ma trận máy ảnh theo kế hoạch pass | Imaging | |
| 5 | i18n | vi/en đủ key, kiểm tra tràn UI | Frontend | |
| 6 | Cài/gỡ | per-user, per-machine, portable, nâng cấp N-1 | QA | |
| 7 | Ký code | `signtool verify` OK, SmartScreen thử | Release | |
| 8 | Updater | chữ ký minisign, thử rollout | Release | |
| 9 | Pháp lý | `cargo deny` sạch, NOTICE/licenses đủ, EULA/Privacy khớp bản | Legal | |
| 10 | Tài liệu | Sổ hướng dẫn, release notes, FAQ | PM/BA | |
| 11 | Hỗ trợ | kênh sẵn sàng, known issues cập nhật | Support | |
| 12 | Rollback | kế hoạch, manifest chặn thử | Release | |
Quyết định tại cuộc họp Go/No-Go (PM chủ trì); bất kỳ "No" ở mục 1,2,7,9 = No-Go.

## 6. Các bước phát hành
1. Cắt nhánh `release/1.x`, bump version, sinh changelog.
2. Tag → pipeline release (cần approval môi trường `production`).
3. QA smoke trên máy sạch (Win10 22H2, Win11) từ GitHub Release **draft**.
4. Publish; manifest `rollout_percent=10`.
5. Theo dõi 24h (Sentry/support) → 30% → 100%.
6. Thông báo (Facebook, Zalo OA, email), cập nhật trang tải.
7. Retro 30 phút, ghi bài học.

## 7. Hotfix
| Mức | Định nghĩa | SLA |
|---|---|---|
| P0 | Mất/hỏng dữ liệu, crash khi khởi động, bảo mật | Chặn rollout ngay; fix ≤ 24h |
| P1 | Chức năng chính hỏng, nhiều người dùng | ≤ 3 ngày |
| P2 | Lỗi có workaround | vào train kế tiếp |
Quy trình hotfix: nhánh `hotfix/1.x.y` từ tag → fix tối thiểu + test hồi quy → tag patch → rollout 30%→100% rút gọn (6h) → merge ngược về `main`. Nếu P0 trên bản đang phát tán: đặt `blocked_versions` trước tiên.

## 8. Postmortem
Mọi P0/P1: bản không đổ lỗi trong 5 ngày làm việc (dòng thời gian, nguyên nhân gốc, hành động). Lưu ở `docs/10-release-ops/postmortems/`.
