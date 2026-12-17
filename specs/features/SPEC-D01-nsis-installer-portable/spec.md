---
id: SPEC-D01
title: NSIS installer vi/en, liên kết tệp RAW, WebView2, bản portable zip
status: Draft            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.2
owner: QA/Release Engineer (R) · Tech Lead (A) · Opus spec-writer (soạn nháp)
refs:
  fr: [FR-004]
  us: [US-003]
  nfr: [NFR-021, NFR-022, NFR-027, NFR-028, NFR-046]
  adr: [ADR-009, ADR-011, ADR-013]
  risk: [RISK-010]
  blk: [BLK-003]
  imp: [IMP-FND-003, IMP-PKG-001, IMP-PKG-002, IMP-PKG-005, IMP-PKG-006]
---
# SPEC-D01 — NSIS installer vi/en, liên kết tệp, WebView2, bản portable

> Hiến chương Điều 1.1 (offline), 2.1–2.2 (không phá hủy: gỡ cài không đụng ảnh/sidecar), 5.1 (chuỗi installer qua key i18n), 8.2–8.4 (LibRaw DLL + notices). Thiết kế nguồn: `docs/09-devops/02_PACKAGING_WINDOWS.md`, `01_CI_CD.md` §4, ADR-009 (NSIS trên `windows-latest`), ADR-011 + DEC-051 (DLL LibRaw kèm `libz.dll`, `jpeg62.dll` — phát hiện F01-W1), ADR-013 (ORT 1.24.4 nạp `load-dynamic`). Quyết định mới của spec này: DEC-125, DEC-126, DEC-132, DEC-133, DEC-134 (xem §9 và `06_CONSISTENCY_DECISIONS.md` khi được gộp).

## 1. Bối cảnh & mục tiêu
Beta (S9) cần một tệp cài đặt mà photographer tải về, bấm đúp và dùng được ngay trên Windows 10/11 — **không cần quyền admin**, giao diện cài tiếng Việt, mở RAW bằng "Open with" từ Explorer, gỡ sạch mà **không bao giờ xoá ảnh hay sidecar**. Spike F01 cho thấy thiếu một DLL phụ (libz/jpeg62) làm app **thoát im lặng** — vì vậy installer phải được kiểm bằng manifest tệp + smoke test chạy thật trên máy sạch, không chỉ "build ra `.exe`". Studio không có Internet cần bản offline (WebView2 kèm sẵn) và người dùng USB cần bản **portable** không ghi registry. Spec này dựng artefact chưa ký; ký số thuộc SPEC-D02, cập nhật thuộc SPEC-D03.

## 2. Phạm vi
- Trong phạm vi:
  - Cấu hình bundle Tauri v2 NSIS (`tauri.conf.json` + override `tauri.release.conf.json`, `tauri.offline.conf.json`), template/hook NSIS `installer/hooks.nsh`.
  - Chế độ cài per-user (mặc định) / per-machine (tuỳ chọn, UAC) — DEC-126; nâng cấp tại chỗ; chặn hạ cấp im lặng.
  - Ngôn ngữ installer vi/en; chuỗi NSIS sinh từ `locales/{vi,en}.json` nhóm `installer.*` (Hiến chương 5.1).
  - Bộ tệp runtime bắt buộc (manifest): exe, `libraw.dll`, `libz.dll`, `jpeg62.dll`, CRT MSVC app-local, ORT/DirectML, dữ liệu lensfun, preset, `models.lock.json`, `licenses/`.
  - WebView2: `downloadBootstrapper` (bản chuẩn) và `offlineInstaller` (bản offline).
  - "Mở bằng LiteRAW" cho RAW + DNG (không chiếm mặc định, không `.xmp`) — DEC-133; xử lý đối số dòng lệnh + một phiên bản (single instance).
  - Gỡ cài: xoá binary/registry; hỏi xoá cache/model/log; giữ license; **không bao giờ** đụng ảnh, sidecar, preset người dùng — DEC-132.
  - Bản portable zip (`portable.flag`, dữ liệu ở `.\data\`, không registry, WebView2 user-data trong `.\data\`).
  - Cổng CI: kiểm manifest tệp + phụ thuộc DLL, smoke test cài im lặng rồi chạy decode thật, ngân sách dung lượng (DEC-125), `SHA256SUMS.txt`.
  - Ma trận kiểm thử installer (tự động trên CI + VM thủ công) — `contracts/installer-test-matrix.md`.
- **Ngoài phạm vi (Out of scope):**
  - Ký Authenticode, timestamp, kiểm chữ ký (SPEC-D02); `.sig` minisign, `latest.json`, updater (SPEC-D03).
  - Nội dung THIRD_PARTY_NOTICES/SBOM (SPEC-D07) — D01 chỉ bảo đảm thư mục `licenses/` được đóng gói và CI fail nếu thiếu tệp notices.
  - License/trial/kích hoạt (SPEC-D04); Terraform/R2/trang tải (SPEC-D05).
  - MSI/WiX, MSIX/Store, winget, ARM64 (roadmap, ADR-009).
  - Gói model AI kèm installer (model tải lười — SPEC-M02); bản offline chỉ kèm WebView2.
  - Cài trên Windows Server/Windows 10 < 22H2 (không hỗ trợ — NFR-022).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-D01-01 | Event | WHEN workflow `release.yml` (tag `v*`) hoặc `win-nsis-smoke.yml` chạy trên `windows-latest`, hệ thống SHALL sinh `LiteRAW-Studio_<semver>_x64-setup.exe` (NSIS, `x86_64-pc-windows-msvc`, toolchain theo `rust-toolchain.toml`) với phiên bản lấy từ `[workspace.package] version` và đồng bộ vào `tauri.conf.json`/`package.json`; lệch phiên bản SHALL làm fail job. | ADR-009, 02_PACKAGING §9 |
| REQ-D01-02 | Ubiquitous | Installer SHALL mặc định cài **per-user** vào `%LOCALAPPDATA%\Programs\LiteRAW Studio` không cần quyền admin, và SHALL cho chọn per-machine (`%ProgramFiles%\LiteRAW Studio`, hỏi UAC) trên trang chọn chế độ (DEC-126). | NFR-028, DEC-126 |
| REQ-D01-03 | Ubiquitous | Installer SHALL hiển thị bộ chọn ngôn ngữ Tiếng Việt/English, chọn sẵn Tiếng Việt, và mọi chuỗi tuỳ biến (hook, hộp thoại gỡ, liên kết tệp) SHALL lấy từ key `installer.*` trong `locales/{vi,en}.json` qua tệp `installer/lang/{vi,en}.nsh` sinh tự động; CI SHALL fail nếu tệp sinh lệch nguồn. | Constitution 5.1, DEC-103 |
| REQ-D01-04 | Ubiquitous | Payload installer và bản portable SHALL chứa đúng tập tệp trong `contracts/bundle-manifest.json`: tối thiểu `literaw-studio.exe`, `libraw.dll`, `libz.dll`, `jpeg62.dll` (cạnh exe — ADR-011, DEC-051), CRT MSVC app-local `vcruntime140.dll`, `vcruntime140_1.dll`, `msvcp140.dll` (DEC-134), `ort/onnxruntime.dll`, `ort/DirectML.dll` (ADR-013), `lensfun/`, `presets/`, `models.lock.json`, `licenses/THIRD_PARTY_NOTICES.txt`, `licenses/LibRaw/` (LGPL/CDDL + đề nghị nguồn). | ADR-011, DEC-051, Constitution 8.2, 8.4 |
| REQ-D01-05 | Event | WHEN installer được build, bước `check-bundle` SHALL giải nén payload (7-Zip) và fail nếu: thiếu/thừa tệp so với manifest, sha256 tệp khác artefact build, hoặc `dumpbin /dependents` của exe/DLL trỏ tới DLL không thuộc manifest và không thuộc danh sách DLL hệ thống được phép. | F01-W1, IMP-PKG-002 |
| REQ-D01-06 | Event | WHEN CI cài installer im lặng (`/S`) trên runner sạch, CI SHALL chạy `literaw-studio.exe --smoke-test <tệp RAW mẫu>` từ thư mục cài; tiến trình SHALL decode được RAW qua LibRaw, tạo được phiên ORT CPU, ghi JSON kết quả và thoát mã 0 trong ≤ 60 s; mọi mã khác 0 hoặc thoát im lặng SHALL làm fail job. | F01-W1, ADR-013 |
| REQ-D01-07 | Event | WHEN installer chuẩn chạy trên máy chưa có WebView2 Runtime, installer SHALL tải và chạy Evergreen bootstrapper im lặng trước khi chép tệp ứng dụng. | 02_PACKAGING §1 |
| REQ-D01-08 | Unwanted | IF bootstrapper WebView2 thất bại (offline, proxy chặn, mã lỗi khác 0) THEN installer SHALL dừng trước khi ghi `$INSTDIR`, hiển thị thông báo vi/en kèm tên bản offline và mã lỗi, và thoát với mã khác 0 (không để lại cài đặt dở). | NFR-028, NFR-046 |
| REQ-D01-09 | Optional | WHERE build bản offline (`tauri.offline.conf.json`), hệ thống SHALL sinh `LiteRAW-Studio_<semver>_x64-offline-setup.exe` kèm WebView2 `offlineInstaller`, cài được trên máy không có mạng và không có WebView2. | IMP-PKG-005, NFR-046 |
| REQ-D01-10 | Event | WHEN người dùng đồng ý "Thêm 'Mở bằng LiteRAW' cho tệp RAW" (hỏi 1 lần khi cài mới, mặc định Có; cài im lặng = Có trừ khi có `/NOASSOC`), installer SHALL đăng ký ProgID `LiteRAW.Raw`, mục `OpenWithProgids` và menu chuột phải cho `.raf .arw .cr2 .cr3 .nef .nrw .rw2 .orf .dng` trong `SHCTX` (HKCU khi per-user, HKLM khi per-machine), lưu lựa chọn vào `Software\LiteRAW\Installer\FileAssoc`, và SHALL NOT ghi giá trị mặc định `.ext` hay `UserChoice`, SHALL NOT đăng ký `.xmp` (DEC-133). | FR-004, US-003, DEC-133 |
| REQ-D01-11 | Event | WHEN `literaw-studio.exe` được gọi với một hay nhiều đường dẫn tệp (Explorer, "Open with", dòng lệnh), app SHALL mở ảnh đầu tiên ở Develop (các tệp còn lại vào Library tạm); WHEN đã có một phiên bản đang chạy, lần gọi mới SHALL chuyển đường dẫn cho phiên bản đó qua event `app://open-files` rồi thoát (single instance). | FR-004, US-003 |
| REQ-D01-12 | Event | WHEN gỡ cài đặt, uninstaller SHALL xoá `$INSTDIR`, shortcut, khoá Add/Remove Programs, ProgID/OpenWithProgids/menu chuột phải của app; SHALL hỏi (vi/en, mặc định Không) có xoá `%LOCALAPPDATA%\LiteRAW\{cache,models,logs,crash}` không (và, nếu tồn tại, hỏi riêng, mặc định Không, có xoá kho cục bộ không phải cache `%LOCALAPPDATA%\LiteRAW\{queue,faces}` — CHG-008/CHG-009; các kho này không thuộc "cache"); SHALL giữ `%APPDATA%\LiteRAW\license.lic`, `settings.json`, `settings.v1.bak` và `settings.json.corrupt-*`; SHALL NOT xoá ảnh, `*.literaw.json` hay preset người dùng ở bất kỳ đâu (DEC-132). Gỡ im lặng (`/S`) SHALL giữ toàn bộ dữ liệu người dùng. | NFR-028, Constitution 2.1–2.2, DEC-132 |
| REQ-D01-13 | Unwanted | IF `literaw-studio.exe` (hoặc tiến trình con `--crash-monitor`/`literaw-decoder`) đang chạy khi cài, nâng cấp hay gỡ THEN installer SHALL báo (vi/en) và chờ người dùng đóng app (chế độ tương tác) hoặc kết thúc có kiểm soát sau khi app đã tự đóng (chế độ passive do SPEC-D03 gọi); SHALL NOT ghi đè tệp đang khoá. | NFR-028, SPEC-F06 |
| REQ-D01-14 | Event | WHEN cài phiên bản N đè lên N-1 hoặc N-2 cùng chế độ cài, installer SHALL nâng cấp tại chỗ và giữ nguyên settings, preset người dùng, cache, model, license, lựa chọn liên kết tệp; IF phiên bản cài mới thấp hơn bản đang có THEN installer SHALL cảnh báo và chỉ tiếp tục khi người dùng xác nhận (tương tác) hoặc thoát mã 2 (im lặng/passive), trừ khi có cờ `/ROLLBACK` do app truyền khi rollback (SPEC-D03, DEC-129). | 08_QA_CHECKLISTS §3.2 |
| REQ-D01-15 | Ubiquitous | Hệ thống SHALL phát hành `LiteRAW-Studio_<semver>_x64-portable.zip` chứa cùng tập tệp runtime (REQ-D01-04) + tệp rỗng `portable.flag` + `README-portable.txt` (vi/en), kèm dòng sha256 trong `SHA256SUMS.txt`. | 02_PACKAGING §5 |
| REQ-D01-16 | State | WHILE `portable.flag` tồn tại cạnh exe, app SHALL ghi mọi dữ liệu (settings, cache, log, crash, model, license, thư mục dữ liệu WebView2) vào `.\data\` cạnh exe, SHALL NOT ghi registry hay `%APPDATA%`/`%LOCALAPPDATA%`, SHALL NOT đăng ký liên kết tệp, và updater SHALL chỉ thông báo, không tự cài. | 02_PACKAGING §5, SPEC-D03 |
| REQ-D01-17 | Unwanted | IF khi khởi động (bản cài hoặc portable) không tìm thấy WebView2 Runtime THEN app SHALL hiển thị hộp thoại Win32 gốc song ngữ (vi trước, en sau) nêu cách cài WebView2/bản offline và thoát mã 3, không panic, không ghi minidump. | NFR-022, Constitution 12.1 |
| REQ-D01-18 | Ubiquitous | Installer, uninstaller, bản portable và app SHALL hoạt động khi đường dẫn cài/giải nén chứa tiếng Việt có dấu, khoảng trắng, nằm ở ổ khác `C:`, và khi tên tài khoản Windows có dấu. | NFR-027 |
| REQ-D01-19 | Ubiquitous | Installer chuẩn SHALL ≤ 70 MB (mục tiêu) và CI SHALL fail khi > 80 MB; bản portable ≤ 85 MB; dung lượng sau cài ≤ 200 MB; bản offline ≤ 230 MB (DEC-125). | NFR-021, DEC-125 |
| REQ-D01-20 | Ubiquitous | Installer SHALL ghi metadata Add/Remove Programs (`DisplayName`, `DisplayVersion`, `Publisher`, `URLInfoAbout`, `EstimatedSize`), version resource của exe `MAJOR.MINOR.PATCH.BUILD`, shortcut Start Menu (`LiteRAW Studio`) và shortcut Desktop tuỳ chọn; tên publisher/URL đọc từ cấu hình chung (chờ BLK-003). | 02_PACKAGING §2, §9 |
| REQ-D01-21 | Event | WHEN installer chạy với `/S` (im lặng), `/P` (passive) hoặc `/D=<path>`, installer SHALL chạy không cần tương tác và trả mã thoát theo bảng `contracts/installer-cli.md` (0 thành công, 1 huỷ/lỗi chung, 2 bị chặn hạ cấp, 3 WebView2 lỗi, 4 thiếu quyền). | 08_QA_CHECKLISTS §3.1 |
| REQ-D01-22 | Event | WHEN một tag RC (`v*-rc.N` hoặc `v*-beta.N`) được build, Release Engineer SHALL chạy ma trận `contracts/installer-test-matrix.md` (hàng tự động trên CI + hàng VM sạch Win10 22H2, Win11 23H2, Win11 24H2) và phát hành SHALL bị chặn nếu còn hàng P0 thất bại. | IMP-PKG-006, NFR-022, DEC-134 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-D01-01** (REQ-D01-01, REQ-D01-20) — Given tag `v0.9.0-beta.1` và workspace version `0.9.0-beta.1`, When `release.yml` chạy, Then có `LiteRAW-Studio_0.9.0-beta.1_x64-setup.exe`, Properties hiển thị file version `0.9.0.<run>` và publisher; Given `tauri.conf.json` ghi version khác, Then job fail với thông báo lệch phiên bản.
  - Kiểm chứng: TC-INT-PKG-001
- **AC-D01-02** (REQ-D01-02, REQ-D01-14) — Given VM Win11 24H2 tài khoản Standard User, When cài bằng installer chuẩn, Then không xuất hiện UAC, app cài ở `%LOCALAPPDATA%\Programs\LiteRAW Studio` và chạy được; Given bản N-1 đã cài và có preset/settings/license mẫu, When cài N, Then các dữ liệu đó còn nguyên (so sha256) và app báo phiên bản N; Given N đã cài, When chạy installer N-1 im lặng, Then thoát mã 2 và N không đổi.
  - Kiểm chứng: TC-E2E-PKG-001, TC-E2E-PKG-004
- **AC-D01-03** (REQ-D01-03) — Given `locales/vi.json` có key `installer.assoc.prompt`, When chạy `pnpm installer:lang && git diff --exit-code installer/lang`, Then không diff; Given xoá một key `installer.*` khỏi `en.json`, Then `pnpm i18n:check` fail; When chọn English trong installer, Then mọi trang/hộp thoại tuỳ biến hiện tiếng Anh.
  - Kiểm chứng: TC-UNIT-PKG-001, TC-E2E-PKG-002
- **AC-D01-04** (REQ-D01-04, REQ-D01-05) — Given build mà bước copy bỏ sót `jpeg62.dll`, When `check-bundle` chạy, Then job fail và chỉ ra `jpeg62.dll` (thiếu so với manifest) và `libraw.dll → jpeg62.dll` (phụ thuộc chưa giải); Given build đúng, Then `check-bundle` pass và in bảng tệp + sha256.
  - Kiểm chứng: TC-INT-PKG-002
- **AC-D01-05** (REQ-D01-06) — Given runner `windows-latest` chưa có LiteRAW, When cài `/S` rồi chạy `--smoke-test fixtures/raw/smoke.dng`, Then mã thoát 0 trong ≤ 60 s và JSON có `libraw.ok=true`, `ort.cpu.ok=true`, `dims` đúng; Given xoá `libz.dll` khỏi thư mục cài, Then bước fail (mã khác 0), không "xanh im lặng".
  - Kiểm chứng: TC-INT-PKG-003
- **AC-D01-06** (REQ-D01-07, REQ-D01-08, REQ-D01-09) — Given VM Win10 22H2 đã gỡ WebView2 và có mạng, When cài bản chuẩn, Then WebView2 được cài và app mở; Given cùng VM nhưng ngắt mạng, Then installer báo lỗi vi/en nêu bản offline, thoát mã 3, `$INSTDIR` không tồn tại; When cài bản offline trên VM offline, Then cài và mở app thành công.
  - Kiểm chứng: TC-E2E-PKG-003
- **AC-D01-07** (REQ-D01-10, REQ-D01-11) — Given cài per-user và trả lời Có, When chuột phải `Chị Lan.ARW` → Open with, Then "LiteRAW Studio" có trong danh sách và trình mở mặc định của `.ARW` không đổi (kiểm `UserChoice`/giá trị mặc định trước/sau giống nhau); `.xmp` không có mục LiteRAW; When chọn LiteRAW, Then ảnh mở ở Develop ≤ 2 s (Tier B); Given app đang mở, When double-click tệp RAW thứ hai, Then không có cửa sổ thứ hai và ảnh mở trong cửa sổ hiện có.
  - Kiểm chứng: TC-E2E-PKG-005, TC-UNIT-PKG-002
- **AC-D01-08** (REQ-D01-10) — Given cài im lặng với `/NOASSOC`, Then không có khoá ProgID/OpenWithProgids của LiteRAW; Given lần cài đầu trả lời Không, When nâng cấp lên N+1 (passive), Then không hỏi lại và vẫn không đăng ký.
  - Kiểm chứng: TC-E2E-PKG-005
- **AC-D01-09** (REQ-D01-12) — Given thư mục ảnh có `a.ARW` + `a.ARW.literaw.json`, preset người dùng, license và cache 500 MB, When gỡ và trả lời Có xoá dữ liệu, Then cache/models/logs bị xoá, còn `license.lic`, `settings.json`, ảnh, sidecar, preset nguyên vẹn (sha256), không còn khoá registry nào của app trong `SHCTX\Software\Classes` và Uninstall; When gỡ `/S`, Then mọi dữ liệu người dùng giữ nguyên.
  - Kiểm chứng: TC-E2E-PKG-006
- **AC-D01-10** (REQ-D01-13, REQ-D01-21) — Given app đang chạy với một job export, When chạy installer tương tác, Then installer báo app đang chạy và không ghi tệp cho tới khi app đóng; When chạy `/S /D=D:\Ứng dụng\LiteRAW`, Then cài vào đúng đường dẫn và trả mã 0; bảng mã thoát kiểm theo `contracts/installer-cli.md`.
  - Kiểm chứng: TC-E2E-PKG-007
- **AC-D01-11** (REQ-D01-15, REQ-D01-16) — Given giải nén portable vào `E:\Portable LiteRAW\` trên VM sạch, When chạy app, mở 1 RAW, đổi ngôn ngữ, đóng app, Then `.\data\` chứa settings/cache/log/WebView2 data, ảnh chụp registry (HKCU/HKLM) trước/sau không khác ở khoá nào ngoài khoá do Windows tự ghi (MRU/Explorer), không có `%LOCALAPPDATA%\LiteRAW` hay thư mục WebView2 theo identifier; When có bản mới trên mock update server, Then app chỉ hiện thông báo kèm link tải.
  - Kiểm chứng: TC-E2E-PKG-008, TC-UNIT-PKG-003
- **AC-D01-12** (REQ-D01-17) — Given VM không có WebView2, When chạy bản portable, Then xuất hiện MessageBox song ngữ, tiến trình thoát mã 3 và thư mục `crash/` trống.
  - Kiểm chứng: TC-E2E-PKG-003
- **AC-D01-13** (REQ-D01-18) — Given tài khoản `Nguyễn Văn` và thư mục cài `D:\Phần mềm\LiteRAW Studio`, When cài, chạy smoke test, mở ảnh từ `D:\Ảnh cưới\Chị Lan.ARW`, gỡ, Then mọi bước thành công.
  - Kiểm chứng: TC-E2E-PKG-009
- **AC-D01-14** (REQ-D01-19) — Given artefact build, When chạy `scripts/check-size.ps1`, Then in kích thước từng artefact + dung lượng sau cài; installer chuẩn > 80 MB hoặc portable > 85 MB hoặc offline > 230 MB → job fail; báo cáo ghi xu hướng so với tag trước.
  - Kiểm chứng: TC-PERF-PKG-001
- **AC-D01-15** (REQ-D01-22) — Given RC đã build, When QA chạy ma trận, Then `verification.md` có bảng kết quả từng hàng (OS × chế độ × biến thể) kèm link bằng chứng, và quy trình phát hành (`01_RELEASE_PROCESS` bước 6) chỉ tiếp tục khi 0 hàng P0 thất bại.
  - Kiểm chứng: TC-E2E-PKG-010

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Installer chuẩn (nén lzma, chưa gồm model) | ≤ 70 MB mục tiêu; gate CI > 80 MB fail (DEC-125) | `scripts/check-size.ps1` | TC-PERF-PKG-001 |
| Portable zip | ≤ 85 MB | như trên | TC-PERF-PKG-001 |
| Bản offline (kèm WebView2) | ≤ 230 MB | như trên | TC-PERF-PKG-001 |
| Dung lượng sau cài | ≤ 200 MB | `EstimatedSize` + đo thư mục | TC-PERF-PKG-001 |
| Thời gian cài per-user (SSD, đã có WebView2) | ≤ 30 s | đồng hồ CI/VM | TC-E2E-PKG-001 |
| Smoke test sau cài | ≤ 60 s, mã 0 | CI | TC-INT-PKG-003 |
| Mở RAW từ Explorer (Tier B) | ≤ 2 s tới Develop (FR-004) | VM + đồng hồ | TC-E2E-PKG-005 |
| Thời gian job build+bundle (ấm) | ≤ 25 phút | Actions | TC-INT-PKG-001 |
| Độ chính xác màu | Không áp dụng | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- Key i18n mới (vi trước, en cùng PR): `installer.lang.title`, `installer.assoc.prompt`, `installer.assoc.context_menu`, `installer.uninstall.remove_data_prompt`, `installer.uninstall.kept_note`, `installer.webview2.failed`, `installer.webview2.missing_runtime`, `installer.running_app`, `installer.downgrade_warning`, `installer.desktop_shortcut`, `installer.portable.readme`. Không có control lá trong app ⇒ không thêm tooltip (Điều 6.1 không áp dụng cho trang NSIS).
- `installer.webview2.missing_runtime` dùng cho MessageBox Win32 của app (REQ-D01-17) — chuỗi nhúng lúc build từ locale (không có runtime i18n trước khi có WebView).
- Văn phong: luôn nêu "Ảnh và tệp .literaw.json của bạn sẽ được giữ nguyên" ở hộp thoại gỡ.
- Sổ hướng dẫn: `01-bat-dau#cai-dat`, `01-bat-dau#ban-portable`, `12-cau-hoi-thuong-gap#webview2`, `12-cau-hoi-thuong-gap#smartscreen` (nội dung SmartScreen do D02 cung cấp) — Content Writer bổ sung heading.
- A11y: trang NSIS dùng control Win32 chuẩn (đọc được bằng Narrator); MessageBox không chỉ dùng màu/icon để truyền nghĩa.

## 7. Dữ liệu & hợp đồng
- `contracts/tauri.bundle.conf.json` — phần `bundle` + `windows.nsis` cho `tauri.conf.json` (release) và override offline.
- `contracts/installer-hooks.nsh` — hook NSIS: liên kết tệp không chiếm mặc định, gỡ cài hỏi dữ liệu, mã thoát.
- `contracts/bundle-manifest.json` + `contracts/bundle-manifest.schema.json` — tập tệp bắt buộc + DLL hệ thống được phép (đầu vào của `check-bundle`).
- `contracts/installer-cli.md` — tham số dòng lệnh installer/uninstaller, mã thoát, khoá registry.
- `contracts/portable-layout.md` — cấu trúc zip, quy tắc phân giải thư mục dữ liệu (`AppPaths`), hành vi portable.
- `contracts/installer-test-matrix.md` — ma trận kiểm thử.
- `contracts/ci/release-build.yml` — job build/bundle/check/smoke (nền cho SPEC-D02/D03 thêm bước).
- IPC/event (SPEC-F04): event `app://open-files {paths: string[]}`; trường `app_get_state().portable: bool`; cờ CLI `--smoke-test <file>` (chỉ đọc, không ghi settings).

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: SPEC-F00 (workflow, toolchain), SPEC-F01/ADR-011 (DLL LibRaw), SPEC-F03/ADR-013 (ORT `load-dynamic`), SPEC-F05 (i18n key + check), SPEC-F06 (đường dẫn dữ liệu, tiến trình `--crash-monitor`), SPEC-U01 (mở ảnh từ event), SPEC-D07 (notices). Tiêu thụ bởi: SPEC-D02 (ký artefact), SPEC-D03 (updater gọi installer passive).
- Rủi ro: Tauri NSIS `bundle.fileAssociations` ghi giá trị mặc định `.ext` → có thể chiếm trình mở mặc định — vì vậy **không dùng** trường đó, đăng ký bằng hook (DEC-133). Cú pháp hook/`StrTok` phải kiểm với phiên bản Tauri 2.x đã ghim (02_PACKAGING §3 ghi "cần xác minh").
- Rủi ro: runner `windows-latest` là Windows Server — không thay được VM Win10/11 cho hàng WebView2 vắng mặt/Standard User (ma trận tách tự động/thủ công).
- Rủi ro: CRT app-local — phải dùng tệp từ thư mục `redist` của đúng bộ MSVC đã build (Microsoft cho phép triển khai app-local); lệch phiên bản giữa LibRaw và exe gây lỗi nạp (kiểm bằng smoke test).
- Rủi ro: AV/SmartScreen chặn bản chưa ký (RISK-010) — giảm bằng D02; Beta trước khi có cert dùng hướng dẫn trong sổ tay.
- Crate mới ngoài BOM: `tauri-plugin-single-instance` (MIT/Apache) — chạy `cargo deny check` (Q-D01-03).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q-D01-01 — NFR-021 (≤ 150 MB), PERF-12/QA checklist (< 120 MB) và 02_PACKAGING §6 (≤ 70 MB, CI fail > 80 MB) lệch nhau. Spec theo **DEC-125**: mục tiêu ≤ 70 MB, gate 80 MB; sửa NFR-021, PERF-12, 08_QA_CHECKLISTS §3.1 khi duyệt. — Tech Lead + QA — S8
- [ ] Q-D01-02 — ADR-009 ghi `currentUser` (chỉ per-user) nhưng 02_PACKAGING dùng `installMode: both`. Spec theo **DEC-126** (per-user mặc định + per-machine tuỳ chọn); cần ghi chú ADR-009. Per-machine kéo theo cập nhật cần UAC (SPEC-D03). — Tech Lead — S8
- [ ] Q-D01-03 — Thêm `tauri-plugin-single-instance` (và `windows` feature `Win32_UI_WindowsAndMessaging` cho MessageBox) vào BOM §16. — Tech Lead — S8
- [ ] Q-D01-04 — `identifier` hiện là `app.literaw.studio` (repo) còn 02_PACKAGING ghi `vn.literaw.studio`; identifier quyết định thư mục dữ liệu WebView2 và không được đổi sau Beta. Chốt cùng tên thương mại (BLK-003). — PO + Tech Lead — trước S9
- [ ] Q-D01-05 — EULA/Privacy Policy vi/en (QA checklist §1) có hiển thị trong installer không? Tauri NSIS chỉ nhận 1 tệp `license` → cần bản song ngữ trong một tệp. Chờ Legal cung cấp văn bản. — Legal + PM — S8
- [ ] Q-D01-06 — IMP-PKG-001 nhắc liên kết `.xmp`; spec loại bỏ (DEC-133) vì `.xmp` là sidecar của Lightroom/Bridge. PO xác nhận. — PO — S8
- [ ] Q-D01-07 — IMP-PKG-006 liệt kê Win10 21H2; NFR-022 và 01_TEST_STRATEGY dùng 22H2. Spec theo NFR-022 (DEC-134); sửa IMP-PKG-006. — QA — S8
