---
id: PLAN-L05
spec: SPEC-L05
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-L05 (Lens blur theo độ sâu)

> Spec ngoài 1.0 (v1.1, Should) — plan giữ Draft; triển khai sau khi M05, M01, L03 Approved và PO chốt Q-17 (đề xuất).

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Bản đồ độ sâu/mask chỉ trong bộ nhớ/cache; model (nếu có) chạy local |
| 2 Không phá hủy | ✔ | Section tham số `lens_blur.*`; nét brush `lrs1` |
| 3 Hiệu năng | ✔ | Preview CoC tỉ lệ, phân lớp K = 8; mask chạy nền, không chặn UI |
| 4 Chính xác | ✔ | Linear Rec.2020 f32, không kẹp highlight, CPU tham chiếu, golden SYN-DOF |
| 5–6 i18n/Tooltip | ✔ | `effects.lens_blur.*` 4 trường |
| 7 Thẩm mỹ | ✔ | Không đổi hình dạng người; tooltip trung thực "mô phỏng" |
| 8 License | ✔ (có điều kiện) | Mặc định không model mới; `ai_depth` chỉ sau LicenseGate (DEC-121 (đề xuất)); kernel thủ tục |
| 9 Clean-room | ✔ | Thấu kính mỏng, tích chập chuẩn hóa, pull-push, Porter–Duff từ tài liệu công khai |
| 10 Test-first | ✔ | Property CoC/kernel/năng lượng viết trước; golden SYN-DOF |
| 11 A11y | ✔ | Điểm nét bằng bàn phím, overlay có chú giải chữ |
| 12 Ổn định | ✔ | Hạ cấp khi model vắng; không chủ thể → vô hiệu có lý do |

## 2. Thiết kế
### 2.1 Vị trí
- `literaw-core::nodes::lens_blur` (N15B, cache high) — giữa N15 và N16 (DEC-122 (đề xuất)).
- `literaw-pipeline::depth::{layers, ai, edit, provider}` — trait `DepthProvider` (`layers` luôn có; `ai` khi gate cho phép).
- `literaw-gpu::kernels::lens_blur::{coc.wgsl, layer_conv.wgsl, composite.wgsl, pullpush.wgsl}`; CPU tham chiếu `literaw-pipeline::lens_blur::reference`.
- `src-tauri`: path `/lens_blur/*` trong `dev_set_params`; `lens_blur_depth_preview` (đề xuất). UI: `ui/src/lib/panels/effects/LensBlurGroup.svelte`, overlay độ sâu + con trỏ điểm nét trong viewer (U04).

```mermaid
flowchart LR
  A01[A01 analysis] --> A05[A05 M05 subject/person]
  A05 --> L[DepthProvider layers<br/>+ gradient M01 + brush]
  AI[model độ sâu qua LicenseGate<br/>tùy chọn, cache DEC-033] -.-> L
  L --> A04[A04 nâng mẫu + GeomMap]
  N15[N15 retouch] --> COC[CoC c(x) từ D, D_f]
  A04 --> COC
  COC --> LAY[K=8 lớp, tích chập chuẩn hóa<br/>kernel đĩa/đa giác]
  LAY --> PP[pull-push vùng hở]
  PP --> CMP[hợp lớp xa→gần 'over']
  CMP --> N16[N16 effects L03]
```

### 2.2 Luồng
- `amount` 0 → bỏ node. `amount` > 0 lần đầu: yêu cầu mask `subject` (M05, nền); tới khi có, N15B pass-through + trạng thái.
- Kéo slider: CoC + phân lớp ở độ phân giải preview (r tỉ lệ); thả: render preview đầy đủ chất lượng; export: tile + halo ⌈r_max⌉ + 2.
- Brush độ sâu: nét `lrs1` → raster R16 ở analysis (M01) → cập nhật `D` cục bộ (dirty rect).

### 2.3 Chi tiết
1. **Phân lớp:** biên lớp theo CoC (không theo D) để kernel trong lớp gần đồng nhất; lớp 0 = nét (c ≤ 0,5 px) không làm mờ.
2. **Tích chập chuẩn hóa:** mỗi lớp k: `C_k = K_rk * (α_k·I)`, `A_k = K_rk * α_k` với α_k = thuộc lớp k **hoặc xa hơn** (để nền phía sau "chảy" vào vùng hở, không lấy màu lớp gần hơn); màu lớp = C_k/A_k.
3. **Kernel lớn:** r > 16 px → làm mờ trên mip ½/¼ với r tương ứng rồi nâng mẫu song tuyến (spike so sánh với separable cho `circle`).
4. **Pull-push:** chỉ cho pixel A_k < 1e-3; pyramid 2×, trọng số = A; tất định.
5. **Highlight:** `I' = I + (boost_k − 1)·max(0, Y − T)·I/Y` trước làm mờ, boost_k ≤ 4.

### 2.4 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| Gaussian blur theo mask (2 lớp) | Loại: bokeh không giống ống kính, quầng màu chủ thể ở viền |
| Scatter per-pixel (splat) GPU | Giữ làm **tham chiếu CPU** cho golden; GPU quá chậm ở r lớn |
| Inpainting nền sau chủ thể rồi làm mờ | Loại: BLK-012/DEC-064; normalized conv + pull-push đủ cho nền đã mờ |
| Model độ sâu bắt buộc | Loại cho v1.1: YELLOW (Constitution 8.3); `layers` là mặc định |
| Đặt lens blur trong N16 (trước glow) | Loại: N16 cache `none`, đổi DEC-093; node riêng N15B cache `high` |
| Sau N17 geometry | Loại: CoC phụ thuộc crop/resize; trước geometry thì CoC theo ảnh gốc, crop không đổi bokeh |

## 3. Contracts
- `contracts/lensblur-math.md` · `contracts/depth-sources.md` · `contracts/lensblur_types.rs` · `contracts/schema-extension.md`.
- WGSL: `LensBlurUniforms` 64 B (bytemuck; kiểm offset bằng naga reflect).
- IPC: `/lens_blur/*`, `lens_blur_depth_preview` (đề xuất), `job://progress{kind:'depth'}` (đề xuất); i18n theo spec §6.2.
- CHG đề xuất: P02 (node N15B, mẫu ID, path → node), P13 (section `lens_blur`, nét brush), L01 (trường preset được phép).

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | identity khi amount 0; D nguồn `layers`; CoC; không lan màu/trọng số; kernel năng lượng + hình; highlight không clip | TC-UNIT-LBL-001…005 |
| Golden | SYN-DOF vs tham chiếu scatter; bokeh hình; CPU≈GPU G-DOF; tile/preview; bias viền Monk | TC-GOLD-LBL-001…005 |
| Integration | dirty/cache + riêng tư; hạ cấp model; tile; mask chưa sẵn; không chủ thể | TC-INT-LBL-001…005 |
| E2E | brush + undo + perf cảm nhận; mở ảnh/export chờ độ sâu; i18n/a11y | TC-E2E-LBL-001…003 |
| Perf | preview Tier A/B/C, dựng D, export | TC-PERF-LBL-001 |
- **SYN-DOF:** cảnh tổng hợp có độ sâu chuẩn (mặt phẳng có texture thủ tục, chủ thể silhouette tổng hợp có tóc giả lập sợi, đèn điểm cho bokeh) — dựng bằng mã trong repo, không asset bên thứ ba. **G-DOF:** chỉ ảnh có release (BLK-002).

## 5. Rollout
- Cờ `effects_lens_blur_v1` (tắt ở 1.0; bật ở v1.1 khi gate golden + bias đạt và PO chốt Q-17 (đề xuất)); `effects_lens_blur_ai_depth` riêng, tắt tới khi có model qua LicenseGate.
- Sidecar: section `lens_blur` mới (CHG P13 đề xuất); bản 1.0 gặp section lạ → giữ nguyên (unknown-preserve), không áp, báo "cần phiên bản mới hơn". Không migration.
- Đổi hằng số (K, r_max, ngưỡng) → tăng `impl_version` N15B + golden mới (người duyệt).

## 6. Rủi ro & spike
- **Spike 2 ngày (T-L05-02):** phân lớp K ∈ {6, 8, 12}, mip vs separable vs full gather, chất lượng viền tóc trên SYN-DOF; đo Tier B/C.
- **License (Q2):** đánh giá Depth Anything V2 Small chỉ ở `dev_only` (không phân phối) để so chất lượng `layers` vs `ai_depth` — báo cáo cho PO/Legal.
- **FTO (Q3):** trait `DepthProvider` + thuật toán blur sau trait để thay nếu Legal yêu cầu.
