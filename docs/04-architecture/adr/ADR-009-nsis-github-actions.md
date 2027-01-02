# ADR-009 — Đóng gói: NSIS qua GitHub Actions windows-latest (cargo-xwin phụ)
- **Chủ sở hữu:** Tech Lead | **Ngày:** 2026-12-16 | **Status:** Accepted
- **Liên kết:** [PROJECT_BRIEF](../../PROJECT_BRIEF.md), [01_ARCHITECTURE_OVERVIEW](../01_ARCHITECTURE_OVERVIEW.md)

## Context
Dev trên WSL Ubuntu 24.04, nhưng cần `.exe` Windows ổn định, ký số được, có LibRaw (C++) và ONNX Runtime DLL. Tauri v2 cross-compile từ Linux chỉ hỗ trợ **NSIS** (không MSI/WiX); code signing không hỗ trợ khi cross.

## Decision
- **Đường chính (release):** GitHub Actions `windows-latest` → `pnpm tauri build` (NSIS, target `x86_64-pc-windows-msvc`), ký Authenticode + ký updater (minisign), upload R2/GitHub Release. Provider qua cấu hình: ưu tiên Azure Trusted Signing, dự phòng chứng chỉ OV/EV trong Azure Key Vault HSM (DEC-180).
- **Đường phụ (dev/smoke):** `cargo-xwin` trên WSL để kiểm tra biên dịch/chạy thử bằng Wine/máy Windows; không dùng cho release.
- Installer: NSIS per-user (`currentUser`, không cần admin), ngôn ngữ `Vietnamese` + `English`, WebView2 `downloadBootstrapper` (bản offline: `offlineInstaller`), cài kèm `libraw.dll`, `onnxruntime.dll`, `DirectML.dll`, resource locales & guide.

## Alternatives
| | GH Actions windows-latest | cargo-xwin trên WSL | Máy Windows tự dựng | MSI (WiX) |
|---|---|---|---|---|
| Độ tin cậy với C++ deps | Cao (MSVC thật) | Thấp–TB (clang-cl, cc crate) | Cao | Cao |
| Ký code | ✔ | ✗ | ✔ | ✔ |
| Chi phí | Free tier / ~0.008$/phút Win | 0 | Công sức | |
| Tái lập | Cao (YAML) | TB | Thấp | |

## Consequences
- (+) Bản release nhất quán, có audit; cache `sccache`/`rust-cache` giảm thời gian (target < 20 phút).
- (−) Phản hồi chậm hơn local → job smoke test nhanh (`cargo check` windows) trên PR.
- (−) Cần cert Authenticode (chi phí; trong lúc chờ → cảnh báo SmartScreen).
- (−) MSI doanh nghiệp (GPO) không hỗ trợ ở 1.0 → ghi vào roadmap (job Windows riêng).
- Chi tiết workflow: 09-devops, 07-engineering/02, 01.
