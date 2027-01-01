---
id: VER-P10
spec: SPEC-P10
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-P10

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-P10-01 | REQ-P10-01 | TC-UNIT-OPT-001 | Một phần (parser + tệp độc xanh; DB lensfun v0.3.4 đi kèm app nạp đủ 55 tệp, 0 lỗi, ~46 ms ≤ 300 ms trên WSL; chưa đối chiếu số lens với nguồn độc lập, chưa fuzz đủ 1 h) | `cargo test -p literaw-core --test lensdb` (6 pass, Linux, DB tổng hợp); `cargo test -p literaw-app --test lens_open` (3 pass: sha256 từng tệp, hiệu chỉnh N02/N17 khi mở ảnh, "không có profile" khi thiếu DB); `cargo bench -p literaw-core --bench optics_db`; `cargo +nightly fuzz run lensdb_parse` 2 × 300 s, không crash |
| AC-P10-02 | REQ-P10-02 | TC-INT-OPT-001 | **Pass** (T-P10-14, CHG-0061 Approved: LENS-SET thật 140 RAW CC0 / 7 nhóm, đọc được 139: tệp có tên đúng 82/84 = 97,6 % ≥ 80 %, chỉ có mã số 21 (0 đoán), toàn bộ 82/105 = 78,1 %; sai 0/139 ≤ 2 %; lens không có trong DB ⇒ 0 lần đoán; lưu ý các quy tắc từ hãng trong `matcher.rs` được chỉnh trên LENS-SET và chưa kiểm chứng trên bộ RAW độc lập). Bảng EXIF tổng hợp 200 dòng xanh | `cargo test -p literaw-core --test lens_set -- --include-ignored --nocapture` (xanh, nightly job `lens-set`); `cargo test -p literaw-core --test lens_matcher` (13 pass, Linux); `cargo test -p literaw-app` (`lens_list_filters_by_mount_and_query`) |
| AC-P10-03 | REQ-P10-03, -04, -05 | TC-UNIT-OPT-002 | Pass (T-P10-07, Linux; R_n/R_n_vig theo Q-P10-01 — xác minh ảnh thật V-P10-Q01 còn chờ) | `cargo test -p literaw-core --test optics_models` (8 pass): eval/deriv 3 mô hình × r × s ∈ {0, ½, 1, 2}, nội suy distortion/TCA 2 mốc (+ khác mô hình ⇒ gần nhất), lưới vignette (f, log2 N, 1/d) thiếu chiều, R_n/R_n_vig, `s_auto` — khớp tham chiếu Python độc lập `tools/ref/lens_models.py` ≤ 1e-6; s = 0 đồng nhất, s = 2 = 2× lệch; `TcaModel::None` (ca = false) kênh trùng nhau |
| AC-P10-04 | REQ-P10-06 | TC-GOLD-OPT-001 | Một phần (T-P10-13: SYN-CA tổng hợp ±0,0008, có/không nhiễu, \|k − k_true\| ≤ 1e-4, viền giảm ≥ 70 %; chưa có 10 ảnh G4; T-P10-21 đã nối vào preview và export; T-P10-15: warp export Lanczos-3 giảm \|R−G\|+\|B−G\| ≥ 70 %, preview bilinear còn ~38 %; baseline chờ Imaging ký) | `cargo test -p literaw-core --test autoca` (3 pass, Linux, CPU); `cargo test -p literaw-testkit --test geometry_golden` (`tc_gold_opt_001_*`) |
| AC-P10-05 | REQ-P10-07 | TC-UNIT-OPT-003 | Pass (T-P10-10, CPU; shader WGSL chỉ parse/validate bằng naga, chưa dispatch GPU) | `cargo test -p literaw-core --test lens_vignette` (6 pass): v = 0 và enabled = 0 bit-identical; v = 1 phẳng hoá ≤ 1 %; v = 2 g = V^(−2) ± 1e-6; g kẹp [1/8, 8] |
| AC-P10-06 | REQ-P10-08, -09 | TC-UNIT-GEO-001 | Pass (CPU/tham số; chưa kiểm render) | `cargo test -p literaw-core --test geom_orientation --test geom_crop`; `cargo test -p literaw-app --test geom_ipc` (`geom_rotate` theo phiên: 1 entry History mỗi lần, undo từng bước) |
| AC-P10-07 | REQ-P10-10, -11, -12, -17 | TC-UNIT-GEO-002, TC-GOLD-GEO-001 | Một phần (tỉ lệ REQ-12, H/H⁻¹ REQ-10, SYN-GRID CPU REQ-17 xanh; T-P10-15: golden CPU + SSIM preview/export ≥ 0,98 ở cỡ preview, baseline chờ Imaging ký; golden GPU chưa có) | `cargo test -p literaw-testkit --test geometry_golden` (`tc_gold_geo_001_*`, 2 pass); `cargo test -p literaw-core --test geom_crop --test geom_frames --test geom_warp` (TC-UNIT-GEO-002; T-P10-11: SYN-GRID méo + phối cảnh + xoay + crop, bilinear/Lanczos-3, ×1 và ×0,5, sai số < 0,3 px; 6 pass, Linux); `H[2][2] = 1` chuẩn hóa ở tọa độ gốc tâm, trước `T_c` |
| AC-P10-08 | REQ-P10-13, -14 | TC-UNIT-GEO-003 | Một phần (T-P10-11: kẹp biên + cờ `out_of_bounds` ở CPU xanh; T-P10-09: `fit_crop` 0 pixel kẹp biên, ≥ 99 % tối ưu, patch gộp 1 thay đổi; nối UI "Giới hạn trong ảnh" và event chờ) | `tc_unit_geo_002_outside_source_clamps_and_flags`; `cargo test -p literaw-core --test geom_fit` (`tc_unit_geo_003_*`); `cargo test -p literaw-app` (`tc_unit_geo_003_fit_crop_merges_into_one_change`) |
| AC-P10-09 | REQ-P10-15, -16 | TC-UNIT-GEO-004 | Pass (T-P10-08, Linux, CPU; IPC chưa đăng ký command — chưa có kho phiên) | `cargo test -p literaw-core --test geom_map` (7 pass): 50 cấu hình × 10⁴ điểm V→S→V và S→V→S < 0,01 px; `source_bbox` chứa vết đọc Lanczos-3 (3 kênh, kẹp biên) và ≤ 1,2 × bao tối thiểu; 1 000 điểm mỗi chiều ≤ 1 ms (debug); `cargo test -p literaw-app` (`geom_map_ipc_round_trips_within_1ms`) |
| AC-P10-10 | REQ-P10-18 | TC-UNIT-GEO-005 | Pass (T-P10-09, Linux, CPU; công cụ UI chưa có) | `cargo test -p literaw-core --test geom_fit` (`tc_unit_geo_005_*`: ±0,05°…±44,9°, ngang/dọc, θ hiện tại 0/−20/45) |
| AC-P10-11 | REQ-P10-20 | TC-INT-PIPE-009, TC-INT-GEO-001 | Một phần (T-P10-12: N17 xanh trên llvmpipe với ảnh tổng hợp; chưa có 20 ảnh G2/G4, chưa chạy dgpu/igpu, N02 chưa dispatch GPU) | `cargo test -p literaw-gpu --test geometry_warp` (5 pass, Linux, llvmpipe): 90 ca (15 cấu hình × 2 bộ lọc × 3 ảnh) MT-1 max ≤ 0,12, cờ ngoài nguồn trùng CPU, 2 lần chạy bit-identical; tile + `source_bbox` vs toàn khung (900×600, ×1 và ×0,3) và ở tọa độ 9504×6336 (vùng 700×600 hai góc) bit-identical, tọa độ nguồn f32 lệch `GeomMap` ≤ 0,002 px |
| AC-P10-12 | REQ-P10-19 | TC-PERF-GEO-001 | Benches build + smoke (`cargo bench -- --test`) OK; ngân sách Tier A/B/C chưa đo | llvmpipe only, không phải GPU thật |
| (contract) | uniform layout | TC-UNIT-GEO-006 | Pass (T-P10-01, Linux: `cargo test -p literaw-core --test geom_layout`; `cargo test -p literaw-app` pass sau fix import `schemars`/`CropRect`/`LensMatchReason`) | `filter` → `filter_mode` (từ khóa WGSL), cần CHG |

Ghi chú T-P10-03 (câu hỏi mở):
- REQ-P10-09 chỉ nêu đổi dấu phối cảnh khi lật; khi quay 90° `geom_rotate` đổi `(v, h) → (−h, v)` để giữ nội dung (chính xác khi v hoặc h bằng 0; gần đúng khi cả hai khác 0 vì `R_x`, `R_y` không giao hoán).
- Quay 90° cũng chuyển vị `crop.aspect` (3:2 ↔ 2:3…).
- `geom_rotate` đã đăng ký thành command theo phiên (T-P10-19); UI chưa gọi (T-U03-14).

Ghi chú T-P10-08 (câu hỏi mở):
- `source_bbox` trả `[x, y, w, h]` px S (cùng dạng `out_rect`), kẹp trong ảnh nguồn và ≥ 1 px; điểm biên vượt chân trời ⇒ cả ảnh.
- Lề kernel dùng `3·max(1, σ_max)` của Jacobian V→S (≤ 12 px); plan §2.11 ghi `3·max(1, 1/λ)` với λ = σ_min V→S — cần chốt ở T-P10-11 (λ của V→S hay S→V).
- `geom_map_view_to_source`/`geom_map_source_to_view` là hàm thuần nhận `GeomMap`; chưa đăng ký command Tauri vì chưa có kho phiên dựng `GeomMap` từ `sessionId`.

Ghi chú T-P10-11 (câu hỏi mở, cần người duyệt):
- λ của REQ-P10-17 được hiểu là co giãn S → V nhỏ nhất, tức bán kính `3·max(1, σ_max(V→S))` (khớp `source_bbox`). Câu chữ plan §2.11 ("Jacobian V→S") nếu đọc nguyên văn sẽ nới kernel khi phóng to và không khử alias khi thu nhỏ; cần sửa plan.
- Trọng số Lanczos tách theo trục nguồn, một hệ số co giãn đẳng hướng cho cả hai trục; thu nhỏ > 4× bị kẹp bán kính 12 px (P12 đọc pyramid level).
- Điểm vượt chân trời (w ≤ 1e-3) không có tọa độ nguồn: CPU lấy tâm ảnh + bật cờ; T-P10-12 phải làm giống để parity.
- `warp_cpu` trả `out_of_bounds`; đã nối vào `dev://render-state` qua `RenderScheduler` (`settled`, CHG-0059/CHG-0060/CHG-0062).
- `view_to_source_raw`/`singular` trong `geom/map.rs` đổi thành `pub(crate)` (ngoài `Files`).

Ghi chú T-P10-13 (câu hỏi mở):
- `estimate_tca`/`resolve_tca`/`AutoTcaCache` chưa được gọi từ pipeline: chưa có kho phiên dựng `LensResolved`. Người gọi phải truyền mức clip từng kênh sau WB.
- "Ưu tiên profile": profile có TCA thì không ước lượng; `lens.ca = false` ⇒ `TcaModel::None`.

Ghi chú T-P10-12 (câu hỏi mở):
- Hàm đóng gói `GeomMap` → `WarpParamsGpu` đang nằm trong test (`geometry_warp.rs`, `params`) vì `literaw-core` ngoài `Files` và `literaw-gpu` không phụ thuộc ngược core được; phải chuyển vào core khi nối N17 thành `NodeExec`. `h_inv` trong uniform lấy gốc tại tâm O (`T_c⁻¹·H⁻¹·T_c`), khác `GeomMap::h_inv` (px).
- `WarpParams` 192 B không có gốc tile: thêm uniform phụ `WarpTile` 16 B (`out_origin`, `src_origin`) ở binding 1, không đổi contract.
- Cờ `out_of_bounds` là một `atomic<u32>` chỉ ghi giá trị 1 (tất định); dung sai biên 1e-2 px (f32) so với 1e-6 px của CPU, nên điểm lệch ngoài < 0,01 px chỉ CPU bật cờ.

Ghi chú T-P10-06 (câu hỏi mở):
- `lens_list_profiles` chưa đăng ký thành command Tauri: chưa có state nạp `LensDb` và kho phiên (suy mount từ `sessionId`).
- Điểm theo đúng công thức plan §2.3 nên tên chỉ khác một token (vd. `IS II` so với `IS III` khi DB thiếu bản đúng) vẫn đạt ≈ 0,83 ≥ 0,8; cần đo tỉ lệ khớp sai ở T-P10-14.
- `EXIF LensModel` rỗng: nhận diện máy ống liền theo quy ước mount DB lensfun bắt đầu bằng chữ thường; cần đối chiếu với DB chính thức.

Ghi chú CHG-0054 (khớp sai lens tên viết tắt; REQ-P10-02 đã yêu cầu nên không đổi spec):
- 38 RAF X-T5 thật: "AF 56/1.2 XF" bị khớp "AF 56/1.4 XF" (Token 0,80) ở 8/8 tệp. Nguyên nhân: `parse_name` chỉ hiểu `56mm` và `f/1.4`; "56/1.4" thành token thường nên bước so tiêu cự/khẩu độ bị bỏ qua mà vẫn được cộng 0,35 điểm.
- Đã sửa: đọc thêm `56/1.4`, `20/F1.7`, `1:2.8/24-70`, `2,8/21`, `35mm 1/2.8`; tiêu cự và khẩu độ hai tên phải bằng nhau; tên không ghi đủ cả hai chỉ được nhận khi trùng hẳn.
- LENS-SET trước → sau: đúng 38/105 → 39/105 (thêm "LUMIX G 20/F1.7" trên E-PL5), sai 0/139 → 0/139. Chưa chạy lại trên 38 RAF X-T5 (ảnh riêng, ngoài repo).

Ghi chú nạp DB trong app và tên lens từ maker note:
- App nạp `resources/lensfun-db/` (lensfun v0.3.4, ghim sha256) rồi `%APPDATA%/LiteRAW/lensfun-db/` một lần ở luồng nền khi khởi động; `open_image` khớp lens một lần, mỗi khung nhận `GeomMap` có `lens` cho N17 và N02 (`VignetteParamsGpu::of_lens`).
- Chưa thấy trên màn hình: chưa có command nào gọi `open_image` với bộ giải mã và render thật (T-P11-15); test dùng N02/N17 bản CPU.
- `literaw-raw` đọc thêm `lens.makernotes.Lens` của LibRaw (Canon, Olympus đời cũ) và tag Panasonic 0x0051 trong JPEG nhúng của RW2 (LibRaw bỏ qua). Đúng/tổng trước → sau: canon 8 → 16/17, panasonic 0 → 8/15; olympus 1/20, nikon 4/18, sony 10/14, fuji 14/14, dng 2/7 không đổi.
- 50 cặp còn trượt. **21** vẫn thiếu tên: Nikon 13 và Pentax 4 chỉ có mã số, Olympus E-3/E-410, Sony A700, Canon 30D (LensID 0x1032) cũng vậy; cần bảng mã → tên có giấy phép dùng được. 29 cặp còn lại có tên nhưng khác cách ghi của DB (chủ yếu "OLYMPUS M.12mm F2.0" ↔ "M.Zuiko Digital ED 12mm f/2.0", "Asph. Mega OIS" thiếu ở EXIF, hãng "OM Digital") và phải sửa ở `matcher.rs`.

Ghi chú tên lens theo hãng (`matcher.rs`; CHG-0061 Approved):
- LENS-SET trước → sau: toàn bộ 55/105 → 82/105 (78,1 %), có tên 82/84 (97,6 %), chỉ có mã số 21 (0 đoán), sai 0/139 → 0/139. Theo nhóm: olympus 1 → 17/20, panasonic 8 → 15/15, sony 10 → 12/14, nikon 4 → 5/18, dng 2 → 3/7; canon 16/17 và fuji 14/14 không đổi.
- **Giới hạn kiểm chứng:** các quy tắc bỏ/chuẩn hóa từ hãng trong `matcher.rs` được chỉnh trực tiếp trên LENS-SET và chưa được kiểm chứng trên bộ RAW độc lập.
- Quy tắc mới: "M.Zuiko" là hai từ; EXIF được thiếu các từ hãng hay bỏ (Olympus "Zuiko Digital ED/Pro/EZ", Panasonic "Asph./Mega/Power OIS", Nikon "AF-S Nikkor", Minolta "AF", mã đặt hàng Sony "(SAL…)") khi mount khớp; tiêu cự và khẩu độ vẫn phải bằng nhau, số đời (II, III) không được thiếu. "OM Digital" là "OM Digital Solutions". Máy ống liền ghi tên lens chỉ gồm tiêu cự và khẩu độ (Leica Q) dùng lens của máy.
- Hai tệp có tên vẫn trượt: E-450 ("OLYMPUS 14-42mm Lens", không ghi khẩu độ) và NEX-6 ("E 60mm F2.8" cho lens Sigma, tên không nói hãng).
- DB đi kèm, 391 lens của 5 hãng, tên bỏ bớt từ: ra lens khác 2 → 0 (Lumix G Vario 45-200 và 100-300 đời I từng khớp đời II).
- Thử bỏ từng lens khỏi DB rồi hỏi lại tên của nó (1 057 lens, script không giữ lại): đoán ra lens khác 65 → 68. Ba ca thêm: Minolta AF và Sony 50mm f/1.4 nhận lẫn nhau, Olympus 14-42mm nhận bản EZ. DB hiện có đủ các bản này nên không xảy ra. 65 ca cũ là điểm yếu có sẵn của điểm Jaccard khi DB thiếu đúng lens.

Ghi chú T-P10-14 (LENS-SET):
- Nguồn: `testdata/optics/lens_set.csv`, 140 tệp (20 × 7 nhóm, ~2,5 GB), mỗi tệp có liên kết CC0 1.0 trong danh mục raw.pixls.us ngày 2026-12-24. Không commit RAW; tải bằng `tools/fetch-testdata/lens_set.py` (kiểm sha256) vào `~/literaw-samples/pixls`. DB lensfun v0.3.4 (CC-BY-SA) cũng chỉ tải về, ghim sha256.
- Nhãn lens: tag trong bản exiv2 do raw.pixls.us công bố (cột `lens_source`), không qua LibRaw hay matcher. `db_lens` tra tay trong XML và chốt trước lần chạy matcher đầu tiên. Loại nhãn không chỉ đúng một lens (ID Sony/Canon dùng chung, "A Series Lens", 24-70mm…), DNG không ra thẳng từ máy, tệp > 65 MB; mỗi nhãn một tệp, ưu tiên thân máy G2 (P03), rồi máy có trong DB, rồi tệp nhỏ.
- `pair_in_db = yes`: máy và lens đều có trong DB, crop hiệu chuẩn dùng được. Đúng/tổng theo nhóm: fuji 14/14, sony 10/14, canon 8/17, nikon 4/18, dng 2/7, panasonic 0/15, olympus 0/20.
- 67 cặp trượt: **51** vì `literaw-raw` không trả tên lens (`meta.rs` chỉ đọc EXIF `LensModel` và `lens.Lens`, chưa đọc `lens.makernotes`/LensID: Canon, Nikon, Panasonic, Olympus, Pentax cũ); **14** vì tên EXIF khác tên DB ("OLYMPUS M.12mm F2.0" ↔ "M.Zuiko Digital ED 12mm f/2.0", "LUMIX G 20/F1.7" thiếu `mm`); **2** vì LibRaw trả hãng "OM Digital" còn DB ghi "OM Digital Solutions". Sửa ở `literaw-raw` (P01) và `matcher.rs`, ngoài `Files` của task này; cần task mới.
- LibRaw 0.22.3 không mở được Sony ILCE-7M5 (`file_unsupported`): tệp vẫn nằm trong bộ, không tính vào mẫu số tỉ lệ sai.
- Dùng lại cho G2 (T-P03-19), cột `g2`, 65 tệp: RAF X-Trans 4 (X-T3, X-T4, X-H2, X-T50), RAF GFX 4 (50R, 50S, 50S II, 100S II), ARW 3 (A7 III, A7 IV, A7R V), NEF 2 (Z6 II, Z8), RW2 20, ORF 20, DNG Leica 6, DNG iPhone 6. Thiếu CR3 R5/R6 II: raw.pixls.us có tệp CC0 nhưng không có nhãn lens nên không vào LENS-SET; T-P03-19 lấy thêm. Mới kiểm đọc metadata, chưa giải mã mosaic.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Nạp DB · tìm profile | ≤ 300 ms · ≤ 5 ms | 46 ms (DB v0.3.4) · 4,3 µs (DB tổng hợp 400 lens) | WSL dev, không phải Tier B | Chưa kết luận |
| N02 @L0 (A/B/C) | 1 / 3 / 8 ms | | | |
| N17 @L2 | 0,4 / 1 / 3 ms | | | |
| N17 export 24MP Lanczos-3 + TCA | 25 / 60 / 180 ms | | | |
| Kéo slider → frame p95 | 16 / 33 / 60 ms | | | |
| Hình học · round-trip | < 0,3 px · < 0,01 px | | | |
| Khớp lens | ≥ 80 % đúng (có tên) · ≤ 2 % sai | có tên 97,6 % (82/84) · chỉ có mã số 21 · toàn bộ 78,1 % (82/105) · sai 0 % (0/139) | Linux, lensfun DB v0.3.4 | Có (CHG-0061) · Có |

## 3. Golden/Ảnh
- TC-GOLD-GEO-001, TC-GOLD-OPT-001 — người duyệt Imaging: ___
- **V-P10-Q01** (Spike S-P10-1 / `T-P10-18`, chuẩn hóa bán kính `R_n`/`R_n_vig` trên 5 ống kính FF/APS-C/MFT): kết luận **chưa chốt — thiếu ảnh lưới thật**. Công cụ `tools/ref/lens_grid_verify.py` (stdlib, clean-room) đã sẵn sàng: `check lenses.json` khử méo góc lưới đo được bằng `R_n` rồi khớp homography (RMS < 0,3 px), chia flat-field cho V(r) bằng `R_n_vig` (lệch ≤ 1 %), so với 2 quy ước sai (nửa cạnh ngắn / nửa đường chéo khung camera). TC-UNIT-OPT-002 kịch bản tổng hợp 5 ống kính (FF ×2, APS-C ×2 gồm 1 hiệu chuẩn FF, MFT 4:3) `selftest` **PASS**: công thức spec RMS 0,067–0,077 px, vignette 0,27–0,33 %; mỗi quy ước sai FAIL (4,5–40 px hoặc 26–911 %). Kịch bản tổng hợp chỉ chứng minh công cụ phân biệt được; xác minh hộp đen cần chạy `check` trên 5 ảnh lưới + flat-field thật. Người duyệt Imaging + Legal: ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en `edit.crop.*`, `edit.optics.*` mới  - [ ] tooltip  - [ ] guide `07-ong-kinh-va-cat`  - [ ] ghi công lensfun DB trong About (Legal, `V-P10-Q03`)  - [ ] crop điều khiển được bằng bàn phím (U-spec)

## 5. Hiến chương
- [ ] Điều 3, 4.1, 4.2, 4.3, 4.4, 8.1 (DB CC-BY-SA tách rời), 9 (clean-room), 10, 12.1 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Mọi câu hỏi mở Q-P10-01…09 đã đóng (CHG-0019, 2026-12-19). Hạng mục xác minh trước khi phát hành:
  - **V-P10-Q01** (`T-P10-18` / S-P10-1): xác minh hộp đen công thức chuẩn hóa bán kính `R_n`/`R_n_vig` trên ảnh lưới thật 5 ống kính (FF/APS-C/MFT) trước khi chốt `T-P10-07`.
  - **V-P10-Q03** (`T-P10-17`): ADR clean-room lensfun + DB tách rời (đề xuất) và tệp ghi công CC-BY-SA 3.0 (`resources/lensfun-db/ATTRIBUTION.md` + About) do Legal + Tech Lead ký. Trạng thái (T-P10-17): đã có `ADR-015` (đề xuất), `CHG-0059`/`CHG-0060` (Review), `pnpm i18n:check` 0 lỗi, `pnpm test` 493/493; **chờ Legal + Tech Lead ký**. Người ký: ___
  - **V-P10-Q06**: UX rà soát cảm giác slider phối cảnh (`PERSPECTIVE_MAX_DEG = 30°`, `DEFAULT_F35_MM = 28 mm`) trước khi bật cờ tính năng `geom.perspective`.
  - Follow-up: CHG nhỏ tương thích ngược bổ sung `outOfBounds?: boolean` cho `dev://render-state` (F04/P02); `defringe` dọc trục (FR-055), DNG opcode list và `perspective.aspect` (FR-059) hoãn v1.1.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Imaging: ___  Legal: ___  PM: ___

Ghi chú T-P10-09 (câu hỏi mở):
- `fit_crop` trả khung lớn nhất đúng tỉ lệ (theo AC-P10-08), kể cả khi crop hiện tại nhỏ hơn; nếu "Giới hạn trong ảnh" chỉ được co crop của người dùng thì cần CHG.
- `GeomFitCropRequest` chỉ có `sessionId`, `aspect`: để gộp một patch, UI cần crop tính theo tham số nguồn *mới* — chốt khi đăng ký command (thêm patch vào request).
- `geom_fit_crop` đã đăng ký thành command theo phiên (T-P10-19), UI chưa gọi; `straighten_from_line` chưa có IPC trong contract.
- Dung sai biên của `fit_crop` là 1e-6 px (chặt hơn 0,5 px của plan §2.9) để N17 không bật `out_of_bounds`.

## T-P10-19 — Command theo phiên và khung P (PR #652)

| TC | Kết quả | Chạy bằng |
|---|---|---|
| TC-UNIT-GEO-001 | Pass: 4 lần quay 90° về như cũ, mỗi lần một bước undo | `cargo test -p literaw-app --test geom_ipc` |
| TC-UNIT-GEO-003 | Pass: khung `geom_fit_crop` (θ = 10°) có 4 góc nằm trong ảnh | như trên |
| TC-UNIT-VIEW-013 (phần core) | Pass: `geom_set_uncropped` cho khung kích thước P, tắt thì về khung đã crop, params không đổi | như trên |

- Chưa mã UI nào gọi ba command này (T-U03-14). Chưa kiểm trong cửa sổ app thật; test chạy DNG 64×48 qua webview giả, đường CPU.
- `geom_set_uncropped` là command mới ngoài `05_API_CONTRACTS`. Cờ này đặt theo phiên; khung Before vẫn là khung đã crop.
- `dev://preview-frame` không đánh dấu khung chưa crop: UI phải tự suy ra từ lời gọi của mình.

## T-P10-20 — Vignette RAW trước demosaic (CHG-0095)

| TC | Kết quả | Chạy bằng |
|---|---|---|
| TC-UNIT-GEO-005, TC-GOLD-OPT-001 (tích hợp N02) | Pass trên CFA Bayer 1040×520 và DNG 64×48 qua LibRaw. Hệ số mặc định làm phẳng góc theo tham chiếu CPU, giữ tâm trong 1 mã 8-bit và giữ mặt nạ clip N01 khi gain đẩy CFA vượt white. Trước khi nối, góc preview có mã 93 ở cả hai trạng thái bật/tắt. Kiểm mức 0/50/100, tắt lens, đổi profile, thiếu profile và bật lại ở đúng generation settled. | `cargo test -p literaw-core --test develop_chain vignette_demosaic_keeps_n01_clipping_and_source_coordinates -- --nocapture` và `cargo test -p literaw-app --test open_image_ipc -- --nocapture` |
| TC-INT-PIPE-010 (preview L2 và PNG từ export thật) | Pass trên WSL. Box tuyến tính từ PNG sRGB 8-bit, tắt sharpen đầu ra. Preview CPU mặc định đạt ΔE00 p95 0,2489, mean 0,2071 và SSIM 0,99585. Thêm EV +0,75 đạt p95 0,2208, mean 0,1700 và SSIM 0,99593. Preview GPU llvmpipe ở mức vignette 50 đạt p95 0,6618, mean 0,3573 và SSIM 0,99807, sau đó chuyển CPU khi mất thiết bị. Export lại từ sidecar phiên đã đóng khớp từng byte pixel. | `cargo test -p literaw-app --test open_image_ipc -- --nocapture` (11 pass) |
| TC-INT-PIPE-010 (biên tile) | Pass trên CFA tổng hợp 1040×520 với N02 và exposure. `DevelopTileSource` + `TileExporter` trên llvmpipe cho sRGB 16-bit khớp 0 LSB giữa tile 512², 1024² và toàn khung, kể cả tại biên tile. | `cargo test -p literaw-core --test develop_chain vignette_demosaic_keeps_n01_clipping_and_source_coordinates -- --nocapture` |

N02 chạy trên CPU trước seed mà cả hai backend preview sử dụng. Các số đo trên áp dụng cho fixture và adapter đã nêu. Bộ golden ảnh máy thật và đối chiếu phần cứng Windows vẫn chờ kiểm chứng.

## T-P10-21 — TCA tự động trong GeomMap chung (CHG-0095)

| TC | Kết quả | Chạy bằng |
|---|---|---|
| TC-INT-GEO-001, TC-GOLD-OPT-001 (phân giải hệ số) | Pass: profile có TCA thì dùng profile; `lens.ca = false` / `lens.enable = false` không ước lượng; không có profile thì chỉ R/B dịch, G giữ nguyên | `cargo test -p literaw-core --test develop_chain auto_tca` |
| TC-GOLD-OPT-001 (viền qua export thật) | Pass trên DNG Bayer 640×480 tổng hợp, cạnh mềm, k = 1,0016/0,9984 (và đảo lại): tổng sai khác RGB 8-bit so với ảnh không TCA giảm 335721 → 65051 (81 %). Với cạnh gắt (chu kỳ 64 px) chỉ giảm 23 %, kể cả khi dùng k đúng (36 %): demosaic N04 chạy trước khi sửa TCA (spec §Rủi ro) | `cargo test -p literaw-app --test open_image_ipc auto_tca -- --nocapture` |
| TC-INT-PIPE-010 (preview L2 và export thật) | Pass, preview CPU và GPU llvmpipe: ΔE00 p95 ≤ 0,62, SSIM ≥ 0,9999, cả sau xoay 90° + crop giữa; đổi sang L1 vẫn có hiệu chỉnh; tắt CA/lens cho khung và export không hiệu chỉnh | như trên |

Chưa đo: 10 ảnh G4 thật có viền, GPU thật, thời gian ước lượng trên ảnh 24 MP (chạy một lần trên luồng render trước khung đầu). Ảnh gần như không có cạnh vẫn có thể nhận k tùy ý trong ±0,002 (bộ ước lượng T-P10-13).
