# 05 — Observability
- **Mục đích**: Crash reporting, log cục bộ, telemetry opt-in, dashboard, cảnh báo.
- **Chủ sở hữu**: QA/Release Engineer. **Trạng thái**: Draft
- **Liên kết**: `04_INFRA_TERRAFORM.md`, `../11-legal/02_PRIVACY_POLICY_DRAFT.md`, `../10-release-ops/02_SUPPORT_OPS.md`

## 1. Nguyên tắc riêng tư
- **Mặc định TẮT** mọi gửi dữ liệu ra ngoài (crash + telemetry). Lần chạy đầu hỏi rõ, tiếng Việt, 2 công tắc riêng.
- Không bao giờ gửi: ảnh, thumbnail, tên file/đường dẫn đầy đủ, dữ liệu khuôn mặt/landmark, EXIF vị trí, email.
- Làm sạch (scrub) đường dẫn: thay `C:\Users\<tên>` bằng `%USER%`.

## 2. Crash reporting (sentry-rust + minidump)
```toml
# Cargo.toml
[dependencies]
sentry = { version = "0.34", default-features = false, features = ["backtrace","contexts","panic","reqwest","rustls"] }
sentry-tracing = "0.34"
```
```rust
fn init_crash_reporting(cfg: &Settings) -> Option<sentry::ClientInitGuard> {
    if !cfg.privacy.crash_reports { return None; }
    Some(sentry::init((env!("SENTRY_DSN"), sentry::ClientOptions {
        release: sentry::release_name!(),
        environment: Some(env!("LITERAW_ENV").into()),
        send_default_pii: false,
        before_send: Some(std::sync::Arc::new(|mut ev| { scrub_paths(&mut ev); Some(ev) })),
        ..Default::default()
    })))
}
```
- Panic Rust: bắt bằng `sentry` panic integration. Crash native (LibRaw/driver GPU): dùng `sentry-native` / `minidumper` + `crash-handler` ở tiến trình phụ, ghi `.dmp` vào `%LOCALAPPDATA%\LiteRAW\crashes`; lần chạy sau hỏi người dùng có gửi không (hiện nội dung tóm tắt).
- Upload PDB lúc release để giải mã stack (xem `01_CI_CD.md`).
- Gắn tag: `app_version`, `gpu_vendor`, `directml`, `os_build`, `raw_make` (hãng máy ảnh, không gồm tên file).

## 3. Log cục bộ (tracing)
```rust
let dir = dirs::data_dir().unwrap().join("LiteRAW").join("logs"); // %APPDATA%\LiteRAW\logs
let file = tracing_appender::rolling::Builder::new()
    .rotation(tracing_appender::rolling::Rotation::DAILY)
    .filename_prefix("literaw").filename_suffix("log")
    .max_log_files(7).build(dir)?;
let (nb, _guard) = tracing_appender::non_blocking(file);
tracing_subscriber::fmt().with_writer(nb).with_ansi(false)
    .with_env_filter(EnvFilter::from_default_env().add_directive("literaw=info".parse()?)).init();
```
- Giữ 7 file (≈ 7 ngày), tối đa ~50 MB tổng. Cấp độ mặc định `info`; bật `debug` bằng Cài đặt → Nâng cao.
- Không log đường dẫn đầy đủ ở `info`; chỉ ở `debug` và được scrub khi xuất gói chẩn đoán.
- Menu Trợ giúp → "Mở thư mục log", "Xuất gói chẩn đoán" (xem `02_SUPPORT_OPS.md`).

## 4. Telemetry opt-in — danh sách sự kiện
Tất cả ẩn danh; `install_id` ngẫu nhiên xoay vòng 90 ngày; có nút "Xem dữ liệu sẽ gửi" và "Xoá ID".
| Sự kiện | Thuộc tính | Mục đích |
|---|---|---|
| `app_start` | version, os_build, locale, gpu_vendor, ram_gb_bucket | Cấu hình phổ biến |
| `startup_perf` | ms bucket (cold/warm) | Theo dõi hiệu năng |
| `raw_open` | camera_make, format, duration_ms_bucket | Ưu tiên định dạng |
| `export_done` | format, count_bucket, duration_ms_bucket | Hiệu năng export |
| `tool_used` | tool_id (danh mục cố định) | Ưu tiên UX, không có giá trị slider |
| `preset_applied` | preset_id (pack chính thức) | Đánh giá trend pack |
| `ai_feature_used` | feature_id, provider (dml/cpu), duration bucket | Hiệu quả AI |
| `ai_model_download` | model_id, ok/fail | Độ tin cậy tải |
| `language_changed` | to (vi/en) | Quyết định i18n |
| `update_check/update_failed` | channel, reason | Sức khoẻ updater |
| `error_shown` | error_code | Lỗi thường gặp |
Không có: sự kiện theo từng lần kéo slider, tên preset do người dùng tạo, nội dung ảnh.
Tần suất: gom và gửi ≤ 1 lần/giờ; hàng đợi ≤ 200 sự kiện.

## 5. Dashboard
| Dashboard | Chỉ số |
|---|---|
| Sức khoẻ release (Sentry) | crash-free sessions/users theo version, top issues, regression |
| Hiệu năng (PostHog) | p50/p95 mở RAW, startup, export 100 ảnh theo GPU |
| Adoption | DAU/WAU ẩn danh, tỉ lệ vi/en, kênh beta/stable |
| Tính năng | top tool, top preset, tỉ lệ dùng AI, tỉ lệ rớt CPU fallback |
| Updater | tỉ lệ thành công/thất bại, thời gian tới 90% đã cập nhật |

## 6. Cảnh báo
| Điều kiện | Mức | Kênh |
|---|---|---|
| Crash-free sessions < 99% (release mới, ≥ 100 phiên) | P1 | Slack/Zalo group dev, email |
| Issue mới ảnh hưởng > 5% người dùng | P1 | như trên |
| `update_failed` > 5% | P1 | như trên |
| p95 mở RAW tăng > 30% so với bản trước | P2 | email |
| Worker 5xx > 1% 15 phút | P2 | Cloudflare notification |
Quy trình xử lý P1: xem `10-release-ops/01_RELEASE_PROCESS.md` (hotfix, chặn rollout).

## 7. Thu thập đồng ý
Màn hình lần chạy đầu: 2 checkbox mặc định bỏ chọn, liên kết Chính sách riêng tư; có thể đổi sau trong Cài đặt → Quyền riêng tư; lưu thời điểm + phiên bản chính sách đã đồng ý. **[Cần luật sư xác minh cơ chế đồng ý theo Luật 91/2025/QH15 + NĐ 356/2025]**
