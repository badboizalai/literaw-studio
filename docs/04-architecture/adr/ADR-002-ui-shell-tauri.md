# ADR-002 — UI shell: Tauri v2 vs Electron vs Qt vs egui
- **Chủ sở hữu:** Tech Lead | **Ngày:** 2026-12-16 | **Status:** Accepted
- **Liên kết:** [PROJECT_BRIEF](../../PROJECT_BRIEF.md), [01_ARCHITECTURE_OVERVIEW](../01_ARCHITECTURE_OVERVIEW.md)

## Context
UI cần đẹp, i18n tức thì, tooltip phong phú, guide viewer; bundle nhỏ, RAM thấp; dùng chung Rust core; ảnh preview hiệu năng cao.

## Decision
**Tauri v2** (Rust host + WebView2 trên Windows). Frontend web (Svelte 5 — ADR-003). Preview frame qua `PreviewSink` (01 §6.2).

## Alternatives
| | Tauri v2 | Electron | Qt (QML/Widgets) | egui / Slint |
|---|---|---|---|---|
| Bundle | ~10–25 MB (+ core) | 120–180 MB | 40–100 MB + giấy phép LGPL/Commercial | ~10 MB |
| RAM idle UI | ~100–180 MB (WebView2) | 250–400 MB | 80–150 MB | 40–80 MB |
| Tích hợp Rust | Native | qua napi/IPC | cxx-qt (non-trivial) | Native |
| UI đẹp, tooltip, markdown guide, i18n web | Tốt (HTML/CSS) | Tốt | Trung bình | Hạn chế (font tiếng Việt, rich text, a11y) |
| Webview runtime | WebView2 có sẵn Win10/11 (Evergreen) | Chromium đóng gói | không | không |
| Embed wgpu | Khó nhưng có đường (child window / shared buffer) | Khó tương tự | QRhi/QtQuick3D | Tốt nhất |
| Dev trên Linux | webkit2gtk (khác engine!) | Cùng Chromium | tốt | tốt |

## Consequences
- (+) Nhẹ, an toàn (capability), updater tích hợp, NSIS cross-build (ADR-009).
- (+) RapidRAW chứng minh khả thi (tham khảo kiến trúc, không copy code — AGPL).
- (−) Khác biệt WebView2 (Chromium) và WebKitGTK (Linux dev) → UI test E2E phải chạy trên Windows CI (tauri-driver/WebView2); dev Linux chỉ để lập trình nhanh.
- (−) Preview qua webview cần thiết kế riêng (SharedBuffer/protocol) — rủi ro BLK-ARCH-01, có kế hoạch dự phòng.
- (−) Phụ thuộc WebView2 Runtime: installer NSIS dùng bootstrapper tải/ nhúng Evergreen (offline: `webviewInstallMode: offlineInstaller`, +~130 MB — phát hành bản "offline" riêng).
- Phương án dự phòng nếu Tauri không đạt: egui/Slint với renderer wgpu thuần (core không đổi, vì core độc lập UI).
