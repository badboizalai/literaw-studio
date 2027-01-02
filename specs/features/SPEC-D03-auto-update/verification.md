---
id: VER-D03
spec: SPEC-D03
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-D03

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-D03-01 | REQ-D03-01, REQ-D03-05 | TC-INT-UPD-001, TC-UNIT-UPD-004 | Chưa chạy | |
| AC-D03-02 | REQ-D03-02 | TC-INT-UPD-007 | Chưa chạy | |
| AC-D03-03 | REQ-D03-03, REQ-D03-04, REQ-D03-20 | TC-UNIT-UPD-005, TC-UNIT-UPD-008 | Một phần | `cargo test -p literaw-app --test update_check`: TC-UNIT-UPD-005 đạt (URL/header không có định danh, χ² 10 000 id, `Settings` không chứa `install_uuid`). TC-UNIT-UPD-008 (Worker) chờ T-D03-04 |
| AC-D03-04 | REQ-D03-06, REQ-D03-07 | TC-INT-UPD-005, TC-UNIT-UPD-001 | Một phần | `cargo test -p literaw-app --test update_check`: TC-UNIT-UPD-001 đạt (hạ cấp, bỏ qua, rollback, `max_major`). TC-INT-UPD-005 và thông báo UI chờ task sau |
| AC-D03-05 | REQ-D03-08 | TC-INT-UPD-003 | Chưa chạy | |
| AC-D03-06 | REQ-D03-09, REQ-D03-10 | TC-INT-UPD-002, TC-UNIT-UPD-002, TC-UNIT-UPD-006 | Một phần | `cargo test -p literaw-app --test update_check`: TC-UNIT-UPD-006 đạt (chọn khoá current/next theo key id, khoá lạ bị từ chối; chưa nhúng khoá thật). TC-UNIT-UPD-002, TC-INT-UPD-002 chờ T-D03-07 |
| AC-D03-07 | REQ-D03-11 | TC-INT-UPD-004 | Chưa chạy | |
| AC-D03-08 | REQ-D03-12, REQ-D03-13 | TC-INT-UPD-011, TC-E2E-UPD-001 | Chưa chạy | |
| AC-D03-09 | REQ-D03-13, REQ-D03-14, REQ-D03-15 | TC-E2E-UPD-001, TC-E2E-UPD-002 | Chưa chạy | |
| AC-D03-10 | REQ-D03-16 | TC-UNIT-UPD-001, TC-INT-UPD-006 | Một phần | `cargo test -p literaw-app --test update_check`: TC-UNIT-UPD-001 đạt (kênh beta/stable). TC-INT-UPD-006 chờ task sau |
| AC-D03-11 | REQ-D03-17 | TC-E2E-UPD-003 | Chưa chạy | |
| AC-D03-12 | REQ-D03-18 | TC-INT-UPD-012 | Chưa chạy | |
| AC-D03-13 | REQ-D03-19, REQ-D03-22 | TC-UNIT-UPD-007, TC-INT-UPD-013 | Chưa chạy | |
| AC-D03-14 | REQ-D03-21, REQ-D03-23 | TC-INT-UPD-014 | Một phần (T-D03-05, WSL) | `node --test scripts/test/latest-json.test.mjs` → 7 đạt: schema, sinh `latest.json`, promote `--dry-run` offline, KV giả lập. Chưa chạy: `.sig` sau Authenticode, R2 staging, KV thật, gitleaks trên log release (T-D03-11). |
| AC-D03-15 | REQ-D03-24 | TC-INT-UPD-015 | Đạt (WSL) | `node tools/update-mock/check-coverage.mjs` → 25/25 kịch bản có test phía mock. `cargo test -p update-mock` → 5 đạt, gồm HTTP Range và cắt TCP 40% rồi nối lại. Chạy riêng `cargo test -p update-mock -- --ignored` với minisign 0.12 trên PATH → 1 đạt, xác minh khoá và chữ ký của fixture. |

**TC dùng lại từ `docs/08-qa`:** TC-UNIT-UPD-001…002, TC-INT-UPD-001…007, TC-INT-UPD-011. **TC mới đề xuất bổ sung:** TC-UNIT-UPD-004…008, TC-INT-UPD-012…015, TC-E2E-UPD-001…003 (TC-E2E-015 trong `05_E2E_UAT_PLAN` ánh xạ sang TC-E2E-UPD-001).

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Yêu cầu trước 30 s / chênh khởi động | 0 / ≤ 3 % | | Tier B | |
| Main thread khi kiểm tra | ≤ 2 ms | | CI | |
| RAM thêm khi tải | ≤ 16 MB | | CI | |
| Kill switch hiệu lực | ≤ 5 phút | | staging | |
| E2E N-1 → N | ≤ 3 phút | | CI | |
| Định danh trong request | 0 | | CI | |

## 3. Golden/Ảnh
- Không áp dụng. Ảnh chụp: thông báo cập nhật, dialog "Có gì mới", rollback (vi/en).

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en `common.update.*` (gồm `unsigned_warning`), `common.settings.section.updates`  - [ ] tooltip 4 control `common.settings.update_*`  - [ ] guide `12-cau-hoi-thuong-gap#cap-nhat`, `#kenh-beta`, `#quay-lai-phien-ban` (vi/en)  - [ ] `role="status"`, focus trap, Esc, lazy-load ≤ 250 KB gzip entry

## 5. Hiến chương
- [ ] Điều 1.2, 1.4, 2.3, 3.4, 5.1, 10, 12.3 đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Câu hỏi mở Q-D03-01…06 đã đóng và phê duyệt thiết kế qua CHG-0108 (Q-19 đã chốt tại Gate G0).
- Cổng pháp lý trước Beta/GA: xác nhận văn bản của Legal cho header `X-Install-Bucket` theo Luật 91/2025/QH15 (BLK-011; phương án dự phòng: ngừng gửi header, Worker mặc định bucket 99).
- Cổng vận hành trước phát hành công khai: tên miền/publisher (BLK-003), ký Authenticode (SPEC-D02 / BLK-004), hạ tầng Worker/R2/KV (SPEC-D05), khoá minisign production + biên bản khôi phục (T-D03-14).
- T-D03-11 phải cấp cho script: `LITERAW_DL_BASE_URL` (hoặc `--base-url`), `CF_ACCOUNT_ID`, `CF_KV_NAMESPACE_ID` (contract mới chỉ nêu `CF_API_TOKEN`); cần có `CHANGELOG.md` và `CHANGELOG.en.md` (chưa có trong repo). `promote-audit.jsonl` cần được lưu làm artefact; lịch sử cũng nằm trong trường `audit` của bản ghi KV.
- Câu hỏi mở: SPEC-D05 `contracts/resources.md` đặt cache immutable cho `/stable/v*/**`, `/beta/v*/**`, còn schema D03 và contract release dùng `/v<version>/`. Cần chốt trước T-D03-11.

### Spike plugin updater (T-D03-01)

Phiên bản khảo sát: `tauri = 2.13.1` (từ `Cargo.lock`) và `tauri-plugin-updater = 2.14.1` (bản ổn định 2.x, khai báo `tauri ^2.12`). Spike dùng crate thử riêng trong `target/`, không thêm dependency vào app. [API Rust 2.14.1](https://docs.rs/tauri-plugin-updater/2.14.1/tauri_plugin_updater/)

| Kịch bản ghi trước khi chạy | Điều kiện đạt | Kết quả |
|---|---|---|
| Runtime: dựng updater với endpoint HTTP loopback, `X-Install-Bucket: 7` và pubkey thử nghiệm ghi đè pubkey cấu hình; mock trả manifest và payload `test` ký bằng khoá thử nghiệm công khai trong bộ test upstream. | Mock nhận đúng GET và header; `download` trả đúng bytes; cùng chữ ký bị từ chối nếu đổi sang pubkey khác. | Đạt trên WSL. Mock nhận `GET /v1/beta/windows-x86_64/0.1.0` và `GET /installer.exe`, cả hai có header `X-Install-Bucket: 7`. Khoá đúng trả 4 byte `test`, khoá khác trả lỗi minisign. |
| Tách tải/cài: mock phục vụ payload, gọi riêng `download`, kiểm bytes trước khi quyết định có gọi `install(bytes)` hay không. | Tải xong chưa kích hoạt cài; API cho phép chuyển bytes vào bước cài riêng và từ chối nếu chữ ký sai. | Đạt trên WSL. `download` trả bytes cho caller. Gọi riêng `install` với bytes sửa một ký tự trả lỗi minisign trước khi đụng tệp đích. |
| NSIS passive: trên Windows, từ bản N gọi `install(bytes)` cho bản N+1 với `installMode: passive`; kiểm cả cờ tự sinh và khả năng truyền tham số bổ sung bằng `installer_args`. Ghi argv, tiến trình và phiên bản. | Installer nhận `/P /UPDATE`, bản N thoát, bản N+1 tự chạy một lần khi cài thành công. | Đạt một phần. Argv và việc bản N thoát đã đo trên Windows (installer giả, xem dưới). Bản N+1 tự chạy sau NSIS thật: chưa chạy, mới đối chiếu mã nguồn. |

Lệnh chạy mock: `cargo test --manifest-path target/updater-spike/Cargo.toml -j 4 --locked -- --nocapture` (crate thử tạm). Lần đầu dùng cấu hình mặc định, hai test đều đỏ (`GET /default` và `Minisign(UnexpectedKeyId)`). Sau khi nối `UpdaterBuilder::endpoints`, `header`, `pubkey` và kiểm biên dịch lời gọi `installer_args(["/P", "/UPDATE"])`, kết quả là `2 passed; 0 failed`. Hai test mock chỉ kiểm API plugin, bảng AC ở §1 vẫn chờ các bài kiểm tích hợp của SPEC-D03.

**Đo trên Windows.** Crate thử tạm (cùng phiên bản ghim, khoá minisign sinh lúc chạy) phục vụ chính exe của nó làm installer qua loopback, rồi gọi `download` và `install(bytes)` với `installMode: passive`, `installer_args(["/P", "/UPDATE"])`, tham số app `--app-arg hello`. Installer giả chỉ ghi argv rồi thoát mã 1, không cài gì. Kết quả: installer chưa chạy sau `download`; `on_before_exit` được gọi; `install` không trả về và bản N thoát mã 0; installer chạy từ `%TEMP%\test-2.0.0-updater-*\test-2.0.0-installer.exe` với argv `["/P", "/UPDATE", "/R", "/ARGS", "--app-arg", "hello", "/P", "/UPDATE"]`.

- **Tham số NSIS.** Chế độ passive tự thêm `/P`, nhánh NSIS tự thêm `/UPDATE`. Khi để mặc định khởi động lại, plugin nối `/R /ARGS <tham số app>`, rồi nối các tham số bổ sung từ `installer_args`. API nhận `installer_args(["/P", "/UPDATE"])` nhưng sẽ lặp hai cờ đã tự sinh. Chọn passive và chỉ dùng API này cho tham số bổ sung. [Chế độ cài](https://docs.rs/crate/tauri-plugin-updater/2.14.1/source/src/config.rs#41), [dựng tham số NSIS](https://docs.rs/crate/tauri-plugin-updater/2.14.1/source/src/updater.rs#1053)
- **Khởi động lại.** Template sau T-D01-07 đọc `/P` và `/UPDATE` trong `.onInit`. Khi cài thành công ở chế độ passive, `.onInstSuccess` đọc `/R` và gọi `RunAsUser` với `/ARGS`. Đã kiểm tĩnh đường dẫn này, argv đã đo trên Windows, lần mở bản mới còn chờ TC-E2E-UPD-001. [Template NSIS](../../../crates/literaw-app/installer/installer.nsi#L612)
- **Giới hạn đối với T-D03-08.** Trên Windows, `install(bytes)` trả lỗi nếu `ShellExecuteW` không khởi chạy được installer. Khi đã khởi chạy, plugin thoát app ngay và không đợi mã thoát installer. Đo trên Windows xác nhận: installer thoát mã 1 thì app vẫn đã thoát mã 0, nên T-D03-08 phải phát hiện cài thất bại ở lần mở sau. Còn chờ: preflight NSIS vẫn thấy tiến trình cũ (TC-E2E-UPD-002). [Nhánh Windows của plugin](https://docs.rs/crate/tauri-plugin-updater/2.14.1/source/src/updater.rs#1036), [preflight NSIS](../../../crates/literaw-app/installer/installer.nsi#L369)

### Spike plugin updater (T-D03-01)

Phiên bản khảo sát: `tauri = 2.13.1` (từ `Cargo.lock`) và `tauri-plugin-updater = 2.14.1` (bản ổn định 2.x, khai báo `tauri ^2.12`). Spike dùng crate thử riêng trong `target/`, không thêm dependency vào app. [API Rust 2.14.1](https://docs.rs/tauri-plugin-updater/2.14.1/tauri_plugin_updater/)

| Kịch bản ghi trước khi chạy | Điều kiện đạt | Kết quả |
|---|---|---|
| Runtime: dựng updater với endpoint HTTP loopback, `X-Install-Bucket: 7` và pubkey thử nghiệm ghi đè pubkey cấu hình; mock trả manifest và payload `test` ký bằng khoá thử nghiệm công khai trong bộ test upstream. | Mock nhận đúng GET và header; `download` trả đúng bytes; cùng chữ ký bị từ chối nếu đổi sang pubkey khác. | Đạt trên WSL. Mock nhận `GET /v1/beta/windows-x86_64/0.1.0` và `GET /installer.exe`, cả hai có header `X-Install-Bucket: 7`. Khoá đúng trả 4 byte `test`, khoá khác trả lỗi minisign. |
| Tách tải/cài: mock phục vụ payload, gọi riêng `download`, kiểm bytes trước khi quyết định có gọi `install(bytes)` hay không. | Tải xong chưa kích hoạt cài; API cho phép chuyển bytes vào bước cài riêng và từ chối nếu chữ ký sai. | Đạt trên WSL. `download` trả bytes cho caller. Gọi riêng `install` với bytes sửa một ký tự trả lỗi minisign trước khi đụng tệp đích. |
| NSIS passive: trên Windows, từ bản N gọi `install(bytes)` cho bản N+1 với `installMode: passive`; kiểm cả cờ tự sinh và khả năng truyền tham số bổ sung bằng `installer_args`. Ghi argv, tiến trình và phiên bản. | Installer nhận `/P /UPDATE`, bản N thoát, bản N+1 tự chạy một lần khi cài thành công. | Đạt một phần. Argv và việc bản N thoát đã đo trên Windows (installer giả, xem dưới). Bản N+1 tự chạy sau NSIS thật: chưa chạy, mới đối chiếu mã nguồn. |

Lệnh chạy mock: `cargo test --manifest-path target/updater-spike/Cargo.toml -j 4 --locked -- --nocapture` (crate thử tạm). Lần đầu dùng cấu hình mặc định, hai test đều đỏ (`GET /default` và `Minisign(UnexpectedKeyId)`). Sau khi nối `UpdaterBuilder::endpoints`, `header`, `pubkey` và kiểm biên dịch lời gọi `installer_args(["/P", "/UPDATE"])`, kết quả là `2 passed; 0 failed`. Hai test mock chỉ kiểm API plugin, bảng AC ở §1 vẫn chờ các bài kiểm tích hợp của SPEC-D03.

**Đo trên Windows.** Crate thử tạm (cùng phiên bản ghim, khoá minisign sinh lúc chạy) phục vụ chính exe của nó làm installer qua loopback, rồi gọi `download` và `install(bytes)` với `installMode: passive`, `installer_args(["/P", "/UPDATE"])`, tham số app `--app-arg hello`. Installer giả chỉ ghi argv rồi thoát mã 1, không cài gì. Kết quả: installer chưa chạy sau `download`; `on_before_exit` được gọi; `install` không trả về và bản N thoát mã 0; installer chạy từ `%TEMP%\test-2.0.0-updater-*\test-2.0.0-installer.exe` với argv `["/P", "/UPDATE", "/R", "/ARGS", "--app-arg", "hello", "/P", "/UPDATE"]`.

- **Tham số NSIS.** Chế độ passive tự thêm `/P`, nhánh NSIS tự thêm `/UPDATE`. Khi để mặc định khởi động lại, plugin nối `/R /ARGS <tham số app>`, rồi nối các tham số bổ sung từ `installer_args`. API nhận `installer_args(["/P", "/UPDATE"])` nhưng sẽ lặp hai cờ đã tự sinh. Chọn passive và chỉ dùng API này cho tham số bổ sung. [Chế độ cài](https://docs.rs/crate/tauri-plugin-updater/2.14.1/source/src/config.rs#41), [dựng tham số NSIS](https://docs.rs/crate/tauri-plugin-updater/2.14.1/source/src/updater.rs#1053)
- **Khởi động lại.** Template sau T-D01-07 đọc `/P` và `/UPDATE` trong `.onInit`. Khi cài thành công ở chế độ passive, `.onInstSuccess` đọc `/R` và gọi `RunAsUser` với `/ARGS`. Đã kiểm tĩnh đường dẫn này, argv đã đo trên Windows, lần mở bản mới còn chờ TC-E2E-UPD-001. [Template NSIS](../../../crates/literaw-app/installer/installer.nsi#L612)
- **Giới hạn đối với T-D03-08.** Trên Windows, `install(bytes)` trả lỗi nếu `ShellExecuteW` không khởi chạy được installer. Khi đã khởi chạy, plugin thoát app ngay và không đợi mã thoát installer. Đo trên Windows xác nhận: installer thoát mã 1 thì app vẫn đã thoát mã 0, nên T-D03-08 phải phát hiện cài thất bại ở lần mở sau. Còn chờ: preflight NSIS vẫn thấy tiến trình cũ (TC-E2E-UPD-002). [Nhánh Windows của plugin](https://docs.rs/crate/tauri-plugin-updater/2.14.1/source/src/updater.rs#1036), [preflight NSIS](../../../crates/literaw-app/installer/installer.nsi#L369)

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
