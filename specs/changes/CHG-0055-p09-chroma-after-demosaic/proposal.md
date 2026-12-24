---
id: CHG-0055
title: Khử nhiễu sắc độ sau demosaic — 6 thang và hệ số h theo thang (REQ-P09-02, -04, -13)
spec: SPEC-P09
status: Draft
owner: Imaging Lead
---
# CHG-0055 — N04N không đạt AC-P09-03 khi nhiễu đi qua demosaic

> **Chờ phiên chính quyết định.** PR này chỉ có test và số đo; chưa đổi mã sản phẩm, spec, ngưỡng 10 % hay baseline.

## Vì sao
AC-P09-03 yêu cầu std C₁, C₂ trên mảng phẳng còn ≤ 10 % ở chroma 50. Test hiện tại đạt (6,04 %) vì nhiễu của nó trắng theo từng pixel. Trên 38 ảnh X-T5 thật (công cụ `tests/local_raw.rs`, phiên chính đo): chroma 50 còn trung vị 26 %, 3/300 mảng đạt; chroma 100 còn 17,5 %.

Mảng ảnh thật có thể còn texture, nên kết luận dưới đây chỉ dựa vào ảnh tổng hợp: xám phẳng + nhiễu Poisson-Gauss → mosaic → demosaic → N04N. Chạy lại bảng số:
`cargo test --release -p literaw-core --test denoise_demosaic -- --ignored --nocapture report`

## Nguyên nhân (đã chứng minh trên ảnh tổng hợp)
**1. Demosaic dồn nhiễu sắc độ về thang thô.** std(w_j)/(η_j·σ_C), σ_C mô phỏng ở cảm biến; mô hình hiện tại coi mọi ô là 1. ISO 6400 (ISO 400 lệch ≤ 0,06):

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

⇒ Với J = 4, **không bộ (k_C, h) nào đạt 10 % trên X-Trans và HQ**. Mức 18,1 % của Markesteijn-3 cùng cỡ với 17,5 % đo trên ảnh thật ở chroma 100. Giả thuyết "hệ số theo thang đo sau demosaic là đủ" vì vậy bị bác.

**3. Fallback mô hình nhiễu là nguyên nhân phụ.** Ảnh tối (mức × 0,12) chỉ có 3–4 bin hợp lệ nên fallback ở cả 5 trường hợp. Std còn lại ở chroma 50 (trung vị / xấu nhất), so với mô hình không fallback:

| Demosaic | Fallback | Không fallback |
|---|---|---|
| RCD | 27,3 % / 38,0 % | 24,8 % / 30,6 % |
| Markesteijn-3 | 23,7 % / 39,2 % | 23,3 % / 36,2 % |

Chưa đo riêng ảnh hưởng của fallback trên 18/38 ảnh thật.

## Phương án
Std còn lại ở **chroma 50**: trung vị / xấu nhất / số mảng ≤ 10 % (144 = 3 seed × 6 mức × 4 mảng 64 px × 2 kênh).

| Phương án | RCD | HQ | Markesteijn-1 | Markesteijn-3 | Halo |
|---|---|---|---|---|---|
| Hiện tại: J = 4, h = 1 | 25,5 / 29,6 / 0 | 19,5 / 31,7 / 0 | 23,0 / 35,6 / 0 | 23,2 / 35,8 / 0 | 30 |
| A: J = 4, h = (1; 2; 3; 3) | 9,0 / 13,3 / 97 | 13,7 / 24,0 / 13 | 18,6 / 30,5 / 0 | 18,1 / 28,8 / 1 | 30 |
| B: J = 5, h = (1; 2; 3; 3; 3) | 5,1 / 7,5 / 144 | 5,6 / 12,1 / 142 | 6,7 / 15,1 / 122 | 6,6 / 14,0 / 125 | 62 |
| C₀: J = 6, h = 1 | 23,8 / 27,8 / 0 | 12,0 / 23,0 / 51 | 13,0 / 25,5 / 49 | 13,3 / 26,2 / 43 | 126 |
| C₂: J = 6, h = (1; 1,5; 2; 2,5; 2,5; 2,5) | 8,7 / 12,6 / 120 | 2,1 / 5,2 / 144 | 2,3 / 6,9 / 144 | 2,3 / 6,0 / 144 | 126 |
| **C: J = 6, h = (1; 2; 3; 3; 3; 3)** | 3,8 / 6,3 / 144 | 1,7 / 4,0 / 144 | 2,1 / 5,8 / 144 | 2,1 / 5,5 / 144 | 126 |

C là thay đổi nhỏ nhất đạt ≤ 10 % ở mọi mảng của cả 4 demosaic. Ngoại lệ: ảnh tối bị fallback + RCD chỉ đạt 121/144 (xấu nhất 15,4 %); cùng ảnh với mô hình không fallback đạt 144/144.

### Mất chi tiết màu
Tỉ lệ biên độ C₁ giữ lại của texture màu ±5 % quanh xám 0,4, theo chu kỳ 16 / 32 / 64 / 128 px, so ảnh sạch qua cùng demosaic:

| Phương án | M3, ISO 400, chroma 25 (mặc định RAW) | M3, ISO 6400, chroma 50 | RCD, ISO 6400, chroma 50 |
|---|---|---|---|
| Hiện tại | 0,44 / 0,68 / 0,85 / 0,94 | 0,05 / 0,27 / 0,58 / 0,86 | 0,34 / 0,53 / 0,73 / 0,90 |
| A | 0,26 / 0,54 / 0,75 / 0,89 | 0,00 / 0,04 / 0,39 / 0,81 | 0,03 / 0,13 / 0,49 / 0,83 |
| B | 0,26 / 0,52 / 0,72 / 0,86 | 0,00 / 0,02 / 0,14 / 0,56 | 0,03 / 0,10 / 0,28 / 0,62 |
| C₀ | 0,44 / 0,68 / 0,83 / 0,93 | 0,05 / 0,26 / 0,47 / 0,72 | 0,34 / 0,51 / 0,64 / 0,79 |
| C₂ | 0,34 / 0,58 / 0,75 / 0,87 | 0,00 / 0,04 / 0,18 / 0,48 | 0,12 / 0,20 / 0,34 / 0,57 |
| C | 0,26 / 0,52 / 0,71 / 0,85 | 0,00 / 0,02 / 0,12 / 0,42 | 0,03 / 0,10 / 0,26 / 0,51 |

Đây là cái giá thật: ở ISO 6400, chroma 50, mảng màu nhạt rộng 64 px trên X-Trans còn 12 % thay vì 58 %. Báo cáo có thêm biên độ ±15 % (mất ít hơn) và HQ.

## Đề xuất (nếu chọn C)
### MODIFIED
- REQ-P09-02: J = 4 cho Y, **J = 6 cho C₁, C₂**; bán kính hỗ trợ 30 → 126 px (vượt "ngưỡng halo 32").
- REQ-P09-04: η thêm (0,0204; 0,0102); `h = (1; 1; 1; 1)` → `h = (1; 2; 3; 3; 3; 3)`. `k_C` giữ nguyên.
- REQ-P09-06: thang sắc độ `j + L > 6` bỏ (luma vẫn > 4).
- REQ-P09-13: halo N04N 30 → 126 px.
- AC-P09-03 / TC-GOLD-DET-001: đo thêm trên ảnh đã qua demosaic, **giữ ngưỡng 10 %**.

Cần thêm một CHG cho SPEC-P02 (REQ-P02-38 và `registry.rs` đang ghi halo 30).

### Việc phải làm
- CPU: vòng thang của `apply_cpu` tách số thang luma/chroma; tăng `DENOISE_IMPL`.
- GPU: `h₅, h₆` vừa hai ô `_pad` của `DenoiseParamsGpu` (vẫn 112 B). Bộ nhớ workgroup của `h_pass`/`v_pass` ở dilation 32 cần 16 × 144 × 16 B = 36 KiB, vượt mặc định WebGPU 16 KiB ⇒ thang 5–6 phải đọc thẳng storage buffer.
- Baseline R09 và `testdata/golden/detail/baseline.csv` sẽ đổi có chủ đích, cần Imaging ký.
- Bỏ `#[ignore]` ở `tc_gold_det_001_chroma_std_after_demosaic`.

### Tách riêng: fallback
REQ-P09-03 chia 32 bin đều theo μ nên ảnh tối dồn vào 3–4 bin. Chia đều theo √μ cho 8–10 bin trên cùng ảnh tối (thử nhanh, script không giữ lại). Nên làm ở CHG riêng vì tác động nhỏ hơn nhiều.

## Lựa chọn khác cho người duyệt
- **A** chỉ đổi hằng số, không đổi halo, GPU nhận qua uniform sẵn có; nhưng X-Trans vẫn ≈ 18 % và vẫn mất chi tiết. Không khuyến nghị.
- **B** rẻ hơn C (halo 62) nhưng 13–15 % số mảng X-Trans vẫn quá 10 %.
- **C₂** giữ chi tiết nhỉnh hơn C, đạt trên X-Trans và HQ, không đạt trên RCD.
- **Giữ nguyên thuật toán, đổi cách định nghĩa AC**: demosaic đã giảm std sắc độ còn 0,24–0,31 σ_C trên Markesteijn-3, nên phần còn lại hiện nay ≈ 0,06–0,07 σ_C (ước tính từ hai bảng trên), gần mức ≈ 0,05 σ_C của ca nhiễu trắng đang đạt. Đây là nới chỉ tiêu, chỉ PO/Imaging được quyết.

## Rủi ro và phần chưa đo
- Chưa chạy C trên ảnh thật, trên GPU, hay ở preview L1–L3 (SSIM ≥ 0,98).
- Chi phí: tile 2048 px phải xử lý thêm ≈ 19 % pixel do halo, cộng 2 thang sắc độ; chưa đo ms/VRAM so với §5.
- Mảng đo 64 px không thấy nhiễu có bước sóng dài hơn nhiều; loang màu rất rộng có thể vẫn còn.
- Chỉ đo vật xám, một bộ WB, một pha CFA mỗi loại.
