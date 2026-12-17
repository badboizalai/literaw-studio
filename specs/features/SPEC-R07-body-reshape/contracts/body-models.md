# SPEC-R07 — Mô hình thân: guides, hệ toạ độ, slider, neo, số đo (DRAFT)

Ký hiệu chung với `SPEC-R05/contracts/warp-math.md`. Toạ độ lưu: chuẩn hóa khung O theo cạnh dài (DEC-061); toán: px không gian N15 (qua `GeomMap` P10). Hằng số đánh dấu `[ƯỚC LƯỢNG]` chốt sau spike T-R07-02.

## 1. Body guides
### 1.1 Thành phần (lưu sidecar)
| Trường | Kiểu | Ý nghĩa |
|---|---|---|
| `shoulder_mid` | (x, y) ∈ [0,1]² | điểm giữa hai vai (đầu trục) |
| `ankle_mid` | (x, y) | điểm giữa hai mắt cá (cuối trục) |
| `waist_s` | f ∈ (0, 1) | vị trí đường eo theo toạ độ trục s (0 = vai, 1 = mắt cá) |
| `hip_s` | f ∈ (waist_s, 1) | vị trí đường hông |
| `waist_l`, `waist_r` | f | khoảng cách biên trái/phải tới trục tại eo, đơn vị B |
| `hip_l`, `hip_r` | f | như trên tại hông |
| `contour_source` | `mask` \| `manual` | biên lấy từ mask hay đặt tay (chỉ để UI hiển thị) |

Ràng buộc hợp lệ (REQ-R07-18): 0,15 ≤ `waist_s` < `hip_s` ≤ 0,75; biên > 0; góc trục so phương dọc ảnh ≤ 35°; B ≥ 0,25·cạnh ngắn.

### 1.2 Mặc định khi "Thêm người"
`waist_s` = 0,38, `hip_s` = 0,52 `[ƯỚC LƯỢNG]` (vị trí khởi đầu cho người đứng); người dùng luôn chỉnh. Biên khởi đầu 0,12·B (nếu chưa có mask).

### 1.3 Lấy biên từ mask `person` (M05)
Tại đường s: điểm trục `a(s)`; quét theo ±`x̂_b` từ `a(s)` trên mask analysis (song tuyến), dừng tại lần đầu α < 0,5 sau khi đã gặp α ≥ 0,5; khoảng cách → `*_l`, `*_r`. Không tìm thấy trong 0,4·B → giữ giá trị cũ, `contour_source = manual`. Tay/vật thể dính thân (khoảng nhảy > 0,08·B so với s ± 0,02) → báo "biên có thể sai", người dùng kéo.

### 1.4 Gợi ý từ pose model (tùy chọn, REQ-R07-04)
Chỉ khi một pose model có dòng trong ma trận license + `models.lock.json` và qua `LicenseGate`. Ánh xạ keypoint tổng quát (tên keypoint thực tế theo model được chọn — chưa chốt, Q8): `shoulder_mid` = trung điểm hai vai; `ankle_mid` = trung điểm hai mắt cá; `hip_s` = toạ độ trục của trung điểm hai hông; `waist_s` = `hip_s` − 0,3·(`hip_s` − s(vai)) `[ƯỚC LƯỢNG]`; biên từ §1.3. Kết quả là **đề xuất**; ghi chỉ khi người dùng xác nhận.

## 2. Hệ thân và neo
### 2.1 Hệ toạ độ
`ŷ_b` = (ankle_mid − shoulder_mid)/B, `x̂_b` = xoay `ŷ_b` 90° (sang phải ảnh), B = ‖ankle_mid − shoulder_mid‖ (px N15). Toạ độ thân của điểm p: `s = ⟨p − shoulder_mid, ŷ_b⟩/B`, `x = ⟨p − shoulder_mid, x̂_b⟩/B`.

### 2.2 Số đo gốc
`w_waist = (waist_l + waist_r)·B`, `w_hip = (hip_l + hip_r)·B`, `ℓ_leg = (1 − hip_s)·B`.

### 2.3 Điểm neo (d = 0 trừ khi ghi khác)
1. 17 điểm trên trục, s ∈ {0, 1/16, …, 1}, x = 0 (riêng đoạn hông→mắt cá: xem §3.3 cho `legs_long`).
2. Điểm biên ngoài dải ảnh hưởng của eo/hông (|s − s_line| > 1,5σ) — 6 điểm mỗi bên.
3. **Đầu/mặt (REQ-R07-12):** mọi điểm trong elip ảnh hưởng mặt R05 có tâm trong hộp đầu (s < 0, |x| < 0,15) + 8 điểm trên hộp đầu → dịch = dịch của `shoulder_mid` (chỉ ≠ 0 nếu `legs_long` đổi phương án neo dưới, mặc định 0).
4. **Khung ảnh:** 32 điểm đều trên 4 cạnh ảnh (bỏ các điểm cạnh dưới khi bàn chân cách mép dưới < 0,05·B hoặc bị cắt khung).
5. Điểm trên đoạn thẳng nền khi `protect_lines` (theo REQ-R05-14, bán kính 0,04·B).

## 3. Mô hình dịch theo slider (t = giá trị/100)
σ = 0,25·(hip_s − waist_s) `[ƯỚC LƯỢNG]`; dải Gauss g(s) = exp(−(s − s_line)²/(2σ²)).
### 3.1 `waist` (t ∈ [−1, 1], âm = thon)
9 điểm mỗi biên tại s_k = waist_s + σ·{−1,5, …, 1,5}; vị trí biên tại s_k nội suy tuyến tính giữa (vai: 0,15) – eo – hông. Dịch: `d = sign·t·(C_waist/2)·w_waist·g(s_k)·x̂_b`, sign = −1 bên trái, +1 bên phải (t < 0 ⇒ biên đi về trục). `C_waist = 0,06`.
### 3.2 `hips` (t ∈ [−1, 1])
Như §3.1 tại hip_s, `C_hip = 0,06`, dùng `w_hip`.
### 3.3 `legs_long` (t ∈ [0, 1])
Điểm trục và biên trong s ∈ [hip_s, 1]: `d = t·C_leg·ℓ_leg·(s − hip_s)/(1 − hip_s)·ŷ_b`; điểm dưới mắt cá (bàn chân: hộp s ∈ [1, 1,08], |x| < 0,15) tịnh tiến `t·C_leg·ℓ_leg·ŷ_b`. `C_leg = 0,05`. Điểm trên đường hông: 0.
### 3.4 Tổng
`d_i = Σ_k d_i^k` trên tập điểm điều khiển; điểm vừa là neo vừa thuộc slider → slider thắng trừ neo đầu/mặt và khung (luôn thắng).

## 4. Số đo (`BodyMetrics`, mỗi lớp)
| Trường | Định nghĩa |
|---|---|
| `waist_pct` | (w'_waist − w_waist)/w_waist·100, w' đo trên ảnh biên eo sau ánh xạ thuận |
| `hips_pct` | tương tự tại hông |
| `legs_pct` | (ℓ'_leg − ℓ_leg)/ℓ_leg·100 |
| `disp_max_pct` | max ‖d_i‖/B·100 trên điểm điều khiển (sau λ) |
| `line_bend_max_px`, `line_bend_count` | theo REQ-R05-13 trong vùng ảnh hưởng thân |
| `lambda_eff` | min(λ_fold, λ_oob) |
| `limited` | tập con {`fold`, `frame`} |
| `oob_px` | số pixel khung đầu ra có b(v) ngoài ảnh nguồn > 0,5 px (phải = 0 sau giới hạn) |

## 5. Trần
| Lớp | Eo | Hông | Chân |
|---|---|---|---|
| Tuyệt đối (REQ-R07-07, DEC-118 (đề xuất)) | 6 % | 6 % | 5 % |
| Ngữ cảnh (`liquify_max_pct.body`, R06) | ≤ 6 (một số chung cho cả 3, %) | | |
Thang slider: ±100 = trần tuyệt đối; ngữ cảnh áp qua `scale_to_caps` (cứng với nguồn tự động, cảnh báo với kéo tay — như R05 §6.1).
