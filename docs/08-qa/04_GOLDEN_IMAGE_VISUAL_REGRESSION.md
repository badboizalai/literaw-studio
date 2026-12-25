# 04 — Golden Image & Visual Regression — LiteRAW Studio

- **Mục đích:** Thiết kế bộ ảnh tham chiếu, metric, ngưỡng, quy trình duyệt/cập nhật và CI cho kiểm thử hồi quy thị giác.
- **Phạm vi:** Output pipeline (CPU reference + GPU), preset trend, retouch, export; không gồm screenshot UI (xem `05` và a11y/i18n).
- **Chủ sở hữu:** Imaging/Color Scientist (duyệt), QA (vận hành)
- **Trạng thái:** Draft
- **Liên kết:** `01_TEST_STRATEGY.md`, `03_INTEGRATION_TEST_PLAN.md`, `07_TEST_DATA_MANAGEMENT.md`

---

## 1. Mục tiêu & nguyên tắc
1. Bất kỳ thay đổi nào làm đổi pixel đầu ra phải **hiển thị** (fail CI) và **được duyệt có chủ đích** bởi Imaging Scientist.
2. Tách 3 loại tham chiếu: (a) **Reference CPU** (chuẩn, f32), (b) **Golden GPU theo adapter-class**, (c) **Golden preset/trend** (thẩm mỹ).
3. Dùng metric cảm thụ (ΔE2000, SSIM), không so byte-by-byte (trừ test determinism).
4. Ảnh golden là **PNG 16-bit sRGB** (hoặc TIFF 16-bit) kèm metadata JSON (hash input, version pipeline, params).

## 2. Thiết kế bộ ảnh tham chiếu (Reference Image Set)

Tổng mục tiêu ~120 ảnh nguồn, mỗi ảnh có 1–N "kịch bản chỉnh" (edit recipe) → ~600 golden output.

| Nhóm | Số ảnh | Nội dung | Mục đích |
|---|---|---|---|
| G1 Synthetic | 12 | Gradient ramp 16-bit, ColorChecker 24 (số hóa), grid HSL sweep, hue wheel, chart độ phân giải/aliasing (siemens star, zone plate), black/white clip, NaN stress | Kiểm toán học, demosaic, curve, HSL |
| G2 Camera RAW đại diện | 30 | 6 hãng/định dạng (RAF X-Trans, RAF Bayer/GFX, ARW, CR3, NEF, DNG) × cảnh: ánh sáng ban ngày, trong nhà, ISO cao, ngược sáng | Demosaic + color matrix mỗi camera |
| G3 Chân dung Á | 30 | Tông da Fitzpatrick II–V / Monk 3–7 (VN, CN, JP, KR), nam/nữ/trẻ em/lớn tuổi, ngoài trời, studio, ảnh viện, kỷ yếu, ảnh cưới | Retouch, mask da, preset, tone kem |
| G4 Phong cảnh/Đường phố/Du lịch | 20 | Hà Nội/Sài Gòn/Hội An/Đà Lạt, bầu trời, hoàng hôn, neon đêm, xanh lá nhiệt đới | HSL, dehaze, LUT |
| G5 Cực đoan | 15 | Cháy sáng, đen sâu, ISO 25600, ánh đèn sân khấu đỏ/LED bão hòa (kiểm gamut clip), ảnh 61/100MP | Robustness |
| G6 Non-RAW | 8 | JPEG, TIFF 16-bit ProPhoto, PNG, HEIC, WebP có ICC khác nhau | Color management |
| G7 LUT/Preset chuẩn | 5 | Ảnh trung tính để kiểm LUT .cube và preset import `.xmp` | Preset |

Ảnh nhỏ: 2–4MP downsample cho test nhanh (PR); full-res cho nightly (tập con 25 ảnh).

### 2.1 Edit recipe (kịch bản)
Mỗi recipe lưu dưới dạng sidecar `.literaw.json` + file `recipes.yaml`:

| Recipe | Mô tả |
|---|---|
| R00_neutral | Chỉ demosaic + as-shot WB + sRGB (kiểm decode/demosaic) |
| R01_basic_sweep | Từng slider Basic ở −100/+100 |
| R02_curve_hsl | Curve S + HSL 8 band đặc trưng |
| R03_grading | Color Grading 3-way |
| R04_lut_33 | LUT .cube 33³ |
| R05_preset_<tên> | Mỗi preset trong trend pack (Tone kem, Hàn trong trẻo, Nhật film nhạt, Cinematic teal-orange nhẹ, Wedding sáng…) ở Amount 50/100/150 |
| R06_mask_local | Mask brush/linear/radial/luminance |
| R07_skin_smooth | Mịn da mức 20/50/80 với mask da |
| R08_retouch_v1 | Làm sáng mắt, trắng răng, đều màu da, quầng thâm (v1) |
| R09_sharpen_nr | Sharpen + NR cổ điển |
| R10_export_sizes | Export 2048px/long edge, 100%, sRGB/P3 |

## 3. Metric & cách tính

| Metric | Định nghĩa | Dùng cho |
|---|---|---|
| **ΔE2000 mean** | Trung bình CIEDE2000 từng pixel (Lab D50 từ sRGB) | Sai lệch màu tổng |
| **ΔE2000 p95 / p99** | Phân vị 95/99 | Bắt vùng cục bộ sai |
| **ΔE2000 max** | Tối đa (cảnh báo, không gate trừ synthetic) | Lỗi điểm |
| **SSIM** (11x11 Gaussian, kênh L) | Cấu trúc | Retouch, sharpen, NR, tile seam |
| **MS-SSIM** | Đa tỉ lệ (tùy chọn) | Ảnh lớn |
| **Histogram distance** | EMD (Earth Mover) / χ² trên histogram L, a, b (256 bin) | Phát hiện lệch tone toàn cục dù pixel mean ổn |
| **Clipped-pixel delta** | Chênh % pixel clip 0/255 | Phát hiện mất highlight |
| **Chroma/hue shift ở vùng da** | ΔH, ΔC trung bình trong mask da | Bảo vệ tông da (đặc biệt quan trọng) |
| **% pixel ΔE > 2.3 (JND)** | Tỷ lệ pixel vượt ngưỡng nhìn thấy | Điểm tổng hợp |
| **Perceptual hash (dHash)** | Nhận diện ảnh bị thay hoàn toàn | Sanity |

Công cụ: crate nội bộ `lr-testkit::compare` (+ Python `scikit-image` chỉ dùng để cross-check hằng quý). Kết quả metric xuất JSON, snapshot bằng `insta` (cho phép `redactions` ở trường thời gian).

## 4. Ngưỡng dung sai theo module

So với golden đã duyệt (cùng adapter-class). Gate = fail CI nếu vượt.

| Module | ΔE2000 mean | ΔE2000 p95 | SSIM | Ghi chú |
|---|---|---|---|---|
| Decode + demosaic Bayer | <= 0.05 | <= 0.2 | >= 0.999 | Thuật toán xác định |
| Demosaic X-Trans | <= 0.10 | <= 0.4 | >= 0.998 | Cạnh nhạy hơn |
| WB / Exposure / Basic | <= 0.05 | <= 0.15 | >= 0.999 | |
| Curve / HSL / Grading | <= 0.08 | <= 0.25 | >= 0.998 | |
| LUT .cube | <= 0.05 | <= 0.15 | >= 0.999 | |
| Mask local adjust | <= 0.10 | <= 0.30 | >= 0.997 | Feather cạnh |
| Clarity/Texture/Dehaze | <= 0.15 | <= 0.5 | >= 0.995 | |
| Sharpen / NR cổ điển | <= 0.10 | <= 0.3 | >= 0.995 | |
| Skin smooth / retouch | <= 0.20 | <= 0.6 | >= 0.99 | Phụ thuộc mask AI; mask golden cố định (cache) |
| Preset trend (đủ chuỗi) | <= 0.15 | <= 0.5 | >= 0.995 | Gồm tone kem… |
| Export (resize/ICC) | <= 0.10 | <= 0.3 | >= 0.998 | |
| Output mask AI | IoU >= golden − 0.01 | — | — | Xem `03` AI |
| Chroma/hue vùng da (mọi preset) | ΔH <= 1.0°, ΔC <= 1.5 | — | — | Chặn "da cam/xám" ngoài ý muốn |

Ngoài ra **parity CPU vs GPU** dùng ngưỡng `03` (PIPE-001…011), nới theo adapter-class:

| Adapter-class (đổi tên theo Q-P03-09; Tier NFR-025 dùng cho hiệu năng) | Hệ số nới ngưỡng | Ví dụ |
|---|---|---|
| AC-dgpu: GPU rời NVIDIA/AMD hiện đại | ×1.0 | RTX 3060/4070 |
| AC-igpu: iGPU Intel/AMD | ×1.5 | Iris Xe, Radeon 680M |
| AC-legacy: GPU cũ (GTX 1650) | ×1.25 | |
| AC-sw: Software (WARP/llvmpipe) | ×2.0 | CI |

Mỗi adapter-class có thư mục golden riêng khi sai khác vượt ngưỡng parity không thể thu hẹp (do f16/FMA khác nhau); ưu tiên giảm bằng thiết kế shader (f32 tại điểm nhạy).

## 5. Phân tầng so sánh
1. **Fast (PR):** 40 ảnh 2MP × recipe cốt lõi, adapter AC-sw (WARP) → ~6 phút.
2. **Nightly:** toàn bộ 120 ảnh × recipes, adapter AC-sw + AC-dgpu (self-hosted).
3. **Release/RC:** full-res 25 ảnh × recipes × mọi adapter-class Tier-1; thêm xem mắt người (visual review sheet).
4. Mỗi lần so sánh sinh **báo cáo HTML**: lưới [Golden | Actual | Diff heatmap ΔE | Metric], sắp theo mức vi phạm, có zoom 100% và toggle A/B.

## 6. Quy trình phê duyệt & cập nhật golden

1. Dev chạy `cargo xtask golden --update <recipe/ảnh>` trên nhánh, **không** commit trực tiếp ảnh vào main.
2. Tool tạo **Golden Change Request (GCR)** trong PR: bảng metric cũ→mới, diff heatmap, lý do (template: `GCR-xxx: lý do, module, ảnh bị ảnh hưởng, kỳ vọng đúng/sai`).
3. Phân loại thay đổi:
   - **Bug fix** (pixel trở về đúng): cần QA xác nhận + test hồi quy.
   - **Cải tiến có chủ đích** (đổi thuật toán, đổi look preset): cần Imaging Scientist (và Trend Curator nếu preset) ký duyệt; ghi vào changelog hình ảnh.
   - **Khác biệt do driver/adapter**: cập nhật golden của adapter-class đó, không động tới reference CPU.
4. Reviewer: tối thiểu 1 Imaging Scientist + 1 dev khác; thay đổi > 20 ảnh golden cần 2 người ký.
5. Thay đổi reference CPU (oracle) = sự kiện lớn, cần ADR hoặc ghi chú trong changelog, bump `golden_version`.
6. CI bảo vệ: PR có thay đổi `testdata/golden/**` mà không có nhãn `golden-approved` + chữ ký CODEOWNERS → fail.
7. Mỗi release gắn tag `golden-vX.Y.Z` để tái lập.

## 7. Lưu trữ với Git-LFS

- Repo `literaw` (mã) chứa `testdata/golden/manifest.json` (đường dẫn, SHA-256, kích thước, metadata). Ảnh nằm ở **Git-LFS** (hoặc submodule repo riêng `literaw-testdata` để tránh phình repo chính).
- `.gitattributes`:
```
testdata/golden/**/*.png  filter=lfs diff=lfs merge=lfs -text
testdata/golden/**/*.tif  filter=lfs diff=lfs merge=lfs -text
testdata/raw/**           filter=lfs diff=lfs merge=lfs -text
```
- Ngân sách: golden PNG nén ~2–6MB (2MP), ~40–120MB (full-res). Tổng ước tính: ~6GB golden + ~10GB RAW. GitHub LFS quota hạn chế → dùng **Cloudflare R2/S3** làm LFS backend (lfs-test-server/`git-lfs-s3`) hoặc DVC; xem `07`.
- CI cache: `actions/cache` theo hash `manifest.json`; chỉ `git lfs pull --include` phần cần cho job (fast tier).
- Dọn dẹp: golden của version cũ > 2 release được archive sang cold storage, giữ manifest.
- Bảo mật/privacy: ảnh người thật chỉ commit khi có model release (xem `07`); ảnh nhạy cảm để repo private + quyền truy cập hạn chế.

## 8. CI job

```yaml
# .github/workflows/golden.yml (rút gọn)
name: golden
on:
  pull_request:
    paths: ['crates/lr-pipeline/**','crates/lr-gpu/**','shaders/**','presets/**','testdata/golden/**']
  schedule: [{ cron: '0 18 * * *' }]   # nightly 01:00 ICT
jobs:
  golden-fast:
    runs-on: windows-latest        # WARP adapter (class AC-sw)
    steps:
      - uses: actions/checkout@v4
        with: { lfs: false }
      - run: git lfs pull --include="testdata/golden/fast/**,testdata/raw/fast/**"
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2
      - run: cargo xtask golden --tier fast --adapter warp --report out/report
      - uses: actions/upload-artifact@v4
        if: always()
        with: { name: golden-report, path: out/report }
  golden-gpu:
    if: github.event_name == 'schedule'
    runs-on: [self-hosted, windows, gpu]   # RTX/iGPU runners (matrix theo nhãn)
    strategy: { matrix: { gpu: [rtx3060, rtx4070, gtx1650, intel-xe, amd-igpu] } }
    steps:
      - run: cargo xtask golden --tier nightly --adapter ${{ matrix.gpu }} --report out/report
```

- Kết quả: comment tóm tắt lên PR (số ảnh fail, top 5 ΔE), artifact HTML, badge trạng thái.
- Fail-on: bất kỳ metric vượt ngưỡng ở module; warn-on: >70% ngưỡng (drift sớm).
- **Drift tracking:** lưu metric theo thời gian (JSON → dashboard) để thấy trôi chậm dưới ngưỡng.

## 9. Đánh giá thẩm mỹ (không thể tự động hóa)
Golden đo "không đổi", không đo "đẹp". Bổ sung:
- **Visual Review Sheet** mỗi release cho trend pack: Trend Curator + 2 photographer xếp hạng 1–5 (Tone kem, da tự nhiên, không bệt, không ám cam/xám) trên bộ G3; mục tiêu điểm TB >= 4.0; ghi vào `05` UAT.
- **Red-flag checklist da:** da bệt mất texture, viền halo quanh mask, răng quá trắng xanh, mắt "đèn pin", mất tông da khi Amount 150–200.

## 10. Test cho chính harness
- TC-GOLD-001: so sánh ảnh với chính nó → ΔE=0, SSIM=1.
- TC-GOLD-002: ảnh dịch 1px → SSIM giảm, bị bắt.
- TC-GOLD-003: tăng exposure 0.1EV → bị bắt ở Basic nhưng không bắt ở ngưỡng preset nếu < tolerance (ghi nhận độ nhạy).
- TC-GOLD-004: kiểm công thức ΔE2000 so bảng Sharma (xem `02`).
- TC-GOLD-005: report HTML tạo đủ cho 600 ảnh < 3 phút.

## 11. Danh mục golden TC SPEC-P04 (CHG-012)
- TC-GOLD-COLOR-001: SYN-CC, MT-0; luther ΔE00 max ≤ 0.5; non-luther ΔE00 mean ≤ 3.0.
- TC-GOLD-COLOR-002: CC-RAW, profile `vn_neutral`, MT-0, theo từng body/illuminant: ΔE00 mean ≤ 3.0, max ≤ 6.0; `camera_matrix` chỉ báo cáo (mục tiêu mean ≤ 4.0, max ≤ 9.0). Chạy `report_only` tới khi có CC-RAW + `vn_neutral` v1.
- TC-GOLD-COLOR-003: DCP-SYN so với `dcp-ref` (MT-1): ΔE00 max ≤ 0.1; DCP hỏng → lỗi có kiểm soát.
- TC-GOLD-COLOR-004: ICC-SET + G1-RAMP: analytic vs ICC LUT, ICC LUT vs moxcms trực tiếp, moxcms vs lcms2; ΔE00 max ≤ 0.5, mean ≤ 0.1; độ lệch in-gamut do knee ≤ 0.3; lệch hue OOG ≤ 1.0°.
- TC-GOLD-COLOR-005: G6 params mặc định, xuất cùng không gian so với nguồn: ΔE00 max in-gamut ≤ 0.5; lệch hue da ProPhoto→sRGB ≤ 1.0°.
- TC-GOLD-COLOR-006: G2 recipe R00_neutral, R10_export_sizes: basic ΔE00 mean ≤ 0.05, p95 ≤ 0.15, SSIM ≥ 0.999; export ICC ΔE00 mean ≤ 0.10, p95 ≤ 0.3, SSIM ≥ 0.998.

## 12. Danh mục golden TC SPEC-P05 (CHG-013)
Nguồn: `specs/features/SPEC-P05-wb-exposure-tone-presence/contracts/golden-manifest.json`.
- TC-GOLD-TONE-001: SYN-WB, auto WB: góc median ≤ 3°, max ≤ 8°, lệch da ≤ 2°; deterministic.
- TC-GOLD-TONE-002: SYN-HL, `hl_reconstruct` clip/opposed: chroma Oklab vùng clip ≤ 0.01, không viền magenta, hue median ≤ 10°.
- TC-GOLD-TONE-003: SYN-EDGE, R22_tone, `guided` và `llf`, L0 & L2: halo MT-1 ≤ ΔL* 3 (REQ-P05-15).
- TC-GOLD-TONE-004: G2, R23_presence, MT-1: ΔE00 mean ≤ 0.15, p95 ≤ 0.5, SSIM ≥ 0.995; tỉ lệ năng lượng texture trên da (+100) ≤ 0.55; giá trị âm không đổi.
- TC-GOLD-TONE-005: SYN-SKIN, R24_vibsat: sat −100 ⇒ chroma ≤ 1e-6, |ΔL| ≤ 1e-4; vib +50 tăng chroma da ≤ 8 %; sat +50 = 50 %; hue shift ≤ 1°; skin dC ≤ 1.5.
- TC-GOLD-TONE-006: G2+G6, recipe R20_wb, R21_exposure, R22_tone, R25_basic_mix: basic ΔE00 mean ≤ 0.05, p95 ≤ 0.15, SSIM ≥ 0.999; da dH ≤ 1°, dC ≤ 1.5; tổng hợp của TC-GOLD-001…003.

## 13. Danh mục golden TC SPEC-P06 (CHG-0064)
Nguồn: `testdata/golden/curve/manifest.json`.
- `TC-GOLD-CRV-001`: bộ preset fade VN trên G1 — ramp xám đầu ra N09 không giảm, điểm đen khớp `L(0)` (AC-P06-05, REQ-P06-06/-08).
- `TC-GOLD-CRV-002`: curve kênh B nâng đen `(0; 0,10)` — pixel xám `q = 0,05` ngả lam Oklab `h ∈ [230°, 290°]`, `C ≥ 0,02` (AC-P06-07, REQ-P06-09).
- `TC-GOLD-CRV-003`: bộ R30_curve (11 đường cong) trên G1/G2 — hồi quy Curve ΔE00 mean ≤ 0,08, p95 ≤ 0,25, SSIM ≥ 0,998; GPU vs CPU mean ≤ 0,1, p95 ≤ 0,5, max ≤ 1,0; preview bit-identical export cùng level (AC-P06-11, REQ-P06-13/-14).
