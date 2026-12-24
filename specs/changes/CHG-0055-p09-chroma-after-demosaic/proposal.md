---
id: CHG-0055
title: Khử nhiễu sắc độ sau demosaic — 6 thang và hệ số h theo thang (REQ-P09-02, -04, -06, -13)
spec: SPEC-P09
status: Approved
owner: Imaging Lead
---
# CHG-0055 — N04N không đạt AC-P09-03 khi nhiễu đi qua demosaic

> **Duyệt 2026-12-24:** phiên chính duyệt theo ủy quyền của chủ dự án. Chọn 6 thang sắc độ: C₂ `h = (1; 1,5; 2; 2,5; 2,5; 2,5)` cho Markesteijn và HQ, C `h = (1; 2; 3; 3; 3; 3)` cho RCD. Mọi số đo dưới đây là ảnh tổng hợp; phiên chính đo lại trên ảnh thật trước khi merge. Halo của SPEC-P02: CHG-0058.

## Vì sao
AC-P09-03 yêu cầu std C₁, C₂ trên mảng phẳng còn ≤ 10 % ở chroma 50. Test cũ đạt (6,04 %) vì nhiễu của nó trắng theo từng pixel. Trên 38 ảnh X-T5 thật (công cụ `tests/local_raw.rs`, phiên chính đo, dn-v1.1): chroma 50 còn trung vị 26 %, 3/300 mảng đạt; chroma 100 còn 17,5 %.

Mảng ảnh thật có thể còn texture, nên kết luận dưới đây chỉ dựa vào ảnh tổng hợp: xám phẳng + nhiễu Poisson-Gauss → mosaic → demosaic → N04N. Chạy lại bảng số:
`cargo test --release -p literaw-core --test denoise_demosaic -- --ignored --nocapture report`

## Nguyên nhân (đã chứng minh trên ảnh tổng hợp)
**1. Demosaic dồn nhiễu sắc độ về thang thô.** std(w_j)/(η_j·σ_C), σ_C mô phỏng ở cảm biến; mô hình dn-v1.1 coi mọi ô là 1. ISO 6400 (ISO 400 lệch ≤ 0,06):

| Demosaic | Kênh | Thang 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|---|
| Không (đối chứng) | C₁ | 1,01 | 1,01 | 1,00 | 0,99 | 0,95 | 0,74 |
| RCD (Bayer) | C₁ | 0,43 | 1,36 | 1,84 | 2,04 | 2,01 | 1,80 |
| RCD | C₂ | 0,29 | 1,01 | 1,47 | 1,66 | 1,65 | 1,47 |
| HQ (Bayer) | C₁ | 0,12 | 0,71 | 1,50 | 2,03 | 2,21 | 1,91 |
| HQ | C₂ | 0,11 | 0,69 | 1,34 | 1,62 | 1,65 | 1,52 |
| Markesteijn-1 (X-Trans) | C₁ | 0,10 | 0,47 | 1,00 | 1,71 | 2,02 | 1,89 |
| Markesteijn-1 | C₂ | 0,08 | 0,45 | 0,95 | 1,39 | 1,65 | 1,37 |
| Markesteijn-3 (X-Trans) | C₁ | 0,09 | 0,53 | 1,20 | 1,84 | 2,09 | 1,92 |
| Markesteijn-3 | C₂ | 0,06 | 0,41 | 0,96 | 1,42 | 1,65 | 1,37 |

(Thang 6 thấp hơn 1 ở đối chứng vì mảng đo chỉ 64 px.)

**2. Nguyên nhân chính: phần nhiễu dưới thang 4 không bị ngưỡng nào chạm tới.** Ngay cả khi xóa sạch cả 4 thang (ngưỡng = ∞), std còn lại là:

| Demosaic | Trung vị | Xấu nhất | Mảng ≤ 10 % |
|---|---|---|---|
| Không (đối chứng) | 2,6 % | 4,1 % | 144/144 |
| RCD | 8,1 % | 12,9 % | 122/144 |
| HQ | 13,7 % | 24,0 % | 13/144 |
| Markesteijn-1 | 18,6 % | 30,5 % | 0/144 |
| Markesteijn-3 | 18,1 % | 28,8 % | 1/144 |

⇒ Với J = 4, **không bộ (k_C, h) nào đạt 10 % trên X-Trans và HQ**. Mức 18,1 % của Markesteijn-3 cùng cỡ với 17,5 % đo trên ảnh thật ở chroma 100.

**3. Fallback mô hình nhiễu là nguyên nhân phụ.** Ảnh tối (mức × 0,12) chỉ có 3–4 bin hợp lệ nên fallback ở cả 5 trường hợp. Std còn lại của dn-v1.1 ở chroma 50 (trung vị / xấu nhất), so với mô hình không fallback:

| Demosaic | Fallback | Không fallback |
|---|---|---|
| RCD | 27,3 % / 38,0 % | 24,8 % / 30,6 % |
| Markesteijn-3 | 23,7 % / 39,2 % | 23,3 % / 36,2 % |

Chưa đo riêng ảnh hưởng của fallback trên 18/38 ảnh thật.

## Phương án đã đo
Std còn lại ở **chroma 50**: trung vị / xấu nhất (%) / số mảng ≤ 10 % (144 = 3 seed × 6 mức × 4 mảng 64 px × 2 kênh). **In đậm** = bộ được chọn cho demosaic đó.

| Phương án | RCD | HQ | Markesteijn-1 | Markesteijn-3 | Halo |
|---|---|---|---|---|---|
| dn-v1.1: J = 4, h = 1 | 25,5 / 29,6 / 0 | 19,5 / 31,7 / 0 | 23,0 / 35,6 / 0 | 23,2 / 35,8 / 0 | 30 |
| A: J = 4, h = (1; 2; 3; 3) | 9,0 / 13,3 / 97 | 13,7 / 24,0 / 13 | 18,6 / 30,5 / 0 | 18,1 / 28,8 / 1 | 30 |
| B: J = 5, h = (1; 2; 3; 3; 3) | 5,1 / 7,5 / 144 | 5,6 / 12,1 / 142 | 6,7 / 15,1 / 122 | 6,6 / 14,0 / 125 | 62 |
| C₀: J = 6, h = 1 | 23,8 / 27,8 / 0 | 12,0 / 23,0 / 51 | 13,0 / 25,5 / 49 | 13,3 / 26,2 / 43 | 126 |
| C₂: J = 6, h = (1; 1,5; 2; 2,5; 2,5; 2,5) | 8,7 / 12,6 / 120 | **2,1 / 5,2 / 144** | **2,3 / 6,9 / 144** | **2,3 / 6,0 / 144** | 126 |
| C: J = 6, h = (1; 2; 3; 3; 3; 3) | **3,8 / 6,3 / 144** | 1,7 / 4,0 / 144 | 2,1 / 5,8 / 144 | 2,1 / 5,5 / 144 | 126 |

C₂ không đạt trên RCD (120/144) nên RCD phải dùng C.

**Ngoại lệ:** ảnh tối bị fallback (mức × 0,12), không thuộc AC-P09-03. RCD + C đạt 121/144 (xấu nhất 15,4 %; mô hình không fallback đạt 144/144). HQ, M1, M3 + C₂ đạt 143/144 mỗi loại (xấu nhất 12,3 / 10,5 / 10,5 %).

## Quyết định thiết kế: N04N biết demosaic bằng cách nào
`DenoiseNode::new` nhận thêm `Option<CfaKind>` của nguồn (`None` = RGB). `run_cpu` gọi `resolve_algo(demosaic.method, cfa, quality, level)` có sẵn của N04 rồi truyền kết quả vào `DenoiseResolved::from_params`. Không thêm cạnh đồ thị, không thêm trường cache: `demosaic.method` nằm trong key N04 (N04N nối key đó), còn `quality` và `level` nằm trong key của mọi node; đổi method đã chạy lại N04 nên không mất cache hit nào.

- Nguồn RGB dùng C₂.
- Khung đầu half-size không phân biệt được: `auto` coi như RCD (Bayer) hoặc M1 (X-Trans) trong đúng một preview.
- `auto` dùng RCD ở preview và HQ khi export, nên hai bên dùng `h` khác nhau. SSIM bên dưới đo đúng trường hợp này.

## Mất chi tiết màu (bộ hệ số cuối)
Tỉ lệ biên độ C₁ giữ lại của texture màu ±5 % quanh xám 0,4, chu kỳ 16 / 32 / 64 / 128 px, so ảnh sạch qua cùng demosaic. Trước = dn-v1.1, sau = dn-v1.2:

| Ca | | RCD (C) | HQ (C₂) | Markesteijn-3 (C₂) |
|---|---|---|---|---|
| ISO 400, chroma 25 (mặc định RAW) | trước | 0,75 / 0,87 / 0,93 / 0,97 | 0,60 / 0,78 / 0,89 / 0,96 | 0,44 / 0,68 / 0,85 / 0,94 |
| | **sau** | 0,61 / 0,73 / 0,81 / 0,89 | 0,48 / 0,67 / 0,78 / 0,88 | 0,34 / 0,58 / 0,75 / 0,87 |
| ISO 400, chroma 50 | trước | 0,63 / 0,78 / 0,88 / 0,94 | 0,43 / 0,67 / 0,83 / 0,93 | 0,31 / 0,59 / 0,79 / 0,91 |
| | **sau** | 0,38 / 0,55 / 0,69 / 0,81 | 0,24 / 0,50 / 0,66 / 0,80 | 0,16 / 0,44 / 0,63 / 0,79 |
| ISO 6400, chroma 25 | trước | 0,59 / 0,72 / 0,85 / 0,95 | 0,30 / 0,57 / 0,77 / 0,95 | 0,17 / 0,47 / 0,70 / 0,91 |
| | **sau** | 0,27 / 0,38 / 0,52 / 0,71 | 0,12 / 0,29 / 0,46 / 0,70 | 0,05 / 0,23 / 0,41 / 0,67 |
| ISO 6400, chroma 50 | trước | 0,34 / 0,53 / 0,73 / 0,90 | 0,11 / 0,34 / 0,64 / 0,89 | 0,05 / 0,27 / 0,58 / 0,86 |
| | **sau** | 0,03 / 0,10 / 0,26 / 0,51 | 0,01 / 0,05 / 0,20 / 0,49 | 0,00 / 0,04 / 0,18 / 0,48 |

Texture đậm hơn (±15 %) mất ít hơn; ISO 6400, chroma 50, chu kỳ 64 px: RCD 0,83 → 0,57, HQ 0,77 → 0,52, M3 0,73 → 0,50. Markesteijn-1 không đo riêng.

Đây là cái giá thật: ở ISO 6400, chroma 50, mảng màu nhạt rộng 64 px trên X-Trans còn 18 % thay vì 58 %.

## Preview so với export (tổng hợp, ISO 6400)
SSIM L* theo CHG-0043, ngưỡng 0,98; nhiễu đi qua demosaic, preview và export dùng thuật toán của `auto`:

| Preview / export | L1 | L2 | C₁, C₂ thấp nhất |
|---|---|---|---|
| RCD / HQ | 0,9910 | 0,9964 | 0,9965 |
| Markesteijn-1 / Markesteijn-3 | 0,9954 | 0,9977 | 0,9981 |
| Không demosaic (test cũ) | 0,9977 | 0,9990 | — |

## Chi phí
Đo trên máy dev WSL: GPU là **llvmpipe (GPU phần mềm)**, chưa có số trên GPU thật. "Trước" = cùng mã với 4 thang, halo 30.

| Phép đo | Trước | Sau | Tỉ lệ |
|---|---|---|---|
| GPU, tile export lõi 1024² + halo (gồm upload, readback) | 196 ms | 330 ms | × 1,7 |
| GPU, L2 1500 × 1000 | 176 ms | 245 ms | × 1,4 |
| CPU tham chiếu, cùng tile (trung vị 9 lần) | 496 ms | 793 ms | × 1,6 |
| CPU tham chiếu, L2 | 359 ms | 423 ms | × 1,2 |
| VRAM tile (tính từ cỡ buffer, w_j f16) | 150 MB | 234 MB | × 1,56 |
| VRAM L2 (tính từ cỡ buffer) | 168 MB | 192 MB | × 1,14 |

VRAM mỗi pixel: 128 → 144 byte ở L0; phần còn lại là halo (1084² → 1276² px). Tỉ lệ thời gian trên GPU thật có thể khác, nên REQ-P09-16 vẫn chưa kiểm được.

## Đã áp
### MODIFIED
- REQ-P09-02: J = 4 cho Y, **J = 6 cho C₁, C₂**; bán kính hỗ trợ 30 → 126 px.
- REQ-P09-04: η thêm (0,0204; 0,0102); `h` theo demosaic như trên. `k_C` giữ nguyên.
- REQ-P09-06: thang sắc độ `j + L > 6` bỏ (luma vẫn > 4).
- REQ-P09-13: halo N04N 30 → 126 px.
- AC-P09-03 / TC-GOLD-DET-001: đo thêm trên ảnh đã qua demosaic, **giữ ngưỡng 10 %**.

### Mã
- `DENOISE_IMPL` `dn-v1.1` → `dn-v1.2`; `impl_version` của N04N 1 → 2.
- GPU: `h₅, h₆` dùng hai ô `_pad` cũ của `DenoiseParamsGpu` (vẫn 112 B). Shared memory ở dilation 32 cần 36 KiB, vượt mức mặc định 16 KiB của WebGPU ⇒ thang 5–6 đọc thẳng storage buffer (`h_far`, `v_far`).
- `testdata/golden/detail/baseline.csv` tạo lại có chủ đích: 127/128 điểm đổi > 1e-4, trung vị 0,0007, lệch tối đa 0,0030; trung bình kênh đổi ≤ 0,03 %. Cần Imaging ký. Các điểm lệch nhiều nhất:

| x, y | Cũ (R; G; B) | Mới (R; G; B) |
|---|---|---|
| 992, 32 | 0,51894; 0,86873; 0,69227 | 0,51979; 0,86571; 0,69352 |
| 352, 480 | 0,15092; 0,25442; 0,20090 | 0,15097; 0,25160; 0,20109 |
| 672, 224 | 0,36104; 0,60817; 0,48687 | 0,36352; 0,60648; 0,48493 |
| 608, 160 | 0,32301; 0,53523; 0,43161 | 0,32247; 0,53765; 0,43048 |

Bảng đầy đủ cũ/mới: `git diff origin/main -- testdata/golden/detail/baseline.csv`.

## Tách riêng
- **Fallback:** REQ-P09-03 chia 32 bin đều theo μ nên ảnh tối dồn vào 3–4 bin. Chia đều theo √μ cho 8–10 bin trên cùng ảnh tối (thử nhanh, script không giữ lại). Nên làm ở CHG riêng.
- **SPEC-P11:** REQ-P11-14 vẫn ghi "halo NR N04N = 30 px … trong ngưỡng halo 32 của P02". Công thức `H = roundup16(max halo)` vẫn đúng và cho 128 px; phần chú thích trong ngoặc đã cũ, cần CHG riêng cho SPEC-P11.

## Rủi ro và phần chưa đo
- Chưa đo dn-v1.2 trên ảnh thật (phiên chính chạy `tests/local_raw.rs` trước khi merge).
- Chưa đo trên GPU thật, DX12/Windows, hay ngân sách §5.
- Mảng đo 64 px không thấy nhiễu có bước sóng dài hơn nhiều; loang màu rất rộng có thể vẫn còn.
- Chỉ đo vật xám, một bộ WB, một pha CFA mỗi loại.

## Đo trên ảnh thật (phiên chính, 2026-12-24)
38 ảnh X-T5 riêng của chủ dự án (chỉ công bố số), Markesteijn-3, công cụ `tests/local_raw.rs`. Trước: 300 mảng phẳng; sau: 282 mảng, vì một ảnh ISO 250 lỗi đọc tệp do máy thiếu bộ nhớ (chạy lại riêng thì giải mã được, không gộp vào bảng).

| chroma | Std còn lại (trung vị) trước → sau | Mảng ≤ 10 % trước → sau |
|---|---|---|
| 25 | 42,3 % → 18,3 % | 3/300 → 53/282 |
| 50 | 26,3 % → 5,2 % | 3/300 → 194/282 |
| 100 | 17,5 % → 2,9 % | 5/300 → 245/282 |

- ISO 6400 còn yếu ở chroma 50: trung vị 27,6 % → 22,6 %, 8/16 mảng đạt (2 ảnh). Chưa rõ do fallback mô hình nhiễu hay texture thật.
- Preview so với export, ISO ≥ 2000: 19/19 ảnh SSIM ≥ 0,98 (thấp nhất 0,9897).
- Mảng ảnh thật có thể chứa texture màu; đây không phải bộ G2 nên không tính là đạt AC-P09-03 trên ảnh thật. Chưa ai đánh giá bằng mắt.
