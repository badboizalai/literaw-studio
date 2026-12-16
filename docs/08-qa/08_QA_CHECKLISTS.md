# 08 — Checklist QA — LiteRAW Studio

- **Mục đích:** Bộ checklist dùng lặp lại: release, i18n, installer, regression và mẫu báo lỗi.
- **Phạm vi:** Mọi bản build RC/GA và hotfix.
- **Chủ sở hữu:** QA/Release Engineer
- **Trạng thái:** Draft
- **Liên kết:** `01_TEST_STRATEGY.md` … `07_TEST_DATA_MANAGEMENT.md`

Cách dùng: sao chép mục tương ứng vào issue "Release vX.Y.Z checklist"; mỗi dòng ghi người thực hiện + ngày + link bằng chứng. `[ ]` chưa, `[x]` đạt, `[N/A]` + lý do.

---

## 1. Release Checklist (RC → GA)

### 1.1 Chất lượng mã & CI
- [ ] CI main xanh (unit, integration, contract, lint, `clippy -D warnings`, `rustfmt`, `svelte-check`, `tsc`)
- [ ] Coverage đạt mục tiêu crate (xem `01` mục 5), không giảm > 0.5%
- [ ] `cargo audit`, `cargo deny` (license + advisory) sạch; `npm audit --omit=dev` không high/critical
- [ ] Fuzz: không crash mới trong 7 ngày gần nhất; corpus đã commit
- [ ] Không còn `TODO(release)`, `dbg!`, `unwrap()` ngoài test ở đường dẫn nóng (clippy lint)
- [ ] Phiên bản (SemVer) bump đồng bộ: `Cargo.toml`, `tauri.conf.json`, `package.json`, installer, About
- [ ] Changelog (VI + EN) hoàn chỉnh, ghi rõ thay đổi hình ảnh (golden)

### 1.2 Kiểm thử
- [ ] Toàn bộ TC mức H (unit/int/E2E) pass; M >= 95%; failures còn lại có chấp thuận bằng văn bản
- [ ] Golden: 100% pass hoặc GCR được duyệt (Imaging Scientist ký)
- [ ] CPU↔GPU parity pass trên tất cả adapter-class Tier-1
- [ ] GPU matrix: GTX 1650, RTX 3060, RTX 4070, iGPU Intel, iGPU AMD, WARP — smoke pass
- [ ] AI: IoU/NME đạt, bias audit đạt, fallback CPU pass
- [ ] Perf: PERF-01..15 đạt trên máy Tier-1; không hồi quy > 10%; soak 4h pass
- [ ] E2E TC-E2E-001..023 pass (video/trace đính kèm)
- [ ] A11y: axe 0 serious/critical (vi + en); duyệt bàn phím OK; kiểm NVDA luồng chính
- [ ] Exploratory: >= 3 phiên charter trong sprint cuối, không S1/S2 mới
- [ ] Beta exit đạt (SUS >= 75/70 min, NPS >= +30/+20 min, crash-free >= 99%)
- [ ] Non-destructive: hash RAW gốc không đổi (TC-INT-IO-003)

### 1.3 Bảo mật & pháp lý
- [ ] Binary & installer đã **ký số (code signing)**; chữ ký hợp lệ, timestamp có
- [ ] Quét VirusTotal / Windows Defender SmartScreen kiểm tra (không cảnh báo hoặc ghi chú reputation)
- [ ] Manifest update ký Ed25519; khóa riêng được bảo vệ; test từ chối chữ ký sai pass
- [ ] Telemetry/crash: mặc định tắt; không thu PII/đường dẫn; chính sách riêng tư khớp hành vi
- [ ] License bên thứ ba (LibRaw LGPL/CDDL, lensfun, ONNX Runtime, model AI, font, icon) đã liệt kê trong `THIRD_PARTY_NOTICES`; điều khoản LGPL (cho phép thay DLL LibRaw) được tuân thủ
- [ ] Model AI: license thương mại cho phép, checksum trong manifest
- [ ] Không có mã/asset AGPL (RapidRAW) bị sao chép
- [ ] EULA, Privacy Policy VI/EN có trong installer và app

### 1.4 Tài liệu & nội dung
- [ ] Sổ hướng dẫn VI/EN khớp bản build (ảnh chụp màn hình cập nhật)
- [ ] Tooltip 100% tool, VI/EN (TC-UNIT-TIP-001 xanh)
- [ ] Release notes, trang tải, hướng dẫn cài, FAQ, yêu cầu hệ thống (Win10 22H2+/Win11, RAM/GPU tối thiểu)
- [ ] Trend pack/preset: duyệt thẩm mỹ bởi Trend Curator; tên preset VI/EN

### 1.5 Phát hành
- [ ] Build GA từ **GitHub Actions windows-latest** (không từ cross-compile); artifact + SHA-256 + SBOM đính kèm
- [ ] Tag git `vX.Y.Z`, `golden-vX.Y.Z`, `testdata-vN`
- [ ] Update server (staging → production) phản chiếu đúng; rollout staged 10% → 50% → 100%
- [ ] Rollback plan sẵn sàng (giữ bản trước, thu hồi manifest)
- [ ] Kênh hỗ trợ + báo lỗi sẵn sàng, on-call 72h đầu
- [ ] Sign-off: QA ☐ PM ☐ Tech Lead ☐ Imaging Scientist ☐ Legal ☐

## 2. i18n / L10n Checklist

### 2.1 Tự động
- [ ] `vi.json` ⇔ `en.json`: cùng bộ key, cùng biến nội suy (TC-UNIT-I18N-001..003)
- [ ] Không còn chuỗi hard-code trong component (ESLint rule `no-literal-string` / `svelte/no-raw-text`)
- [ ] Không key mồ côi hoặc thiếu (script `xtask i18n-check`)
- [ ] Pseudo-locale (`xx-LONG`: +40% độ dài, ký tự có dấu) không vỡ layout (screenshot diff)
- [ ] Mọi chuỗi vi ở dạng Unicode NFC
- [ ] Thông báo lỗi từ core có key i18n (mã lỗi ↔ key)
- [ ] Chuỗi trong installer NSIS (vi/en) và shortcut, uninstaller

### 2.2 Thủ công (người bản ngữ)
- [ ] Văn phong tiếng Việt tự nhiên, nhất quán (xưng hô trung tính; không dịch máy cứng)
- [ ] Thuật ngữ thống nhất theo bảng Glossary: ví dụ Exposure = Độ phơi sáng, Contrast = Độ tương phản, Highlights = Vùng sáng, Shadows = Vùng tối, Whites = Điểm trắng, Blacks = Điểm đen, Clarity = Độ rõ nét, Dehaze = Khử mù, Vibrance = Độ rực rỡ, Saturation = Độ bão hòa, Tone curve = Đường cong tông, HSL = Màu sắc (HSL), Skin smoothing = Làm mịn da
- [ ] Giữ nguyên thuật ngữ không nên dịch (RAW, ISO, LUT, XMP, EXIF, DNG) đúng quy ước
- [ ] Tiếng Anh đúng chính tả/ngữ pháp, nhất quán với thuật ngữ ngành
- [ ] Tên preset: có tên VI và EN (hoặc giữ nguyên tên thương hiệu), không gây hiểu nhầm
- [ ] Tooltip: tiêu đề + mô tả + mẹo; độ dài hợp lý; có phím tắt; đúng cả 2 ngôn ngữ
- [ ] Sổ hướng dẫn: ảnh minh họa đúng ngôn ngữ UI

### 2.3 UI/Hành vi
- [ ] Chuyển vi↔en tức thì, không restart, giữ trạng thái chỉnh sửa (TC-E2E-002)
- [ ] Mặc định vi trong lần chạy đầu (kể cả HĐH tiếng Anh? — theo brief: mặc định vi; ghi nhận quyết định)
- [ ] Định dạng số/ngày/đơn vị theo locale (dấu thập phân, kích thước tệp: MB/GB)
- [ ] Không cắt chữ/tràn: nút, tab, tooltip, dialog, tiêu đề cột, menu bối cảnh (kiểm ở DPI 100–200%)
- [ ] Font hỗ trợ dấu tiếng Việt đầy đủ (kể cả dấu kép ở chữ hoa: Ệ, Ữ, Ắ…), kiểm render trong canvas/overlay & export watermark
- [ ] Sắp xếp/tìm kiếm tên tiếng Việt có dấu & không dấu đúng
- [ ] Phím tắt hiển thị đúng bàn phím (Ctrl) và không xung đột IME Việt (Telex/VNI/Unikey: gõ dấu trong ô tìm kiếm/đổi tên/watermark không kích hoạt phím tắt ngoài ý muốn)
- [ ] Kiến trúc: thêm `zh.json` thử nghiệm hoạt động mà không đổi code (TC-UNIT-I18N-010)

## 3. Installer Checklist (NSIS)

### 3.1 Cài mới
- [ ] Windows 10 22H2, Windows 11 23H2, Windows 11 24H2 (VM sạch)
- [ ] Người dùng thường (không admin) — per-user install; và có admin — per-machine (nếu hỗ trợ)
- [ ] Phát hiện WebView2: có sẵn → bỏ qua; thiếu → bootstrapper/offline installer chạy được cả khi offline (kiểm Win10 chưa có WebView2)
- [ ] Phụ thuộc runtime (VC++ redist nếu cần, DirectML.dll, onnxruntime.dll) được đóng gói đúng
- [ ] Đường dẫn cài có dấu tiếng Việt/khoảng trắng; ổ khác C:
- [ ] Giao diện installer có VI/EN (theo ngôn ngữ HĐH, chọn được)
- [ ] Shortcut Desktop/Start Menu; icon; thông tin công ty/phiên bản trong Properties
- [ ] Liên kết file `.RAF .ARW .CR3 .NEF .DNG` **tùy chọn** (không chiếm mặc định nếu không chọn); mở bằng "Open with" đúng
- [ ] Dung lượng cài đặt khớp spec; installer < 120MB
- [ ] Ký số hợp lệ; SmartScreen kết quả ghi nhận
- [ ] Cài silent (`/S`) cho triển khai studio; mã thoát đúng
- [ ] Khởi chạy lần đầu: onboarding hiển thị, ngôn ngữ vi

### 3.2 Nâng cấp
- [ ] Từ N-1 và từ bản cách 2 phiên bản lên N: giữ cài đặt, preset, cache, license, sidecar
- [ ] Migrate dữ liệu (sidecar schema, SQLite) thành công; có backup trước migrate
- [ ] Nâng cấp khi app đang chạy: phát hiện, hướng dẫn đóng/hoãn
- [ ] Nâng cấp thất bại giữa chừng (kill, mất điện giả lập) → rollback/sửa chữa được
- [ ] Auto-update end-to-end với staging server (TC-E2E-015)
- [ ] Hạ cấp bị chặn hoặc xử lý có cảnh báo

### 3.3 Gỡ cài
- [ ] Gỡ qua Settings → Apps; xóa binary, shortcut, registry khóa của app, file association
- [ ] Hỏi giữ/xóa dữ liệu người dùng (preset, cache, sidecar không bị xóa — sidecar nằm cạnh ảnh, **không bao giờ xóa**)
- [ ] Không để dịch vụ/tiến trình nền; không để file tạm lớn
- [ ] Cài lại sau khi gỡ: hoạt động bình thường

### 3.4 Môi trường đặc biệt
- [ ] Tài khoản người dùng có dấu tiếng Việt trong tên (`C:\Users\Nguyễn Văn`)
- [ ] Windows ngôn ngữ vi-VN, en-US; định dạng vùng khác
- [ ] Antivirus phổ biến VN (Windows Defender, Kaspersky, BKAV, Avast): không chặn/ cô lập
- [ ] Máy offline hoàn toàn: cài + dùng được; license offline
- [ ] High DPI, đa màn hình
- [ ] Ổ cài là HDD chậm (thời gian khởi động chấp nhận)

## 4. Regression Checklist (smoke + sanity, chạy mỗi RC/hotfix, ~45 phút thủ công)

| # | Hạng mục | Kết quả |
|---|---|---|
| 1 | Khởi động, RAM idle < 400MB | ☐ |
| 2 | Mở thư mục, thumbnail hiển thị, sao/cờ | ☐ |
| 3 | Mở RAF/ARW/CR3/NEF/DNG, preview < 1.5s | ☐ |
| 4 | Basic: WB, Exposure, Contrast, HL/Sh/W/B, Texture/Clarity/Dehaze, Vibrance/Saturation (kéo, double-click reset, undo/redo) | ☐ |
| 5 | Curve, HSL 8 kênh, Color Grading, LUT .cube | ☐ |
| 6 | Mask: brush, linear, radial, luminance/color range; AI subject/sky/person (nếu đã có) | ☐ |
| 7 | Retouch: heal/clone, mịn da (mask da), các công cụ v1 hiện có | ☐ |
| 8 | Crop/straighten, lens correction, grain, vignette | ☐ |
| 9 | Preset: áp "Tone kem", Amount 0/100/200, import .xmp, lưu preset mới | ☐ |
| 10 | Before/after, zoom 100%, phím tắt | ☐ |
| 11 | Copy/paste/sync settings, batch 20 ảnh | ☐ |
| 12 | Export JPEG/TIFF (sRGB/P3, kích thước, metadata, watermark nếu có) | ☐ |
| 13 | Sidecar `.literaw.json` được ghi/đọc; RAW gốc không đổi | ☐ |
| 14 | Chuyển ngôn ngữ vi↔en live; tooltip hiển thị cả hai | ☐ |
| 15 | Sổ hướng dẫn mở (F1), tìm kiếm, offline | ☐ |
| 16 | Crash recovery (kill & mở lại) | ☐ |
| 17 | Chế độ CPU (không GPU) hoạt động | ☐ |
| 18 | Cập nhật tự động (staging) / tắt auto-update | ☐ |
| 19 | Cài đặt: telemetry mặc định tắt, xóa cache | ☐ |
| 20 | Đường dẫn Unicode, thư mục chỉ-đọc báo lỗi thân thiện | ☐ |
| 21 | Đóng app sạch (không tiến trình mồ côi, kể cả msedgewebview2) | ☐ |
| 22 | Hồi quy bug đã sửa gần đây (danh sách `REG-xxx`) | ☐ |

Hotfix: chạy tối thiểu mục 1, 3, 12, 13, 16, 22 + test hồi quy của lỗi vừa sửa.

## 5. Mẫu báo lỗi (Bug Report Template)

```markdown
**Tiêu đề:** [Module] Mô tả ngắn gọn lỗi (vd: [Mask AI] Mask da bị lệch khi ảnh xoay 90°)

**ID liên quan:** TC-xxx / FR-xxx / RISK-xxx (nếu có)

**Môi trường**
- Phiên bản LiteRAW Studio: x.y.z (build #abcdef) | Kênh: stable / beta / nightly
- Windows: 10 22H2 / 11 23H2 / 11 24H2 (build ...)
- CPU / RAM: 
- GPU / Driver / Backend (DX12/Vulkan/CPU): 
- Ngôn ngữ UI: vi / en | DPI scale: 
- Máy ảnh & định dạng ảnh (vd: Fuji X-T5 RAF): 

**Mức độ (Severity):** S1 / S2 / S3 / S4   **Ưu tiên đề xuất:** P0 / P1 / P2 / P3
**Tần suất:** Luôn luôn / Thường xuyên (>50%) / Thỉnh thoảng / Một lần

**Các bước tái hiện**
1. 
2. 
3. 

**Kết quả thực tế**

**Kết quả mong đợi**

**Bằng chứng**
- Ảnh/Video màn hình:
- Log (Menu Trợ giúp → "Xuất gói chẩn đoán" — đã scrub đường dẫn): 
- Crash dump / Sentry ID: 
- Tệp RAW/sidecar mẫu (nếu có thể chia sẻ; lưu ý quyền riêng tư): 

**Phạm vi ảnh hưởng:** (mọi ảnh / chỉ một camera / chỉ GPU X / chỉ ngôn ngữ en…)
**Workaround:** 
**Hồi quy?** Có (bản nào còn đúng: ___) / Không / Không rõ
**Ghi chú thêm:** 

--- Dành cho QA/Dev ---
Nguyên nhân gốc: | Sửa ở build: | Test hồi quy: REG-xxx | Verified bởi: 
```

Nhãn GitHub gợi ý: `bug`, `sev:S1..S4`, `prio:P0..P3`, `area:{raw,pipeline,gpu,ai,ui,i18n,installer,perf,docs}`, `gpu:{nvidia,amd,intel}`, `fmt:{raf,arw,cr3,nef,dng}`, `regression`, `needs-repro`, `beta`.

## 6. Quy tắc đóng lỗi
- S1/S2: bắt buộc có test tự động tái hiện; QA xác minh trên build chứa fix; kiểm tra thêm các cấu hình bị ảnh hưởng (GPU/camera).
- Lỗi i18n: xác minh cả vi và en.
- Lỗi golden/pixel: đính kèm diff heatmap trước/sau.
- Lỗi hiệu năng: đính kèm số liệu trước/sau trên máy gốc.
