---
id: CHG-0108
title: "Duyệt SPEC-D03-auto-update (đóng câu hỏi mở, Draft→Approved)"
spec: SPEC-D03-auto-update
status: Approved
owner: Tech Lead
---
# CHG-0108 — Duyệt SPEC-D03-auto-update (Gate S1/S2)

Chủ dự án ủy quyền duyệt thiết kế trong phạm vi hoàn thành v1 theo tiền lệ `8dd2b61` (CHG-0001) và CHG-0100. `spec.md` và `plan.md` phiên bản `0.2` chuyển sang `Approved`; `tasks.md` dùng trạng thái `Active` theo schema `speclint`, với toàn bộ đầu việc ở trạng thái `Todo`. `verification.md` giữ `Draft` chờ bằng chứng triển khai.

## 1. Quyết định đóng câu hỏi mở

| Câu hỏi | Quyết định và lý do |
|---|---|
| Q-D03-01 | Giữ rollback cục bộ 1 phiên bản (REQ-D03-17, DEC-129) trong phạm vi v1.0 theo kết luận Gate G0 của PO (Q-19 tại `01_CONCEPT_CLARITY.md`: đáp ứng NFR-067, lưu tối đa 1 installer ~80 MB) và SPEC-D01 đã duyệt (CHG-0100 giữ `/P /UPDATE /ROLLBACK`). Trong v1.0, kho `updates/previous/` chỉ lưu installer đã xác minh từ lần cập nhật trước qua updater; hoãn tự động tải nền installer cũ sau khi cài tay từ web sang v1.x (khi kho trống, mục rollback bị vô hiệu kèm giải thích). |
| Q-D03-02 | Chốt DEC-130: v1.0 chỉ tải installer đầy đủ (`*-setup.exe`); hoãn delta update (`bsdiff`/`zstd`) và component pack sang sau v1. Cập nhật câu chữ FR-189 thực hiện ở đợt đồng bộ tài liệu sau. |
| Q-D03-03 | Chốt DEC-127 và DEC-141: endpoint duy nhất `https://updates.<domain>/v1/{channel}/windows-x86_64/{current_version}` với host từ `config/<env>.toml` (`updates.literaw.example` khi chưa đóng BLK-003; `127.0.0.1:<port>` ở `config/test.toml`). `07_SECURITY_PRIVACY_ARCH.md` §4 đã khớp; tài liệu devops cũ đồng bộ ở đợt sau. |
| Q-D03-04 | Runtime dùng `tauri-plugin-updater` 2.x (MIT/Apache-2.0, BOM #12), `minisign-verify` (MIT, đồng bộ với plugin updater; tách biệt quyết định `ed25519-dalek` của SPEC-M02), `semver` (đã có trong `Cargo.lock`) và feature `Win32_Security_WinTrust` trên `windows` hiện có (DEC-176), kiểm bằng `cargo deny check` ở T-D03-07. Mock server `tools/update-mock` (chỉ dev/test, không phát hành) tái dùng `tokio` + `hyper` đã có trong `Cargo.lock` (không thêm `axum` hay `tiny_http`), giúp cắt kết nối TCP chính xác theo % mà không tăng phụ thuộc mới. |
| Q-D03-05 | Chốt DEC-128 cho thiết kế kỹ thuật v1.0: chỉ gửi `X-Install-Bucket` ∈ `0..99` tính từ `install_uuid` cục bộ (`updates/state.json`, không rời máy, không phơi qua IPC); Worker không ghi log IP/bucket/User-Agent; `07_SECURITY_PRIVACY_ARCH.md` §6 đã khớp. Ghi nhận xác nhận văn bản của Legal theo Luật 91/2025/QH15 (BLK-011) làm cổng trước Beta/GA trong `verification.md` §6; nếu Legal yêu cầu bỏ header, client ngừng gửi mà không phá Worker (thiếu header mặc định bucket 99). |
| Q-D03-06 | Chốt `Cache-Control: public, max-age=60` và `Vary: X-Install-Bucket` theo DEC-127 và SPEC-D05 REQ-D05-05 để kill switch có hiệu lực ≤ 5 phút. Cập nhật `03_AUTO_UPDATE.md` (đang ghi 300) thực hiện ở đợt đồng bộ tài liệu sau. |

## 2. Đồng bộ với mã đã merge và spec đã Approved

- **IPC, kiểu dữ liệu, job và mã lỗi (SPEC-F04 Approved, DEC-162):**
  - Đổi `UpdateState::Available.size` từ `Option<u64>` sang `Option<u32>` vì `tauri-specta` giữ mặc định BigInt Fail (kích thước tối đa schema 160 MiB nằm gọn trong `u32`), và thêm `#[serde(rename_all_fields = "camelCase")]` cùng `#[tauri_specta(event_name = "app://update-state")]`.
  - Dùng `JobKind::Download` (`"download"`) đã có trong `crates/literaw-app/src/ipc/jobs.rs` thay vì tạo `JobKind` mới; phân biệt tác vụ tải cập nhật qua `jobId` trong `app://update-state`.
  - Ánh xạ toàn bộ lỗi IPC về tập `ErrorCode` đóng của SPEC-F04 (`E_UPDATE_SIGNATURE`, `E_NETWORK_OFF`, `E_PERMISSION`, `E_INVALID_STATE`, `E_CANCELLED`, `E_UNKNOWN`) kèm `params.reason`, không sửa `error-codes.json` của F04; giữ chi tiết có cấu trúc trong `UpdateFailure` của `UpdateState::Failed`.
  - Ghi rõ danh sách đăng ký IPC (T-D03-06): `ipc/mod.rs`, `ipc/events.rs` (`REGISTERED_EVENT_NAMES`), `ipc/version.rs` (`API_VERSION`/`SNAPSHOT`), `build.rs`, `capabilities/main.json` (chỉ `allow-update-*`, không cấp `updater:default` cho webview), `tests/event_size.rs`, `gen-contracts`.
- **Settings và trạng thái cục bộ (SPEC-U09 Approved, SPEC-D01 Approved):**
  - `UpdateSettings` trong `settings.json` v2 (`updates`, `x-owner: SPEC-D03`) dùng `snake_case` (`auto_check`, `channel`, `skipped_versions`) khớp `settings.schema.json`.
  - Tách trạng thái máy cục bộ (`install_uuid`, `last_run_version`, `rolled_back_from`, `whats_new_notes`) sang `AppPaths::data_local/updates/state.json` (cùng `pending/` và `previous/` ngoài allowlist dọn cache khi gỡ của D01) để `settings_get` không bao giờ lộ `install_uuid` sang webview và `settings_reset` không xóa trạng thái cập nhật/rollback.
  - Cô lập mạng trong `crates/literaw-app/src/net/update.rs` lắng nghe `SettingsStore::subscribe` (tôn trọng `privacy.air_gapped` và `updates.auto_check`). Tách phụ thuộc `max_major` khỏi SPEC-D04 (đang Draft) qua trait `LicenseMajorLimit` (mặc định `None` khi chưa kích hoạt).
- **Tiến trình con, CI và đồ thị pipeline (SPEC-D01/P02/P13 Approved):**
  - Đổi tên tiến trình con ở REQ-D03-13 từ `literaw-decoder` sang `--thumb-decoder` và `--crash-monitor` khớp `crates/literaw-app/src/main.rs` và REQ-D01-13.
  - Đồng bộ `contracts/ci/updater-steps.yml` với `SPEC-D01` và `.github/workflows/release.yml`: artefact `installer-build`, `actions/checkout@v7`, `actions/download-artifact@v8`, `ubuntu-24.04`, thứ tự Authenticode → `.sig` → `latest.json` → `SHA256SUMS.txt`, giữ nguyên job `models` hiện hữu.
  - SPEC-D03 không sửa đường dẫn `params.schema.json` (SPEC-P02) hay ID node đồ thị; chỉ gọi flush `SidecarWriter` và dựa vào chế độ read-only của SPEC-P13 khi sidecar có phiên bản cao hơn.
- **i18n, hướng dẫn và ngân sách UI (SPEC-F05/U09 Approved):**
  - Đổi `update.release_notes.unsigned_warning` (không hợp lệ theo `locale.schema.json`) sang `common.update.unsigned_warning` (cần đồng bộ sang SPEC-D02 khi D02 duyệt), bổ sung `common.settings.section.updates` cho `SettingsRegistry` (`order: 90`).
  - Sửa anchor sổ tay từ tệp không tồn tại `11-cai-dat` sang `12-cau-hoi-thuong-gap#{cap-nhat,kenh-beta,quay-lai-phien-ban}` (vi/en cùng tên tệp và anchor theo DEC-102).
  - Bắt buộc nạp lười (`import()`) cho mục Settings và các dialog cập nhật để giữ ngân sách entry JS ≤ 250 KB gzip.
- **Phạm vi hoãn và `tasks.md`:**
  - Đánh dấu hoãn sau v1: delta update, component pack, tự động tải nền installer cũ sau cài web.
  - Bỏ mọi ước lượng thời gian triển khai; cập nhật toàn bộ `Depends` sang ID task thực có, bổ sung `effort` và mục `Test trước` cho tất cả 14 task, giữ trạng thái `Todo`.

## 3. Rủi ro và cổng còn mở trước phát hành

- **Pháp lý (BLK-011):** cần xác nhận văn bản của Legal cho header `X-Install-Bucket` theo Luật 91/2025/QH15 trước Beta/GA (đã có đường dự phòng ngừng gửi header mà không phá giao thức).
- **Vận hành & liên spec:** tên miền/publisher (BLK-003), ký Authenticode và đồng bộ key `common.update.unsigned_warning` (SPEC-D02 / BLK-004), triển khai Worker/R2/KV (SPEC-D05), nối `LicenseMajorLimit` (SPEC-D04), spike `tauri-plugin-updater` 2.x (T-D03-01) và sinh/sao lưu khoá minisign production (T-D03-14).
- Đợt đồng bộ sau cập nhật `specs/README.md`, `06_CONSISTENCY_DECISIONS.md` và tài liệu cũ (`FR-189`, `03_AUTO_UPDATE.md`, `02_PACKAGING_WINDOWS.md`).
