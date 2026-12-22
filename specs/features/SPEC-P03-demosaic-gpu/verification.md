---
id: VER-P03
spec: SPEC-P03
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-P03

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-P03-01 | REQ-P03-01 | TC-UNIT-DEMOS-001 | Đạt (GPU trên llvmpipe) | `cargo test -p literaw-core` (`normalize_bayer_and_xtrans_64x64`, `normalize_guards_and_errors`, `normalize_tile_matches_norm_mosaic_sample`); `cargo test -p literaw-gpu --test demosaic_n01` (`n01_gpu_matches_cpu`: 0 ulp Bayer/X-Trans, cả ảnh và tile halo 24; `n01_gpu_degenerate_range_and_tiny_image`) |
| AC-P03-02 | REQ-P03-02 | TC-UNIT-DEMOS-002 | Chưa chạy | |
| AC-P03-03 | REQ-P03-03..05, -18 | TC-GOLD-DEMOS-001, -002 | Một phần (002 M1/M3 proxy tổng hợp Đạt) | `cargo test -p literaw-core --test demosaic_markesteijn` (`m1_cpsnr_synthetic`: 35.14 / 35.15 dB; `m3_cpsnr_synthetic`: 42.79 / 42.82 dB, Δ = +7.66 / +7.67 dB ≥ +0.5 dB, X-Trans pha 0/3; GT-24 chờ T-P03-03) |
| AC-P03-04 | REQ-P03-18 | TC-GOLD-DEMOS-003 | Một phần (M1/M3 maze & false color tổng hợp Đạt) | `cargo test -p literaw-core --test demosaic_markesteijn` (`m1_maze_synthetic`: 1.00–1.10 ≤ 2.0; `m3_maze_synthetic`: 1.01–1.11 ≤ 1.5, ISO 100/3200/12800; `m1_false_color_report` sau median §3.5: edge 0.94–0.95 ≤ 2.0; `m3_false_color_synthetic`: edge 0.22 ≤ 1.5, Siemens star 1.40–1.41 ≤ 1.5; RCD/HQ zipper chờ T-P03-07/-15) |
| AC-P03-05 | REQ-P03-07, -13 | TC-INT-PIPE-001, TC-INT-PIPE-002 | Một phần (002 M1 và M3 Đạt trên SYN-CHART, llvmpipe) | `cargo test -p literaw-gpu --test demosaic_mk1` (`m1_gpu_matches_cpu`, 5 chart 192² × 2 pha X-Trans, mọi pixel, không mask cạnh, không nới adapter: mean ≤ 0.034, p95 ≤ 0.067, p99 ≤ 0.28; max 22.5 ở < 1% pixel, nghi do so ngưỡng đồng nhất lật hướng chọn (plan §9), chưa phân tích; G2 và adapter A/D chưa chạy; 001 chờ T-P03-08); `cargo test -p literaw-gpu --test demosaic_mk3` (`m3_hypotheses_match_cpu`, parity trung gian T-P03-13: 8 giả thuyết, green sau từng lượt 1/2/3 và RGB cuối, 4 chart 256², mọi pixel lõi: max abs ≤ 2.4e-7 so với ngưỡng 1e-4, đo với đích `dirs` f32; `m3_gpu_matches_cpu`, T-P03-14: ảnh ra M3 với `dirs` f16, 5 chart 192² × 2 pha X-Trans, mọi pixel, không mask cạnh, không nới adapter: mean ≤ 0.026, p95 ≤ 0.064, p99 ≤ 0.55; max 5.45 ở < 1% pixel, chưa phân tích) |
| AC-P03-06 | REQ-P03-13 | TC-INT-PIPE-019, TC-INT-PIPE-012 | Một phần (019 M3 CPU, M1/M3 GPU Đạt) | `cargo test -p literaw-core --test demosaic_markesteijn` (`m3_no_nan_on_extremes`: 0 NaN/Inf trên toàn 0 / toàn 1 / checkerboard 10.0); `cargo test -p literaw-gpu --test demosaic_mk1` (`m1_gpu_extremes_finite_and_deterministic`: 0 NaN/Inf ở đầu ra với toàn 0 / toàn 65535 / checkerboard 0–65535, hai lần chạy bit-identical, llvmpipe); `--test demosaic_mk3` (`m3_gpu_extremes_finite_and_deterministic`: như trên cho M3); RCD GPU chờ T-P03-08 |
| AC-P03-07 | REQ-P03-10, -11 | TC-INT-PIPE-009, TC-UNIT-PIPE-004, TC-UNIT-DEMOS-003 | Một phần (UNIT + M3 CPU/GPU tile Đạt trên mosaic tổng hợp) | `cargo test -p literaw-core` (`tile_plan_covers_roi_without_overlap`, `tile_plan_special_cases`, `reflect_preserves_phase_bayer`, `reflect_preserves_phase_xtrans`, `reflect_boundary_examples`; `m3_tile_core_bit_identical` halo=24 bit-identical); `cargo test -p literaw-gpu --test demosaic_mk3` (`m3_tile_core_bit_identical_40mp`, llvmpipe: mosaic nhiễu trắng 7728×5152, hai vùng 700×600 ở góc trên-trái và dưới-phải, ghép tile 512² halo 24 vs một tile duy nhất: 0 px lệch nên ΔE00 = 0; đối chứng halo 12: 1 036 px lệch); RAF 40MP thật, cả khung 40MP và RCD 61MP chưa chạy (testdata, T-P03-08) |
| AC-P03-08 | REQ-P03-08, -09 | TC-UNIT-DEMOS-004 | Đạt | `cargo test -p literaw-core` (`resolve_table`, `key_ext_layout`) |
| AC-P03-09 | REQ-P03-06 | TC-PERF-DEMOS-001, TC-INT-PIPE-010 | Một phần (UNIT-008 CPU + shader Đạt; PERF-001 và INT-010 chưa) | `cargo test -p literaw-core halfsize` (`xtrans_every_phase_has_5g_2r_2b_blocks`, `invalid_pattern_is_err`, `bayer_block_average_and_floor_size`, `short_buffer_is_err`, `halfsize_wgsl_validates_with_naga`); GPU dispatch + parity chưa nối vào `literaw-gpu` (ngoài Files T-P03-06); INT-010 chờ T-P03-08 |
| AC-P03-10 | REQ-P03-12 | TC-PERF-DEMOS-002 | Chưa chạy | |
| AC-P03-11 | REQ-P03-14, -15 | TC-UNIT-DEMOS-005, TC-INT-PIPE-015 | Chưa chạy | |
| AC-P03-12 | REQ-P03-16 | TC-UNIT-DEMOS-006 | Chưa chạy | |
| AC-P03-13 | REQ-P03-07 | TC-INT-PIPE-016, TC-INT-PIPE-017 | Chưa chạy | |
| AC-P03-14 | §5 | TC-PERF-DEMOS-003, -004 | Chưa chạy | |
| (contract) | REQ-P03-08 | TC-UNIT-DEMOS-007…010 | Một phần (007, 008 (half-size), 009, 010 Đạt) | `cargo test -p literaw-core` (`uniform_sizes`, `uniform_offsets_match_naga`; 008: `xtrans_every_phase_has_5g_2r_2b_blocks`, `invalid_pattern_is_err`; 009: `tables_taps_point_to_expected_colors`, `tables_m3_taps_point_to_expected_colors`, `tables_reject_invalid`; 010: `median9_matches_sorted_proptest`, `median9_zero_one_principle`, `median_chroma_removes_impulse_and_preserves_green`, `falsecolor_wgsl_validates_with_naga`) |

## 2. Ngân sách
| Chỉ số | Mục tiêu (A / B / C) | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| N01 24MP | 0.5 / 1.5 / 6 ms | p95 41.2 ms (wall-clock, gồm tạo texture + submit) | llvmpipe WSL (không phải Tier A/B/C) | Chưa đánh giá |
| Half-size Bayer 24MP | 1 / 3 / 10 ms | | | |
| Half-size X-Trans 26MP | 1.5 / 4 / 15 ms | | | |
| Upload 24MP | 5 / 8 / 25 ms | p95 21.8 ms (wall-clock) | llvmpipe WSL (không phải Tier A/B/C) | Chưa đánh giá |
| RCD 24MP | 8 / 20 / 80 ms | | | |
| HQ-Bayer 24MP | 25 / 60 / 250 ms | | | |
| M1 26MP | 25 / 60 / 250 ms | | | |
| M3 26MP | 90 / 250 / 1 200 ms | | | |
| ROI 512² settled | 3 / 8 / 30 ms | | | |
| Zoom 100% tile đầu e2e | — / ≤ 200 ms / — | | | |
| CPU RCD 24MP / M3 26MP | — / 1.2 s, 6 s / 3 s, 15 s | | | |
| VRAM tạm/tile | ≤ 48 MB (Bayer 1024²) · ≤ 36 MB (X-Trans 512²) | | | |

## 3. Golden/Ảnh
- T-P03-02: công cụ đo đã có self-test (`cargo test -p literaw-testkit -p golden-gen`); chưa TC-GOLD nào chạy (chờ T-P03-03/-07). Black bias (Q-P03-11) chưa đo vì N01 chưa có (T-P03-04).
- Bảng hiệu chỉnh CPSNR (T-P03-07, -10, -12, -15) — ngưỡng tạm → ngưỡng chốt (Imaging ký): ___
- CPSNR GT-24: RCD ___ dB · HQ ___ dB · M1 ___ dB · M3 ___ dB
- T-P03-10 (M1 CPU, proxy tổng hợp 128² sin band-limited, chưa GT-24) — hệ số hiệu chỉnh bậc 2 κ của giả thuyết green (plan §3.4 bước 2); false color đo **trước** median §3.5 (slanted edge 5° / Siemens star 16 nan, r ≥ n/4):

  | κ | CPSNR proxy (dB) | false color edge / star | ghi chú |
  |---|---|---|---|
  | **½ (plan, chọn)** | **35.13** | **2.27 / 6.63** | maze 1.00–1.10 |
  | ab/(2s²) (khớp bậc 2) | 52.66 | 3.33 / 14.14 | |
  | ¼ | 38.21 | — | |
  | 0 | 45.18 | — | |

  Proxy mượt thiên về κ nhỏ, chart cạnh thiên về κ = ½; giữ ½ theo plan, hiệu chỉnh lại trên GT-24 (T-P03-03) trước khi chốt ngưỡng.
- T-P03-12 (M3 CPU + false-color median §3.5, proxy tổng hợp 128² sin band-limited, chưa GT-24): 8 giả thuyết (4 hướng gần `κ = ½` + 4 hướng rộng 4-tap Lagrange) + 2 lượt tinh chỉnh green dùng chênh màu `G − C` của 2 green gần nhất theo hướng + median chênh màu 3×3 (`falsecolor.rs` / `falsecolor.wgsl`):
  - CPSNR proxy: M1 35.14 / 35.15 dB → **M3 42.79 / 42.82 dB** (Δ = **+7.66 / +7.67 dB** ≥ +0.5 dB).
  - False color sau median §3.5: M1 edge 0.94–0.95 / star 3.47–3.52; **M3 edge 0.22 / star 1.40–1.41** (cả hai ≤ 1.5).
  - Maze 256² (ISO 100/3200/12800): M3 **1.01–1.11** (≤ 1.5). Tile lõi halo=24 bit-identical (`m3_tile_core_bit_identical`).
- Artefact: false color M1 0.94–0.95 (edge) / M3 0.22 (edge), 1.40–1.41 (star) · zipper ___ · maze M1 1.00–1.10 (T-P03-10, tổng hợp 256²) / M3 1.01–1.11 (T-P03-12, tổng hợp 256²)
- Black bias do kẹp âm N01 (Q-P03-11): ___
- Golden G2 mới (danh sách + người duyệt): ___
- Báo cáo oracle LibRaw (tham khảo): ___

## 4. i18n / Tooltip / Guide / A11y
- [x] `edit.detail.demosaic_method` + option keys vi/en  - [x] tooltip 4 trường  - [x] mục guide `03-chinh-sua-co-ban#chi-tiet-quang-hoc`  - [ ] dropdown bàn phím (U03)

## 5. Hiến chương
- [ ] Điều 3 (bench + baseline)  - [ ] 4.1–4.4 (f32, CPU ref, không clip trên, golden duyệt)  - [ ] 8.2/9.1 (clean-room: mục "Nguồn tham khảo" ở mọi PR thuật toán; không GPL trong cây phụ thuộc)  - [ ] 10.1  - [ ] 12.1

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-P03-01…12; CHG đề xuất (T-P03-22): HL ở N04, enum `amaze`→`hq`, P01 LinearRaw.
- **Câu hỏi mở (T-P03-11): halo M1 = 12 px thiếu 1 px so với REQ-P03-11.** Bán kính phụ thuộc M1 = median 1 + chọn 2 + đồng nhất 1 + đạo hàm 1 + R/B 2 + tap green 6 (`same_color_step` tối đa = 6) = **13 px**. Đo trên CPU ref, nhiễu trắng 96², lõi 6², 40 seed: halo 12 lệch 1–20 / 7 056 px ở 34/40 seed; halo 13 lệch 0. Lỗi có sẵn ở `HALO_M1` (T-P03-10) và spec Approved nên không sửa ở task này; cần CHG nâng halo M1 trước khi nối tile ở T-P03-09b.
- **Lưu ý cho T-P03-09b (từ T-P03-14):** `Markesteijn` chưa có đường M3 trong `demosaic.rs` (ngoài `Files` của T-P03-14); thứ tự pass mẫu là `Mk3::run` trong `tests/demosaic_mk3.rs`. Tạo pipeline green/RB cho mỗi lô 2 hướng bằng hằng `dir_base` = 0, 2, 4, 6 và `green` 2 layer (bit-identical với chạy 8 hướng: `m3_direction_batches_are_bit_identical`). VRAM tính tay, chưa đo: 116 B/px ≈ 36.4 MB/tile 560² khi ảnh ra là `rgba16float` (sau `finalize`), 124 B/px ≈ 38.9 MB nếu giữ `rgba32float` như `encode_m1` hiện nay, tức vượt 36 MB (spec §5).
- **Lưu ý cho T-P03-14 (từ T-P03-13), đã xử lý:**
  - `dirs` là `rgba16float` (plan §4) nên giá trị lưu thật có thêm sai số làm tròn f16 (tới 2.4e-4 ở [0.5, 1)); vì vậy `mk_green_refine` lấy chênh màu từ `green` f32, không đọc `dirs`, và `mk_rb_dirs` chỉ chạy một lần sau lượt cuối.
  - VRAM ước tính nếu cấp phát đủ 8 hướng cùng lúc (tính tay, chưa đo): m 4 + green 2 × 32 + dirs 64 + cờ/đếm 8 + rgb32 16 + out16 8 = 164 B/px → ≈ 51 MB/tile 560², vượt 36 MB (spec §5). Chạy bước green theo lô 2 hướng (green 2 × 8) đưa về 116 B/px ≈ 36 MB, đúng bảng plan §4.1.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Imaging: ___  PM: ___

## 8. Hạng mục đóng từ câu hỏi mở (2026-12-17)
- [ ] Legal ký quy trình clean-room RCD + HQ (Menon 2007); mọi PR thuật toán có "Nguồn tham khảo" (Q-P03-01/-02)
- [ ] Alias `amaze`→`hq` khi nạp sidecar có test migration (Q-P03-01)
- [ ] GT-24 chỉ ảnh tự chụp/CC0, license ghi đủ trong testdata (Q-P03-10)
- [ ] Black bias N01 đo ở T-P03-02, báo trong §3 (Q-P03-11)
