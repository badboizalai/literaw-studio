---
id: VER-M06
spec: SPEC-M06
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-M06 (Heal / Clone / Xóa vật thể)

> Kế hoạch kiểm chứng sau S1/S2. Ô `…` = chưa chạy hoặc chưa đo. Không đưa ảnh người thật chưa release vào báo cáo.

## 0. Mốc đã chốt

| Mục | Quyết định hoặc bằng chứng còn thiếu |
|---|---|
| Node và lưu trữ | N04R (DEC-063, CHG-006), P02 `/heal/ops`, P13 sidecar v3 lưu gốc `heal` (DEC-160). Graph/cache key đã có trong `crates/literaw-core/tests/heal_n04r.rs`; kiểm chứng pixel và luồng thật thuộc các task M06. |
| Engine 1.0 | Heal, Clone, Remove cổ điển; `auto` → `classic` (DEC-064). AI, Track B và ONNX/DirectML hoãn, BLK-012 còn mở. |
| Poisson | RGB tuyến tính, CPU tham chiếu f64, GPU f32 cần parity. Golden vùng tối chưa chạy. |
| Trước/sau | Hành động U04 `view.before_after`, `pre_retouch`. Visualize Spots và phím Y hoãn ở M06. |
| FTO | Chờ văn bản Legal cho Poisson và PatchMatch/exemplar (RISK-018); review spec chưa thông qua phát hành. |
| Bật mặc định | Chờ FTO, golden, đánh giá người và benchmark thật (T-M06-14/15). |

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-M06-01 | 01, 16, 19 | TC-UNIT-HEAL-001, TC-INT-HEAL-001 | Một phần (hai TC Pass; UI trước/sau Pass với core giả) | `heal_types.rs`, `heal_params.rs`; `crates/literaw-app/tests/heal_ipc.rs`: thao tác thứ 1 001 bị từ chối với `max = 1000`, Remove r = 0,25 bị `region_too_large`, undo/redo, sidecar giữ đúng op và thứ tự. UI gửi Before = `pre_retouch` (TC-E2E-HEAL-001, core giả). |
| AC-M06-02 | 02, 12 | TC-INT-HEAL-002, TC-GOLD-HEAL-002 | Một phần (TC-INT-HEAL-002 Pass; chờ golden T-M06-14) | `crates/literaw-core/tests/n04r_render.rs`: 20 vá đã tính, 50 lần đổi exposure/HSL/curve/crop/xoay/lật/méo ống kính → 0 span tính vá; đổi NR → 20; di chuyển op đầu → 4 (ROI cũ, ROI mới và bắc cầu). T-M06-16: đổi crop và WB sau khi lưu giữ nguyên ops trong sidecar, preview vẫn khớp export (`crates/literaw-app/tests/open_image_ipc.rs`). Chưa thử mask cục bộ. |
| AC-M06-03 | 02 | TC-UNIT-HEAL-002, TC-GOLD-HEAL-002 | Một phần (TC-UNIT-HEAL-002, TC-GOLD-HEAL-002 Pass; chưa đo tệp export của app) | `crates/literaw-core/tests/n04r_render.rs`: EXIF 8 + méo + lật, tâm vá lệch 0,1535 px (≤ 0,5), đo trên khung `DevelopExecutor`, chưa đo trên tệp export của app; nguồn sát mép ảnh đúng từng byte trên nền phẳng, nguồn ngoài ảnh bị từ chối. T-M06-14 (`crates/literaw-testkit/tests/heal_golden.rs`): EXIF 8 + méo + lật qua `TileExporter`, tâm vá lệch 0,1834 px. |
| AC-M06-04 | 03 | TC-UNIT-HEAL-003, TC-GOLD-HEAL-003 | Một phần (TC-UNIT-HEAL-003 Pass; chờ golden T-M06-14) | `crates/literaw-retouch/tests/heal_source.rs` (7/7) và unit trong `src/heal/source_pick.rs` (2/2): nguồn trong [2r, 6r], tránh protect/đích khác, SSD vành ≤ 1,116× brute-force trên 6 cảnh sọc (0°/45°/90°, có lệch tâm), hòa chọn chỉ số nhỏ nhất, hết nguồn trả `no_source`. Tất định kiểm trên một máy (WSL); chưa đối chiếu máy khác. Chưa có caller sản phẩm (chờ `HealEngine` T-M06-08 và IPC T-M06-11). |
| AC-M06-05 | 04, 05 | TC-UNIT-HEAL-004, TC-UNIT-HEAL-005, TC-INT-HEAL-005, TC-GOLD-HEAL-003 | Một phần (TC-UNIT-HEAL-004/005 và TC-INT-HEAL-005 Pass; chờ golden T-M06-14) | `crates/literaw-retouch/tests/heal_poisson.rs` (7/7): Clone sai số tuyệt đối 0; Poisson sai số tương đối tối đa 5,468e-4, phần dư tối đa 5,443e-5 trong ≤ 5 V-cycle (gồm vùng tối 1e-5, hình chữ nhật chẵn 128², dải mảnh 1×16 và đĩa feather r=100). Bench release cục bộ WSL (`benches/poisson.rs`, không phải BLK-007): r=50 p95 1,20 ms, r=500 p95 357,65 ms (cột CPU của spec: ≤ 1,0 s). TC-INT-HEAL-005 đối chiếu Clone/Poisson WGSL với CPU f64 trên ROI tổng hợp có feather, offset dưới pixel và vùng tối 1e-5, sai số tương đối tối đa 8,44e-6 (ngưỡng 1e-3). N04R (T-M06-07) đang tính vá trên CPU, chưa gọi đường GPU này. |
| AC-M06-06 | 06, 14 | TC-UNIT-HEAL-006, TC-GOLD-HEAL-001 | Pass trên kết cấu tổng hợp (module sau cờ, chờ FTO) | `crates/literaw-retouch/tests/inpaint_classic.rs` (6/6), lỗ 200×200 trong ROI 1000×1000: 1 và 8 luồng bit-identical; PSNR gạch 26,30 · cỏ 37,74 · cát 27,71 · nước 40,48 · tường 33,96 dB; patch dùng lại > 20 lần 0 %. Module sau cờ `patent-review-filters` (tắt mặc định, chờ FTO). Chưa có caller sản phẩm (chờ N04R T-M06-07). T-M06-14 (`crates/literaw-testkit/tests/heal_golden.rs`): 5 kết cấu × lỗ vuông 120 px và tròn r = 68 px (kèm khớp nhiễu), PSNR thấp nhất 27,33 dB, patch dùng lại > 20 lần 0 %. |
| AC-M06-07 | 08 | TC-GOLD-HEAL-003 | Pass trên nền nhiễu tổng hợp (module sau cờ, chờ FTO) | `crates/literaw-retouch/tests/noise_match.rs` (5/5): σ vùng lấp / σ vành = 1,02 · 1,00 · 1,05 theo kênh; ΔE00 p95 trên vành nối 4 px = 1,14, đo bằng trung bình 5×5 so với nền chưa có nhiễu (hạt nhiễu ngẫu nhiên nên không so từng pixel); cùng `op.id` → cùng bit trên một máy. Chưa có caller sản phẩm (chờ N04R T-M06-07). T-M06-14 (`crates/literaw-testkit/tests/heal_golden.rs`): ba mức sáng 0,02 · 0,18 · 0,60, σ lấp / vành 0,969–1,038, ΔE00 p95 vành 1,056–1,199. |
| AC-M06-08 | 09, 10 | TC-INT-HEAL-001, model gate release | Một phần (TC-INT-HEAL-001 Pass; model gate chưa chạy trong task này) | `crates/literaw-app/tests/heal_ipc.rs`: `ai` trả `engine_unavailable`, không ghi History. Mặc định (CHG-0076) `auto`/`classic` cũng trả `engine_unavailable`; chạy với `--features literaw-core/patent-review-filters` thì lưu `classic` (8/8). |
| AC-M06-09 | 11, 15 | TC-PERF-HEAL-001, TC-PERF-HEAL-004, TC-INT-HEAL-003 | Một phần (TC-INT-HEAL-003 Pass; harness TC-PERF-HEAL-001/004 đã có ở T-M06-15, chờ đo trên BLK-007) | `crates/literaw-app/tests/heal_ipc.rs`: trạng thái computing → preview → settled/failed, kết quả bản cũ không phát, `heal_cancel` hủy token của job trong ≤ 200 ms (đo ở lời gọi, chưa đo thời gian engine dừng thật). `crates/literaw-retouch/benches/heal.rs`: đo sơ bộ trên WSL/llvmpipe (§12); chưa có số đo GPU thật Tier B. |
| AC-M06-10 | 13 | TC-GOLD-HEAL-002, TC-INT-HEAL-004 | **Chưa đạt** (xem §9) | `crates/literaw-core/tests/n04r_render.rs`: tile 512 và 1024 so với toàn khung ΔE00 max 0,00000 (WSL, llvmpipe, ảnh tổng hợp 1152×160, nguồn xa và clone nối chuỗi); `settled` L2 dùng lại vá L0 thu nhỏ. Chưa đo 61 MP, Remove vắt qua biên tile hay SSIM. T-M06-16: preview và export thật của app chạy ops từ sidecar, xem §8. T-M06-14: 30 ảnh và 61 MP, số đo ở §9. |
| AC-M06-11 | 14 | TC-INT-HEAL-005, TC-GOLD-HEAL-003 | Một phần (TC-INT-HEAL-005 Pass trên Vulkan llvmpipe; chờ dGPU/iGPU và golden) | `crates/literaw-gpu/tests/heal_parity.rs` (4/4). ΔE00 max 2,41e-5 (ngưỡng 0,5). Thiếu GPU hoặc kết quả GPU bị loại qua kiểm tra parity đều trả lại kết quả CPU đúng từng bit. P11 ghép vá trước N05 và giữ cache nguồn cho khung gốc. Chưa đo p95 Tier B. N04R chưa gọi đường GPU này. |
| AC-M06-12 | 17 | TC-INT-HEAL-006, golden preview/export | Hoãn sau 1.0 | FR-076 |
| AC-M06-13 | 18 | TC-UNIT-HEAL-007 | Một phần (TC Pass ở mức thư viện) | `crates/literaw-retouch/tests/heal_engine_api.rs` (2/2): `CpuHealEngine` giống từng bit so với gọi thẳng các hàm M06. IPC `heal_*` chỉ lưu tham số; vá do N04R tính bằng cùng engine. Chưa có test so bit giữa đường R02 và đường IPC. |
| AC-M06-14 | 20 | TC-INT-HEAL-007 | Pass (WSL) | `crates/literaw-app/tests/heal_ipc.rs`: 50 lượt thêm + di chuyển Heal/Clone trong tiến trình con có proxy đếm kết nối: 0 kết nối; log mức `trace` không chứa tọa độ đã dùng và thư mục ảnh. Remove cổ điển không nằm trong 50 lượt (bị khóa). |
| AC-M06-15 | 21 | TC-E2E-HEAL-001 | Một phần (TC Pass trên Chromium với core giả, WSL) | `ui/e2e/retouch/heal.spec.ts` (3/3): H/C/R, đặt đích/nguồn bằng bàn phím và chuột, đổi bán kính, di chuyển handle có nhãn bằng phím mũi tên, Before = `pre_retouch`, undo và hủy tác vụ. Cả vi/en đều kiểm tra tooltip Heal hiển thị đúng và tooltip ngắn của các control trong panel dài 1–80 ký tự. Chưa thử trên WebView2 hay với trình đọc màn hình. |
| AC-M06-16 | 22 | TC-E2E-HEAL-002, TC-GOLD-HEAL-003 | Chưa đạt: chưa có retoucher chấm (PSNR da Pass) | TC-GOLD-HEAL-003 (`crates/literaw-testkit/tests/heal_golden.rs`): Remove lỗ 64 px trên da tổng hợp, 6 ca, PSNR 37,07–38,43 dB. TC-E2E-HEAL-002: protocol và biên bản ở `crates/literaw-testkit/tests/fixtures/heal/protocol.md`, bộ 60 ca sinh được, quy tắc tính điểm có test; chưa ai chấm. |
| AC-M06-17 | 07 | TC-INT-INPT-001, golden vùng lấp | Hoãn sau 1.0 | BLK-012 |

## 2. Ngân sách (p95, 24MP)
Số đo bên dưới chạy bằng `crates/literaw-retouch/benches/heal.rs` (§12) trên máy dev (Ryzen 9 9950X3D, 32 luồng), **không phải máy chuẩn BLK-007**. Cột Tier A đo trên Windows với RTX 5070 Ti (DX12). Cột CPU là số WSL. Tier B/C chờ BLK-007.

| Chỉ số | Tier A | Tier B | Tier C | CPU | Đạt |
|---|---|---|---|---|---|
| Spot heal r ≤ 50 px | 4,97 ms / ≤10 ms | … / ≤40 | … / ≤80 | 1,56 ms / ≤150 | Tier A, CPU dưới ngưỡng trên máy dev; chờ BLK-007 |
| Kéo handle r ≤ 100 px | clone 8,65 · heal 10,54 ms / ≤16 | … / ≤33 | … / ≤60 | ROI L2: clone 0,02 ms · heal 0,31 ms / — | Tier A dưới ngưỡng trên máy dev; chờ BLK-007 |
| Vá L0 heal r = 500 px | GPU từ chối / ≤50 | … / ≤150 | … / ≤400 | 312,28 ms / ≤1 000 | **Tier A chưa đạt:** GPU trả `Limit("heal GPU buffer budget")` với ROI 2006×1003 |
| Remove classic 200² | — | — | — | 0,82 s / ≤1,5 s | CPU dưới ngưỡng trên máy dev; chờ BLK-007 |
| Remove classic 1 000² | — | — | — | 3,70 s / ≤8 s | Đỉnh RSS toàn tiến trình 1 273,1 MiB; RAM riêng của Remove cần đo trên BLK-007 |
| Remove classic 200² end-to-end | — | … / <4 s | — | — | Chờ đo qua app trên BLK-007 |
| Kết quả tạm | 49,03 ms (đường CPU) / ≤60 ms | … / ≤150 | … / ≤300 | 588,23 ms / ≤400 | Windows dưới ngưỡng; **WSL vượt trần CPU** (Windows cùng máy: 49,03 ms); chờ BLK-007 |
| Ghép 100 vá / tile | 6,26 ms / ≤2 ms | … / ≤5 | … / ≤10 | 4,14 ms/tile / ≤40 | **Tier A chưa đạt** trên RTX 5070 Ti; chờ BLK-007 |

## 3. Chất lượng
| Chỉ số | Ngưỡng | Kết quả | Đạt |
|---|---|---|---|
| PSNR bộ kết cấu | ≥ 24 dB | Thấp nhất 26,30 dB (gạch) trên 5 kết cấu tổng hợp | Đạt trên kết cấu tổng hợp; chờ T-M06-14 |
| Patch dùng lại > 20 lần | ≤ 5 % | 0 % trên 5 kết cấu tổng hợp | Đạt trên kết cấu tổng hợp; chờ T-M06-14 |
| PSNR lỗ 64 px da | ≥ 30 dB | 37,07 dB thấp nhất (6 ca) | Đạt trên da tổng hợp |
| Đường nối ΔE00 p95 vành 4 px | ≤ 1,5 | 1,14 (trung bình 5×5 so với nền sạch) | Đạt trên nền tổng hợp; chờ T-M06-14 |
| σ nhiễu vùng lấp / vành | ±20 % | 1,00–1,05 trên nền nhiễu tổng hợp | Đạt trên nền tổng hợp; chờ T-M06-14 |
| Preview vs export ROI SSIM / ΔE00 p95 | ≥ 0,98 / ≤ 1,0 | 0,999457 / 0,6939; sau đổi crop + WB 0,999481 / 0,9065 | Đạt trên DNG tổng hợp (T-M06-16, §8); **chưa đạt** trên bộ 30 ảnh (§9) |
| Tile parity ΔE00 max | ≤ 0,1 | 0,00000 (clone/heal, ảnh tổng hợp, llvmpipe) | Đạt giữa tile 512 và 1024 (61 MP); **chưa đạt** so với toàn khung (§9) |
| Đánh giá người: trung vị / % ≤ 2 / % lặp | xem AC-M06-16 | … | … |

## 4. Tất định & parity
| Kiểm tra | Kết quả |
|---|---|
| CPU 2 lần bit-identical (heal/clone/classic) | Pass (heal/clone trong `crates/literaw-retouch/tests/heal_poisson.rs`; classic trong `crates/literaw-retouch/tests/inpaint_classic.rs`) |
| Classic 1 vs 8 luồng bit-identical | Pass (TC-UNIT-HEAL-006, `crates/literaw-retouch/tests/inpaint_classic.rs`) |
| GPU vs CPU heal/clone ΔE00 max | 2,41e-5 trên Vulkan llvmpipe (TC-INT-HEAL-005; dGPU/iGPU chưa đo) |

## 5. Riêng tư & license
| Kiểm tra | Kết quả |
|---|---|
| Mạng = 0 byte (TC-INT-HEAL-007) | Pass: 0 kết nối tới proxy (WSL) |
| Log không toạ độ/đường dẫn | Pass (TC-INT-HEAL-007) |
| `speclint models --profile release`: không entry inpaint YELLOW ship | … |

## 6. Kiểm chứng còn thiếu
- Chạy các test M06 khi có triển khai, kiểm tra end-to-end trên Windows/GPU thật và ghi số đo Tier A/B/C.
- Xác nhận FTO và phê duyệt golden/đánh giá người trước khi bật mặc định.
- Đợt đồng bộ tài liệu cập nhật FR-075, API cũ và ghi nhận phạm vi hoãn. Xem CHG-0087.

## 7. T-M06-13 — i18n và hướng dẫn
| Kiểm tra | Kết quả | Bằng chứng |
|---|---|---|
| i18n-check | Pass (0 lỗi; 169 cảnh báo có sẵn) | `pnpm i18n:check` |
| Anchor guide vi/en | Pass (0 lỗi, 0 cảnh báo) | `pnpm guide:lint` |
| Catalog + key types | Pass | `pnpm help:catalog`, `pnpm i18n:gen`, `pnpm i18n:gen:check` |
| Test UI/tools | Pass (110 UI files/753 tests; 6 workspace projects) | `pnpm -C ui exec vitest run --configLoader runner`, `pnpm test` |

## 8. T-M06-16 — Heal/Clone/Remove đã lưu qua preview và export thật
Đo trên WSL, llvmpipe, DNG tổng hợp đi qua LibRaw, sharpen và khử nhiễu màu tắt. Preview là khung `final` L2, export là PNG 8-bit của `exp_start` thu về L2 bằng box tuyến tính.

| Kiểm tra | Kết quả | Bằng chứng |
|---|---|---|
| Clone + Heal Poisson chồng lấp, ảnh 64×48 EXIF 6 (TC-INT-HEAL-002, TC-INT-HEAL-004, TC-INT-PIPE-010) | Pass: ΔE00 p95 0,6939, SSIM 0,999457; sau khi đổi crop + WB: 0,9065 và 0,999481 | `crates/literaw-app/tests/open_image_ipc.rs` |
| Clone nối chuỗi, nguồn cách xa đích, 1152×160 (TC-INT-HEAL-004) | Pass: màu đích lệch ≤ 1 mức 8-bit so với nguồn | `crates/literaw-app/tests/export_job.rs` |
| Tile 512 và 1024 so với một tile, 16-bit; planner nhận vùng nguồn bắc cầu qua `heal_regions` (TC-INT-HEAL-004) | Pass: lệch 0 LSB | `crates/literaw-core/tests/develop_chain.rs` |
| Remove cổ điển khi mở khóa bằng `literaw-retouch/patent-review-filters`, 512×384 (test `ignored`, CI không chạy) | Pass: ΔE00 p95 0,3009, SSIM 0,999059 | `crates/literaw-app/tests/open_image_ipc.rs` |
| Remove cổ điển ở cấu hình mặc định (CHG-0076) | Pass: export từ chối ảnh bằng `E_INVALID_ARG`, không ghi tệp; executor trả lỗi `engine_unavailable` | `open_image_ipc.rs`, `develop_chain.rs` |

Còn thiếu:
- Ở cấu hình mặc định, ảnh có Remove đang bật trong sidecar không dựng được khung preview; lỗi `engine_unavailable` mới nằm trong log, UI chưa báo.
- Nguồn ở xa làm vùng đọc của tile phủ cả đoạn từ đích tới nguồn. Chưa đo thời gian và RAM ở 24/61 MP.
- GPU preview vẫn chuyển sang CPU khi có heal (kernel GPU ở T-M06-04).

## 9. T-M06-14 — Bộ đánh giá
`crates/literaw-testkit/tests/heal_golden.rs`, đo trên WSL, llvmpipe, ảnh tổng hợp nguồn RGB làm việc, sharpen và khử nhiễu màu tắt. Remove cổ điển mở khóa bằng `literaw-retouch/patent-review-filters` (dev-dependency). Test GPU tự bỏ qua khi máy không có adapter.

| Kiểm tra | Kết quả |
|---|---|
| Poisson vùng tối, mức 1e-5 đến 1e-2 (TC-GOLD-HEAL-003) | Pass: sai số tương đối 5,23e-4 (≤ 1e-3) |
| 30 ảnh, preview `settled` L2 dùng vá L0 (warm) so export thu nhỏ: SSIM trong ROI (TC-GOLD-HEAL-002) | Pass: thấp nhất 0,9979 |
| Cùng bộ, ΔE00 p95 ≤ 1,0, warm | **Fail** 5/30 (gạch): 1,04–1,32. Không có op nào, cùng ROI đã lệch tới 2,84 (tường), nên đây không riêng do heal |
| Cùng bộ, preview `settled` tính vá trực tiếp ở L2 (cold) | **Fail**: SSIM thấp nhất 0,926, ΔE00 p95 tới 8,80 (Remove trên gạch). Vá tính ở L2 khác vá L0 |
| 61 MP, ba op Remove/Heal/Clone vắt qua biên tile: 512 so 1024 | Pass: ΔE00 max 0,00000 |
| 61 MP, tile 512 và 1024 so toàn khung (render CPU không tile; exporter giới hạn tile ở 2 Mpx) | **Chưa đạt** ngưỡng 0,1: ΔE00 max 1,01. Không có op nào cũng lệch đúng 1,01 (CPU so GPU export) |

Lệnh:
- Mặc định (CI): `cargo test -p literaw-testkit --test heal_golden`.
- Gate AC-M06-10 đầy đủ (đang fail, `ignored`): `cargo test -p literaw-testkit --test heal_golden settled_preview_meets -- --ignored --nocapture`.
- 61 MP (`ignored`, chạy tay, khoảng 4 GB RAM): `cargo test --release -p literaw-testkit --test heal_golden tiles_match -- --ignored --nocapture`. Test khẳng định 512 = 1024 và heal không thêm sai lệch ngoài mức nền của pipeline.
- Đánh giá người: xem `tests/fixtures/heal/protocol.md`.

## 10. T-M06-11 — IPC heal_*, History, trạng thái tác vụ
Đo trên WSL. `cargo test -p literaw-app` 72 bộ test đều ok; `capability-audit` OK; API IPC 0.52.0.

Giới hạn:
- `heal_cancel` dừng cả job render của phiên, nên các vá đang chờ khác cũng bị hủy (báo `cancelled`); lần chỉnh sau hoặc export tính lại.
- Chọn nguồn tự động chạy trên preview pyramid ở camera RGB (chưa qua ma trận as-shot), chưa có vùng `protect` của M04.
- Chưa có UI gọi các lệnh này (T-M06-12); chưa thử trong cửa sổ app thật.

## 11. T-M06-12 — UI Heal/Clone/Remove
Đo trên WSL. `pnpm test` đạt 791/791 test UI, `pnpm check` và `pnpm i18n:check` có 0 lỗi, `pnpm -C ui lint` đạt. `pnpm exec playwright test -c tools/bench/shell/playwright.config.ts retouch/heal` đạt 3/3.

Giới hạn:
- E2E dùng core giả; chưa thử trong cửa sổ app thật.
- Stroke chỉ gửi khi thả chuột (chưa preview trong lúc kéo).
- `ui/e2e/shell/perf.spec.ts`: JS khởi động 255 738 byte gzip > trần 250 000; không có thay đổi của task này đã là 255 530.

## 12. T-M06-15 — Benchmark §5 và cổng bật mặc định
Harness: `crates/literaw-retouch/benches/heal.rs`. Chạy kiểm tra nhanh fixture bằng `cargo test -p literaw-retouch --bench heal`. Năm bài đo `TC-PERF-HEAL-001` đến `005` dùng `#[ignore]` để chạy riêng.

Lệnh đo trên máy chuẩn BLK-007:
- `cargo test --release -p literaw-retouch --bench heal -- --ignored --nocapture --test-threads=1`
- Đặt `LITERAW_HEAL_TIER` thành một trong các giá trị `tier_a`, `tier_b`, `tier_c` hoặc `cpu` để kiểm ngưỡng p95 trên máy tương ứng. Khi chọn tầng GPU, lỗi GPU hoặc thiếu adapter làm bài đo thất bại.
- Spot heal đo chung thời gian chọn nguồn và Poisson trên ROI tổng hợp đặt sẵn. Kéo handle và Remove tạm đo đường xử lý ảnh; phép đo không đi qua IPC/UI. TC-PERF-HEAL-005 dùng chênh lệch từng cặp render, luân phiên thứ tự. Nhánh CPU giữ cache vá nhưng tắt cache đầu ra node để mỗi mẫu thực sự ghép vá.
- `VmHWM` là đỉnh RSS của cả tiến trình trên Linux, gồm ảnh đầu vào và các cấp phát khác. Cần đo riêng bộ nhớ Remove trên máy chuẩn. FR-075 (< 4 s end-to-end) cũng cần đo qua app.

Số đo release sơ bộ trên WSL (Ryzen 9 9950X3D, 32 luồng Rayon, Vulkan `llvmpipe` LLVM 22.1.2). Cả 5 bài chạy ở chế độ thu số đo. Ngưỡng được đối chiếu trong bảng, xác nhận trên BLK-007 còn mở.

| TC | Nội dung đo | CPU (median / p95) | GPU llvmpipe (median / p95) | Ghi chú |
|---|---|---|---|---|
| TC-PERF-HEAL-001 | Spot heal r=50 px L0 (L2 1500×1000: chọn nguồn + Poisson) | 1,53 / 1,56 ms | 18,25 / 19,81 ms | CPU dưới trần 150 ms |
| TC-PERF-HEAL-001 | Kéo handle r=100 px L0 (L2 r=25 px → khung 1500×1000) | ROI clone 0,02 / 0,02 ms; heal 0,28 / 0,31 ms | clone 81,78 / 84,70 ms; heal 111,88 / 118,24 ms | Cần đo khung khi kéo nguồn clone r=80 px qua app cho AC-M06-09 |
| TC-PERF-HEAL-002 | Vá L0 heal r=500 px (ROI 2006×1003) | 303,93 / 312,28 ms | `Limit("heal GPU buffer budget")` | Chạy lại với `tier_c` trả lỗi như mong đợi |
| TC-PERF-HEAL-003 | Remove classic 200×200 L0 (ROI 1000², gồm `noise_match`) | 710,8 / 821,6 ms (`VmHWM` 399,1 MiB) | — | CPU dưới trần 1,5 s |
| TC-PERF-HEAL-003 | Remove classic 1000×1000 L0 (ROI 5000², gồm `noise_match`) | 3 631,2 / 3 703,6 ms (`VmHWM` 1 273,1 MiB) | — | p95 là mẫu lớn nhất trong 3 mẫu; cần đo RAM riêng |
| TC-PERF-HEAL-004 | Kết quả tạm Remove 300×300 L0 (L2 75×75, ROI 375²) | 547,01 / 588,23 ms | — | Vượt trần CPU 400 ms |
| TC-PERF-HEAL-005 | Ghép 100 vá cache vào tile 1024×1024 | Nền 59,88 / 64,20 ms; có vá 63,26 / 66,55 ms; chênh lệch p95 4,14 ms/tile | Nền 48,93 / 53,11 ms; có vá 56,02 / 60,05 ms; chênh lệch p95 10,79 ms/tile | CPU dưới trần 40 ms/tile; nhánh GPU đo đường Develop, cần xác nhận đường export |

Số đo release trên Windows (cùng máy dev, NVIDIA GeForce RTX 5070 Ti, DX12, Tier A), commit `53ce41e4`, chạy ở chế độ thu số đo (chưa đặt `LITERAW_HEAL_TIER`):

| TC | Nội dung đo | CPU (median / p95) | GPU RTX 5070 Ti (median / p95) |
|---|---|---|---|
| TC-PERF-HEAL-001 | Spot heal r=50 px L0 | 1,87 / 2,33 ms | 4,74 / 4,97 ms |
| TC-PERF-HEAL-001 | Kéo handle r=100 px L0 | ROI clone 0,04 / 0,06 ms; heal 0,44 / 0,53 ms | clone 8,10 / 8,65 ms; heal 9,91 / 10,54 ms |
| TC-PERF-HEAL-002 | Vá L0 heal r=500 px | 198,59 / 278,31 ms | `Limit("heal GPU buffer budget")` |
| TC-PERF-HEAL-003 | Remove classic 200×200 | 134,6 / 144,7 ms | — |
| TC-PERF-HEAL-003 | Remove classic 1000×1000 | 2 518,7 / 2 584,8 ms | — |
| TC-PERF-HEAL-004 | Kết quả tạm Remove 300×300 | 45,59 / 49,03 ms | — |
| TC-PERF-HEAL-005 | Ghép 100 vá / tile 1024² | chênh lệch p95 6,98 ms/tile | nền p95 2,18 ms; có vá 8,30 ms; chênh lệch p95 6,26 ms/tile |

Nguyên nhân chênh lệch CPU giữa WSL và Windows chưa được xác định (số WSL đo khi máy có thể đang tải nặng).

### Trạng thái cổng bật mặc định (Gate)
**Chưa duyệt bật mặc định** (giữ cờ `patent-review-filters` tắt theo CHG-0076 / DEC-067):
- [ ] FTO bằng văn bản của Legal cho Poisson và PatchMatch/exemplar (RISK-018) — chưa có.
- [ ] Golden đạt toàn bộ AC-M06-10 — chưa đạt (§9).
- [ ] Chấm mù 3 retoucher / 60 ca đạt AC-M06-16 — chưa chấm (§9).
- [ ] Benchmark đạt §5 trên máy chuẩn BLK-007 (Tier A/B/C) và PO + Imaging Lead ký duyệt — chưa chạy trên BLK-007; cần đo RAM riêng cho Remove 1000². Trên RTX 5070 Ti còn hai mục chưa đạt Tier A: giới hạn đệm GPU ở r=500 px và ghép 100 vá (6,26 ms so với ≤2 ms).
