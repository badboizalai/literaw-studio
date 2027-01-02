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
| AC-P03-02 | REQ-P03-02 | TC-UNIT-DEMOS-002 | Một phần (CPU: half-size, RCD, HQ, M1, M3 Đạt; finalize GPU parity Đạt) | `cargo test -p literaw-core` (`finalize_removes_wb_and_marks_clip`; HQ: `hq_flat_is_preserved`); `cargo test -p literaw-gpu --test demosaic_finalize` (`finalize_gpu_matches_cpu`, RCD RGGB 96²: bit clip trùng, rgb lệch ≤ 0,1 %) |
| AC-P03-03 | REQ-P03-03..05, -18 | TC-GOLD-DEMOS-001, -002 | Một phần (001 RCD và 002 M1/M3 Đạt trên proxy tổng hợp; **001 HQ chưa kết luận: thắng RCD trên chart, thua trên ảnh màu mượt**, §6; GT-24 chưa chạy, ngưỡng chưa đóng băng) | `cargo test -p literaw-core --test demosaic_gt` (`rcd_cpsnr_synthetic`: 52.65–52.71 dB ≥ 38.0 dB, 4 pha Bayer; `hq_beats_rcd_synthetic`: HQ − RCD trung bình 6 ảnh tổng hợp +3.01 dB, từng ảnh ở §3); `cargo test -p literaw-core --test demosaic_markesteijn` (`m1_cpsnr_synthetic`: 35.14 / 35.15 dB; `m3_cpsnr_synthetic`: 42.79 / 42.82 dB, Δ = +7.66 / +7.67 dB ≥ +0.5 dB, X-Trans pha 0/3; GT-24 chờ T-P03-03) |
| AC-P03-04 | REQ-P03-18 | TC-GOLD-DEMOS-003 | Một phần (M1/M3 maze & false color, RCD zipper và cạnh nghiêng Đạt; HQ zipper và cạnh nghiêng Đạt; **RCD và HQ false color Siemens star / zone plate KHÔNG đạt**, §6) | `cargo test -p literaw-core --test demosaic_gt` (`rcd_artefacts_synthetic`, RCD 4 pha: false color edge 1.54–1.57 ≤ 2.0, Siemens star 8.92–8.95 và zone plate 7.87 > 2.0; zipper 0.0000 / 0.0005 / 0.0094 ≤ 0.02); `cargo test -p literaw-core --test demosaic_markesteijn` (`m1_maze_synthetic`: 1.00–1.10 ≤ 2.0; `m3_maze_synthetic`: 1.01–1.11 ≤ 1.5, ISO 100/3200/12800; `m1_false_color_report` sau median §3.5: edge 0.94–0.95 ≤ 2.0; `m3_false_color_synthetic`: edge 0.22 ≤ 1.5, Siemens star 1.40–1.41 ≤ 1.5); `--test demosaic_gt` (`hq_artefacts_synthetic`, HQ 4 pha: false color edge 0.97–1.01 ≤ 1.5, Siemens star 8.48–8.49 và zone plate 4.81 > 1.5; zipper 0.0000 / 0.0147–0.0152 / 0.0025 ≤ 0.02) |
| AC-P03-05 | REQ-P03-07, -13 | TC-INT-PIPE-001, TC-INT-PIPE-002 | Một phần (001 RCD và HQ, 002 M1 và M3 Đạt trên SYN-CHART, llvmpipe và Windows RTX 5070 Ti DX12 FXC/DXC + Vulkan; nhánh sản phẩm `Markesteijn::encode_m3` bit-identical harness, `m3_product_path_bit_identical_to_harness`, T-P03-09b) | `cargo test -p literaw-gpu --test demosaic_rcd` (`rcd_gpu_matches_cpu`, 5 chart 192² × 4 pha Bayer, mọi pixel, không nới adapter: mean / p95 / p99 = 0.0000, max ≤ 0.0001); `cargo test -p literaw-gpu --test demosaic_mk1` (`m1_gpu_matches_cpu`, 5 chart 192² × 2 pha X-Trans, mọi pixel, không mask cạnh, không nới adapter: mean ≤ 0.034, p95 ≤ 0.067, p99 ≤ 0.28; max 22.5 ở < 1% pixel, nghi do so ngưỡng đồng nhất lật hướng chọn (plan §9), chưa phân tích; Windows RTX 5070 Ti DX12 FXC: 4/4 đạt, mean ≤ 0.0331, p95 ≤ 0.0667, p99 ≤ 0.2794; G2 và adapter A/D cho RCD/HQ chưa chạy); `--test demosaic_hq` (`hq_gpu_matches_cpu`, 5 chart 192² × 4 pha Bayer, mọi pixel, không nới adapter: mean / p95 / p99 = 0.0000, max ≤ 0.0001; lệch RGB tuyệt đối ≤ 2.4e-7); `cargo test -p literaw-gpu --test demosaic_mk3` (`m3_hypotheses_match_cpu`, parity trung gian T-P03-13: 8 giả thuyết, green sau từng lượt 1/2/3 và RGB cuối, 4 chart 256², mọi pixel lõi: max abs ≤ 2.4e-7 trên llvmpipe và ≤ 2.68e-7 trên Windows RTX 5070 Ti DX12 FXC/DXC & Vulkan so với ngưỡng 1e-4, đo với đích `dirs` f32; `m3_gpu_matches_cpu`, T-P03-14: ảnh ra M3 với `dirs` f16, 5 chart 192² × 2 pha X-Trans, mọi pixel, không mask cạnh, không nới adapter: mean ≤ 0.0256, p95 ≤ 0.0640, p99 ≤ 0.5440 trên cả DX12 FXC và Vulkan, max 5.45 ở < 1% pixel, chưa phân tích; `m3_compiles_and_runs_on_dx12_fxc` đạt sau khi bỏ chỉ mục động trên `vec2` ở `markesteijn.wgsl` vốn gây lỗi FXC `X3500`/`X3511` ở `mk_green_refine` và `mk_rb_dirs`); T-P03-19: `demosaic_g2` đạt trên hai mosaic tổng hợp 96² qua `demosaic_l0_gpu` trên cả 3 nhánh: Vulkan llvmpipe (Bayer mean ≤ 0.000002; X-Trans mean ≤ 0.01465, p95 ngoài cạnh ≤ 0.02287, p99 ≤ 0.03436), Windows DX12 WARP (Bayer mean ≤ 0.0000006; X-Trans mean ≤ 0.01465, p95 ngoài cạnh ≤ 0.02287, p99 ≤ 0.03436) và Windows RTX 5070 Ti DX12 FXC (Bayer mean ≤ 0.0000033, p95 ≤ 0.000008, p99 ≤ 0.000011; X-Trans mean ≤ 0.01465, p95 ngoài cạnh ≤ 0.02287, p99 ≤ 0.03436). Bộ 30 RAW G2 còn thiếu. |
| AC-P03-06 | REQ-P03-13 | TC-INT-PIPE-019, TC-INT-PIPE-012 | Một phần (019 RCD/HQ/M3 CPU, RCD/HQ/M1/M3 GPU Đạt; 012 RCD/HQ/M1/M3 GPU Đạt trên llvmpipe) | `cargo test -p literaw-core --test demosaic_gt` (`no_nan_on_extremes`, RCD và HQ: 0 NaN/Inf trên toàn 0 / toàn 1 / checkerboard và sọc 1 px biên độ 10.0 / nhiễu trắng, 4 pha, cả ảnh 1×1…36×34); `cargo test -p literaw-core --test demosaic_markesteijn` (`m3_no_nan_on_extremes`: 0 NaN/Inf trên toàn 0 / toàn 1 / checkerboard 10.0); `cargo test -p literaw-gpu --test demosaic_mk1` (`m1_gpu_extremes_finite_and_deterministic`: 0 NaN/Inf ở đầu ra với toàn 0 / toàn 65535 / checkerboard 0–65535, hai lần chạy bit-identical, llvmpipe); `--test demosaic_mk3` (`m3_gpu_extremes_finite_and_deterministic`: như trên cho M3); `--test demosaic_rcd` (`rcd_gpu_extremes_finite_and_deterministic`: 0 NaN/Inf, không âm ở đầu ra với toàn 0 / toàn 65535 / checkerboard 2 pha / sọc 1 px, hai lần chạy bit-identical, llvmpipe); `--test demosaic_hq` (`hq_gpu_extremes_finite_and_deterministic`: như RCD) |
| AC-P03-07 | REQ-P03-10, -11 | TC-INT-PIPE-009, TC-UNIT-PIPE-004, TC-UNIT-DEMOS-003 | Một phần (UNIT + RCD, HQ, M3 CPU/GPU tile Đạt trên mosaic tổng hợp) | `cargo test -p literaw-core` (`tile_plan_covers_roi_without_overlap`, `tile_plan_special_cases`, `reflect_preserves_phase_bayer`, `reflect_preserves_phase_xtrans`, `reflect_boundary_examples`; `m3_tile_core_bit_identical` halo=24 bit-identical; `tile_core_bit_identical` RCD halo=8 bit-identical, bán kính phụ thuộc thật 6 px: đối chứng halo 6 khớp, halo 5 lệch; HQ halo=16 bit-identical, bán kính phụ thuộc thật 10 px: đối chứng halo 10 khớp, halo 9 lệch); `cargo test -p literaw-gpu --test demosaic_mk3` (`m3_tile_core_bit_identical_40mp`, llvmpipe: mosaic nhiễu trắng 7728×5152, hai vùng 700×600 ở góc trên-trái và dưới-phải, ghép tile 512² halo 24 vs một tile duy nhất: 0 px lệch nên ΔE00 = 0; đối chứng halo 12: 1 036 px lệch); `--test demosaic_rcd` (`rcd_tile_core_bit_identical_61mp`, llvmpipe: mosaic nhiễu trắng 9504×6336, hai vùng 1300×1100 ở góc trên-trái và dưới-phải, ghép tile 1024² halo 8 vs một tile duy nhất: 0 px lệch nên ΔE00 = 0; đối chứng halo 5 có px lệch); `--test demosaic_hq` (`hq_tile_core_bit_identical_61mp`, llvmpipe: cùng mosaic và hai vùng như RCD, ghép tile 768² và 1024² halo 16 vs một tile duy nhất: 0 px lệch nên ΔE00 = 0; đối chứng halo 9 có px lệch); RAF 40MP và RAW 61MP thật, cả khung 40MP/61MP chưa chạy (testdata) |
| AC-P03-08 | REQ-P03-08, -09 | TC-UNIT-DEMOS-004 | Một phần (chuỗi qua span CPU Đạt, `Hq` chạy kernel HQ; key ext chưa được executor P02 truyền vào `cache_key`) | `cargo test -p literaw-core` (`resolve_table`, `key_ext_layout`, `auto_chain_over_spans`, `highlight_hook_and_key`). Với 4 luồng, bản cũ thiếu span ở lượt 21 của nhóm demosaic. Sau sửa, binary unit test chạy đủ 2 lượt toàn bộ và 28 lượt nhóm demosaic, đều đạt. Test hồi quy gọi N04 từ luồng thứ hai trong lúc thu span và vẫn kiểm tra đúng chuỗi 5 span cho mỗi CFA. |
| AC-P03-09 | REQ-P03-06 | TC-PERF-DEMOS-001, TC-INT-PIPE-010 | Một phần (UNIT-008 CPU + shader Đạt; PERF-001 và INT-010 chưa) | `cargo test -p literaw-core halfsize` (`xtrans_every_phase_has_5g_2r_2b_blocks`, `invalid_pattern_is_err`, `bayer_block_average_and_floor_size`, `short_buffer_is_err`, `halfsize_wgsl_validates_with_naga`); GPU dispatch + parity chưa nối vào `literaw-gpu` (ngoài Files T-P03-06 và T-P03-08); RCD GPU đã có (T-P03-08), INT-010 chờ nối half-size GPU |
| AC-P03-10 | REQ-P03-12 | TC-PERF-DEMOS-002 | Một phần (smoke GPU đạt trên llvmpipe) | `cargo test -p literaw-app --test zoom100 -- --nocapture` (2 đạt). Tile HQ 512² ở góc dưới phải của mosaic Bayer tổng hợp 6000×4000 đã nạp. Smoke kiểm tra halo H cộng thêm 8 px và vùng lõi RGBA16Float. Đã kiểm tra phủ ROI và cắt tile biên. WARP và mốc hiển thị e2e ≤ 200 ms trên Tier B chờ kiểm chứng. |
| AC-P03-11 | REQ-P03-14, -15 | TC-UNIT-DEMOS-005, TC-INT-PIPE-015 | Một phần (huỷ CPU giữa các pass, thang tile 1024→512→256, scheduler chuyển CPU với allocator giả lập Đạt; chưa có executor GPU N04 nên huỷ GPU, VRAM về pool, đếm byte VRAM và `dev://degraded` thật chưa kiểm) | `cargo test -p literaw-core` (`cancel_stops_within_one_pass`, `gpu_oom_falls_back_to_cpu`); `cargo test -p literaw-gpu` (`tile_ladder_shrinks_then_gives_up`, `tile_ladder_from_768_stops_at_min`: 768→384→256) |
| AC-P03-12 | REQ-P03-16 | TC-UNIT-DEMOS-006 | Đạt | `cargo test -p literaw-core` (`partial_and_unsupported_cfa`). Kiểm tra `partial=true` dùng chung bộ thu span, đạt trong các lượt chạy binary unit test với 4 luồng. |
| AC-P03-13 | REQ-P03-07 | TC-INT-PIPE-016, TC-INT-PIPE-017 | Một phần (016 DX12/Vulkan cùng GPU rời RTX 5070 Ti và 017 RCD/HQ/M1/M3 trên llvmpipe + DX12 WARP Đạt trên mosaic tổng hợp; GPU half-size chưa nối vào `demosaic_l0_gpu`) | `LITERAW_DEMOSAIC_LANE=llvmpipe` (WSL Vulkan): 1 passed; `LITERAW_DEMOSAIC_LANE=warp` (Windows DX12 WARP, 6.11 s): 1 passed; `LITERAW_DEMOSAIC_LANE=dx12-vulkan` (Windows NVIDIA GeForce RTX 5070 Ti PCI `0000:01:00.0`, DX12 FXC vs Vulkan, 9.19 s): 1 passed, TC-INT-PIPE-016 ΔE00 mean Bayer RCD 2.15e-6 / HQ 4.73e-8 / X-Trans M1 0.0 / M3 0.0 (đều ≤ 0.3). Job `golden-demosaic` chạy llvmpipe, WARP và DX12/Vulkan trên runner GPU khi được bật. |
| (golden §5) | REQ-P03-07 | TC-GOLD-DEMOS-004 | Một phần (proxy tổng hợp đạt trên llvmpipe, DX12 WARP và RTX 5070 Ti DX12; chờ bộ G2 và golden theo adapter-class được Imaging duyệt) | `demosaic_nightly` (llvmpipe, DX12 WARP, RTX 5070 Ti DX12): Bayer ΔE00 mean 0.00427, p95 0.00773, SSIM 1.000000; X-Trans ΔE00 mean 0.04068, p95 0.06576, SSIM 0.999996. |
| AC-P03-14 | §5 | TC-PERF-DEMOS-003, -004 | Một phần (khung bench + ngân sách có; số đo Tier A/B/C và gate 10% chưa) | `cargo bench -p literaw-gpu --bench demosaic -- --test`, `cargo bench -p literaw-core --bench demosaic_cpu -- --test` (smoke 1 mẫu trên llvmpipe: GPU/CPU chạy xong, số không dùng làm baseline); `bench/baselines/demosaic.json` baseline_ms = null |
| (contract) | REQ-P03-08 | TC-UNIT-DEMOS-007…010 | Một phần (007, 008 (half-size), 009, 010 Đạt) | `cargo test -p literaw-core` (`uniform_sizes`, `uniform_offsets_match_naga`; 008: `xtrans_every_phase_has_5g_2r_2b_blocks`, `invalid_pattern_is_err`; 009: `tables_taps_point_to_expected_colors`, `tables_m3_taps_point_to_expected_colors`, `tables_reject_invalid`; 010: `median9_matches_sorted_proptest`, `median9_zero_one_principle`, `median_chroma_removes_impulse_and_preserves_green`, `falsecolor_wgsl_validates_with_naga`) |
| CHG-0095 (T-P03-25) | REQ-P03-08, -09 | TC-UNIT-DEMOS-004, TC-INT-PIPE-010 | Đạt trên DNG Bayer và X-Trans tổng hợp 64×48 (khung settled CPU + GPU và export); khung `Interactive` theo REQ-P03-08b một phần, §6 | `cargo test -p literaw-app --test open_image_ipc n04_settled -- --nocapture` (`n04_settled_bayer_and_xtrans_follow_the_saved_and_live_edits`: đỏ trước khi nối vì khung settled không đổi theo `hl_reconstruct`), qua LibRaw, `dev_open_image` và `exp_start`, PNG sRGB 8-bit, L2 so với export thu box tuyến tính, kiểm cả preview CPU fallback và preview GPU (Vulkan/llvmpipe). ΔE00 p95/trung bình, SSIM — CPU preview: Bayer RCD opposed 0,3653/0,2117, 0,99982; HQ opposed 0,3582/0,2119, 0,99982; HQ off 0,3846/0,2176, 0,99981; HQ clip 0,3862/0,2170, 0,99980; X-Trans M1 opposed 0,3604/0,2028, 0,99984; M3 opposed 0,3729/0,2068, 0,99984; M3 off 0,4214/0,2239, 0,99983; M3 clip 0,3985/0,2209, 0,99981; GPU preview: Bayer RCD opposed 0,3803/0,2154, 0,99981; HQ opposed 0,3590/0,2138, 0,99981; HQ off 0,3935/0,2242, 0,99981; HQ clip 0,3867/0,2216, 0,99980; X-Trans M1 opposed 0,3604/0,2054, 0,99984; M3 opposed 0,3574/0,2045, 0,99985; M3 off 0,3971/0,2187, 0,99984; M3 clip 0,3971/0,2202, 0,99983. Method sai CFA cho cùng khung với method tương đương. Export lại từ sidecar trùng từng byte. `cargo test -p literaw-core --test develop_chain n04_`: khóa seed theo thuật toán đã giải quyết, H và N02. |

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
| ROI 512² settled | 3 / 8 / 30 ms | 34.35 ms GPU (1 mẫu smoke HQ) | llvmpipe WSL | Chưa đánh giá Tier A/B/C |
| Zoom 100% tile đầu e2e | — / ≤ 200 ms / — | | | |
| CPU RCD 24MP / M3 26MP | — / 1.2 s, 6 s / 3 s, 15 s | | | |
| VRAM tạm/tile | ≤ 48 MB (Bayer 1024²) · ≤ 36 MB (X-Trans 512²) | RCD 1040²: 36 B/px ≈ 38.9 MB (tính tay từ định dạng texture, chưa đo; cộng ảnh ra `rgba16float` của `finalize` là 44 B/px ≈ 47.6 MB); HQ kể cả ảnh ra `finalize`: 56 B/px ≈ 35.8 MB (800²), **62.4 MB (1056²) > 48 MB**, §6 (tính tay) | — | Chưa đánh giá |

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
- T-P03-07 (RCD CPU, proxy tổng hợp 128² sin band-limited, chưa GT-24; nền 0.40 thay 0.35 của proxy M1/M3 để GT ≥ 0 như đầu ra N01):
  - CPSNR proxy 4 pha Bayer: ×1 **52.65–52.71 dB** · ×2 43.41–43.46 dB · ×3 38.78–39.11 dB (×k = nhân tần số; ×2, ×3 chỉ báo cáo).
  - Hiệu chỉnh hằng số plan §3.2 (pha RGGB; mỗi hàng đổi một hằng số):

    | Biến thể | CPSNR ×1 / ×2 / ×3 (dB) | false color edge / star / zone |
    |---|---|---|
    | **plan: kẹp green ±25% (min–max), ε = 1e-5, hệ số bậc 2 ¼ (chọn)** | **52.67 / 43.45 / 38.79** | **1.54 / 8.95 / 7.87** |
    | kẹp ±0% | 52.73 / 43.60 / 38.81 | 1.52 / 8.92 / 8.10 |
    | kẹp ±50% | 52.66 / 43.42 / 38.83 | 1.54 / 8.95 / 7.75 |
    | kẹp `[0.75·min, 1.25·max]` | 52.65 / 43.36 / 38.88 | 1.69 / 9.19 / 7.67 |
    | không kẹp | 52.65 / 43.36 / 38.89 | 1.69 / 9.19 / 7.61 |
    | hệ số bậc 2 = 0 | 52.39 / 43.17 / 38.77 | 1.52 / 8.84 / 7.88 |
    | hệ số bậc 2 = 1 | 53.12 / 43.73 / 38.78 | 1.55 / 9.02 / 7.84 |
    | ε của trọng số = 1e-2 | 52.82 / 43.53 / 38.87 | 1.54 / 8.90 / 7.81 |

    Chênh lệch ≤ 0.45 dB nên giữ nguyên hằng số của plan; proxy không đủ phân biệt, hiệu chỉnh lại trên GT-24.
- T-P03-15 (HQ CPU, plan §3.3; ảnh tổng hợp 128², chưa GT-24; CPSNR dB trên 4 pha Bayer, bỏ viền 16 px):

  | Ảnh | HQ | RCD | HQ − RCD |
  |---|---|---|---|
  | màu mượt ×1 | 49.49–49.52 | 52.65–52.71 | ≈ −3.2 |
  | màu mượt ×2 | 39.33–39.37 | 43.41–43.46 | ≈ −4.1 |
  | màu mượt ×3 | 35.09–35.16 | 38.78–39.11 | ≈ −3.8 |
  | cạnh nghiêng 5° | 55.15–55.26 | 50.47–50.57 | ≈ +4.7 |
  | Siemens star 16 | 33.60 | 25.54 | +8.06 |
  | zone plate | 32.42 | 16.03 | +16.39 |
  | **trung bình** | | | **+3.01** |

  Tách từng bước (pha RGGB, đo tạm, không commit; CPSNR màu mượt ×1 / ×2 / ×3 · false color star / zone):

  | Biến thể | CPSNR (dB) | star / zone |
  |---|---|---|
  | **plan §3.3 (chọn)** | **49.50 / 39.37 / 35.13** | **8.48 / 4.81** |
  | bỏ median | 49.74 / 39.65 / 35.42 | 10.89 / 6.80 |
  | bỏ tinh chỉnh | 50.42 / 39.81 / 35.18 | 8.50 / 5.28 |
  | bỏ tinh chỉnh và median | 50.70 / 40.08 / 35.45 | 12.52 / 8.00 |
  | τ = 0 | 49.33 / 39.17 / 34.91 | 8.35 / 4.82 |
  | hướng lý tưởng (chọn theo GT) | chưa đo | 8.33 / 4.81 |
  | kẹp green ±25% (max − min) hai lân cận theo hướng | chưa đo | 4.95 / 6.38 |
- Artefact: false color RCD 1.54–1.57 (edge) / 8.92–8.95 (star) / 7.87 (zone plate, r ≤ n/4), M1 0.94–0.95 (edge) / M3 0.22 (edge), 1.40–1.41 (star) · zipper RCD 0.0000 (edge) / 0.0005 (star) / 0.0094 (zone plate) · maze M1 1.00–1.10 (T-P03-10, tổng hợp 256²) / M3 1.01–1.11 (T-P03-12, tổng hợp 256²)
- Black bias do kẹp âm N01 (Q-P03-11, T-P03-07, `rcd_black_bias_report`: xám phẳng 256² + nhiễu Poisson-Gauss của `golden-gen`, black 512 / white 16383; đơn vị: phần của full scale, so với mosaic có dấu):

  | Mức xám | ISO 100 N01 | ISO 3200 N01 | ISO 12800 N01 | ISO 12800 sau RCD (R / G / B) |
  |---|---|---|---|---|
  | 0 | +0.00002 | +0.00076 | +0.00305 | +0.00322 / +0.00282 / +0.00327 |
  | 0.002 | 0 | +0.00022 | +0.00228 | +0.00244 / +0.00205 / +0.00251 |
  | 0.01 | 0 | 0 | +0.00064 | +0.00068 / +0.00050 / +0.00085 |
  | 0.05 | 0 | 0 | 0 | −0.00007 / −0.00005 / +0.00017 |

  Bias chỉ đáng kể ở vùng gần đen, ISO cao; RCD cộng thêm lệch kênh R/B so với G ≤ 0.0005. Spec chưa định ngưỡng bias nên chưa kết luận đạt/không.
- Golden G2 mới (danh sách + người duyệt): ___
- Báo cáo oracle LibRaw (tham khảo): công cụ `tools/libraw-oracle` (T-P03-20); **chưa chạy trên G2** (bộ G2 chưa có trong `testdata/`, chưa thử file X-Trans). Đã kiểm: `cargo test -p libraw-oracle` 3/3 (`app_tree_has_no_libraw_oracle`, `synthetic_dng_is_compared_and_reported` trên DNG Bayer tổng hợp 64×48, `not_a_raw_file_is_an_error`). Chạy: `cargo run --release -p libraw-oracle -- <thư mục RAW> -o target/libraw-oracle.html`

## 4. i18n / Tooltip / Guide / A11y
- [x] `edit.detail.demosaic_method` + option keys vi/en  - [x] tooltip 4 trường  - [x] mục guide `03-chinh-sua-co-ban#chi-tiet-quang-hoc`  - [ ] dropdown bàn phím (U03)

## 5. Hiến chương
- [ ] Điều 3 (bench + baseline)  - [ ] 4.1–4.4 (f32, CPU ref, không clip trên, golden duyệt)  - [ ] 8.2/9.1 (clean-room: mục "Nguồn tham khảo" ở mọi PR thuật toán; không GPL trong cây phụ thuộc)  - [ ] 10.1  - [ ] 12.1

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-P03-01…12; CHG đề xuất (T-P03-22): HL ở N04, enum `amaze`→`hq`, P01 LinearRaw.
- **Câu hỏi mở (T-P03-11): halo M1 = 12 px thiếu 1 px so với REQ-P03-11.** Bán kính phụ thuộc M1 = median 1 + chọn 2 + đồng nhất 1 + đạo hàm 1 + R/B 2 + tap green 6 (`same_color_step` tối đa = 6) = **13 px**. Đo trên CPU ref, nhiễu trắng 96², lõi 6², 40 seed: halo 12 lệch 1–20 / 7 056 px ở 34/40 seed; halo 13 lệch 0. Lỗi có sẵn ở `HALO_M1` (T-P03-10) và spec Approved nên không sửa ở task này; cần CHG nâng halo M1 trước khi nối tile ở T-P03-09b.
- **Hạng mục mở (T-P03-07): hiệu chỉnh trên GT-24 và đóng băng ngưỡng CPSNR (AC-P03-03) chờ T-P03-03.** Số ở §3 chỉ là proxy tổng hợp; không ngưỡng nào được đổi hay đóng băng. Khi có GT-24: thêm vòng GT-24 vào `rcd_cpsnr_synthetic`, đo lại bảng hằng số, Imaging duyệt ngưỡng cuối.
- **Câu hỏi mở (T-P03-07): RCD theo plan §3.2 không đạt false color ≤ 2.0 (AC-P03-04) trên Siemens star (8.92–8.95) và zone plate (7.87).** Không hằng số nào trong bảng §3 đưa về ≤ 2.0. Trên chart xám toàn bộ sai số đến từ green nội suy tại R/B, lớn nhất ở cạnh chéo. Đối chứng thay ước lượng green (đo tạm, không commit, pha RGGB): hiệu chỉnh bậc 2 theo hướng với cùng bản đồ `d` 6.75 / 9.29, song tuyến tính không dùng `d` 15.58 / 23.07 (star / zone). RCD + median §3.5: 5.16 / 5.75; chart nâng nền đen (0.1–0.9): 5.13 / 3.69. Cả hai vẫn > 2.0. AC-P03-04 không nói rõ mask theo tần số/bán kính (đang dùng r ≥ n/4 cho star như M3, r ≤ n/4 cho zone plate). Test giữ mức chặn hồi quy 10.0 cho hai chart này, không phải ngưỡng AC. Cần Imaging chốt: định nghĩa mask/ngưỡng cho RCD, hay sửa thuật toán (qua CHG). **Quyết định phiên chính (T-P03-08):** giữ ngưỡng 2.0, không nới, và không thêm median §3.5 vào RCD (spec chỉ cho HQ/M1/M3); AC-P03-04 giữ "Một phần" cho tới khi có CHG hoặc số đo đạt. RCD GPU khớp CPU nên có cùng hạn chế này.
- **Hạng mục mở (T-P03-15): chưa so với oracle `colour-demosaicing` (CPSNR chênh ≤ 0.2 dB).** Môi trường làm task không được phép cài gói Python, nên `tools/oracle-colour-demosaicing/compare.py` mới viết, **chưa chạy lần nào**. Cách chạy ghi ở đầu script; ảnh vào là màu mượt ×1–×3 cho tới khi có GT-24. Trước khi có số này, việc hiểu đúng bài báo chưa được kiểm độc lập. Lưu ý: biến thể của plan (τ = 0.1, tổng 5×5 không trọng số, median §3.5) có thể tự nó lệch oracle quá 0.2 dB.
- **Câu hỏi mở (T-P03-15): HQ ≥ RCD + 0.3 dB (AC-P03-03) chỉ kết luận được trên GT-24 (T-P03-03).** Trung bình +3.01 dB ở §3 phụ thuộc thành phần bộ ảnh: HQ hơn 4.7–16.4 dB trên chart xám, kém 3.2–4.1 dB trên ảnh màu mượt. Ảnh màu mượt có R/G và B/G biến thiên rất chậm, đúng giả thiết tỉ lệ của RCD, còn Menon giả thiết chênh màu R − G, B − G mượt. Không coi AC là đạt.
- **Câu hỏi mở (T-P03-15): HQ theo plan §3.3 không đạt false color ≤ 1.5 (AC-P03-04) trên Siemens star (8.48–8.49) và zone plate (4.81).** Chọn hướng lý tưởng theo GT vẫn cho 8.33 / 4.81, nên không phải lỗi quyết định hướng; nâng nền đen (0.1–0.9) còn 4.60 / 2.60; kẹp green giảm star (4.95) nhưng tăng zone (6.38) và không có trong plan §3.3. Chart ở đây 128², SYN-CHART của manifest là 2048² (chưa đo). Test giữ mức chặn hồi quy 9.0 / 5.5, không phải ngưỡng AC. Cần Imaging chốt cùng câu hỏi RCD ở trên.
- **Câu hỏi mở (T-P03-16): HQ tile 1024² vượt ngưỡng VRAM tạm 48 MB (spec §5).** Tính tay 56 B/px × 1056² ≈ 62.4 MB, đúng như plan §4.1 đã nêu ("dùng tile 768 trên Tier B/C"); tile 768² ≈ 35.8 MB thì đạt. Spec §5 không tách theo Tier. Chưa nơi nào chọn tile theo Tier: `DemosaicNode::plan` (CPU, key ext) luôn dùng 1024 cho HQ và N04 chưa có executor GPU. Khi nối executor cần chọn 768 hoặc 1024 và đưa cỡ đó vào key ext; Tech Lead chốt Tier A dùng 1024 (nới ngưỡng qua CHG) hay 768 ở mọi Tier.
- **Lưu ý (T-P03-16): HQ GPU có 6 pass + median, plan §4 ghi 4 + median.** `hq_refine_green` tách khỏi `hq_refine` để không tính lại green của nhiều lân cận trong mỗi pixel; `hq_clamp` kẹp âm sau median vì `falsecolor.wgsl` dùng chung với Markesteijn không kẹp. Không tốn thêm texture. Tốc độ (≤ 60 ms Tier B) chưa đo, thuộc T-P03-18.
- **Đã chốt (T-P03-07, phiên chính quyết ở T-P03-08): "kẹp ±25% biên" (plan §3.2 bước 3) là 25% của (max − min) bốn green lân cận; CPU và GPU cùng công thức.** Đang dùng `[min − ¼(max − min), max + ¼(max − min)]`; cách hiểu khác `[0.75·min, 1.25·max]` chênh ≤ 0.1 dB trên proxy (bảng §3).
- **Lưu ý cho T-P03-09b (từ T-P03-14):** `Markesteijn` chưa có đường M3 trong `demosaic.rs` (ngoài `Files` của T-P03-14); thứ tự pass mẫu là `Mk3::run` trong `tests/demosaic_mk3.rs`. Tạo pipeline green/RB cho mỗi lô 2 hướng bằng hằng `dir_base` = 0, 2, 4, 6 và `green` 2 layer (bit-identical với chạy 8 hướng: `m3_direction_batches_are_bit_identical`). VRAM tính tay, chưa đo: 116 B/px ≈ 36.4 MB/tile 560² khi ảnh ra là `rgba16float` (sau `finalize`), 124 B/px ≈ 38.9 MB nếu giữ `rgba32float` như `encode_m1` hiện nay, tức vượt 36 MB (spec §5).
- **Lưu ý cho T-P03-14 (từ T-P03-13), đã xử lý:**
  - `dirs` là `rgba16float` (plan §4) nên giá trị lưu thật có thêm sai số làm tròn f16 (tới 2.4e-4 ở [0.5, 1)); vì vậy `mk_green_refine` lấy chênh màu từ `green` f32, không đọc `dirs`, và `mk_rb_dirs` chỉ chạy một lần sau lượt cuối.
  - VRAM ước tính nếu cấp phát đủ 8 hướng cùng lúc (tính tay, chưa đo): m 4 + green 2 × 32 + dirs 64 + cờ/đếm 8 + rgb32 16 + out16 8 = 164 B/px → ≈ 51 MB/tile 560², vượt 36 MB (spec §5). Chạy bước green theo lô 2 hướng (green 2 × 8) đưa về 116 B/px ≈ 36 MB, đúng bảng plan §4.1.
- **Câu hỏi mở (T-P03-25): khung `Interactive` khi seed N04 chưa sẵn sàng.** Mỗi lần kéo slider hủy khung trước đó, nên demosaic toàn ảnh trên CPU ở khung `Interactive` có thể không bao giờ xong. Khung `Interactive` dùng seed settled khi khóa trùng (RCD/M1 hoặc method đã chọn); khi khóa chưa có (ngay sau khi mở, hoặc lúc kéo một tham số đổi đầu vào N04 như `lens.vignette`) nó dùng half-size cho tới khung settled kế tiếp, khác REQ-P03-08b/REQ-P03-09. Đóng khi N04 có executor GPU. Chưa đo thời gian khung settled trên RAW 24–61MP.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Imaging: ___  PM: ___

## 8. Hạng mục đóng từ câu hỏi mở (2026-12-17)
- [ ] Legal ký quy trình clean-room RCD + HQ (Menon 2007); mọi PR thuật toán có "Nguồn tham khảo" (Q-P03-01/-02)
- [ ] Alias `amaze`→`hq` khi nạp sidecar có test migration (Q-P03-01)
- [ ] GT-24 chỉ ảnh tự chụp/CC0, license ghi đủ trong testdata (Q-P03-10)
- [x] Black bias N01 đo ở T-P03-07 (T-P03-02 chưa có N01), báo trong §3 (Q-P03-11)
