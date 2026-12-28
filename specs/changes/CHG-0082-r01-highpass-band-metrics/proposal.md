---
id: CHG-0082
title: Chốt phép đo dải và ngưỡng giữ kết cấu của High-pass
spec: SPEC-R01
status: Approved
owner: Imaging Lead
---
# CHG-0082 — Phép đo dải và ngưỡng giữ kết cấu của High-pass

## Vấn đề

T-R01-04 bị chặn bởi REQ-R01-03/04 và AC-R01-03/04 của [SPEC-R01](../../features/SPEC-R01-skin-smoothing/spec.md). Công thức High-pass giữ hệ số của dải P đầu vào ở 1 khi `texture = 100`. TRS theo [hợp đồng da §5](../../features/SPEC-R01-skin-smoothing/contracts/skin-common.md) lại đo P sau khi tái phân rã ảnh đầu ra. Các dải Gaussian chồng lấn phổ, nên phép giảm T làm đổi P đo lại ngay cả khi hệ số P bằng 1.

## Đo đối chứng

Dùng fixture SYN-SKIN hiện có, seed 2026, lưới 480 × 480, mặt rộng 384 px, opacity 100%, D&B bằng 0. Tính giá đỡ bằng `smoothstep(0.3, 0.7, alpha)` và phân rã với `fs_radius = 1` bằng `skin::bands::decompose`. MAD từ `skin::stats::robust_sigma` cho σ̂_T = 0,004136278. Trên từng pixel, tính đúng hai số hạng của REQ-R01-04 rồi ghép `L_out = L_in + alpha * ΔL_A`. Tái phân rã `L_out` với cùng giá đỡ. Năng lượng là Σα·X², tích lũy f64, lấy tỉ số sau/trước. TRS dùng `skin::metrics::measure_skin` trên hai ảnh Rec.2020 tạo từ Oklab (a = 0,04, b = 0,05), với đa giác mặt và mốc má tổng hợp như `tests/skin_metrics.rs`.

| Kiểm tra | Ngưỡng hiện tại | Thực đo |
|---|---:|---:|
| TRS, amount 100, texture 100 | ≥ 0,995 | 0,89340246 |
| TRS thấp nhất, texture 70 trên lưới amount 0–100 | ≥ 0,65 | 0,63430905 |
| P giữ lại, amount 100, texture 100 | ≥ 99,5% | 80,5617% |
| T giảm, cùng lần render | 80–88% | 57,8209% |
| Sai khác năng lượng M, cùng lần render | ≤ 2% | 12,8442% |
| Sai khác năng lượng C, cùng lần render | ≤ 2% | 0,0098% |

TRS đáng tin cậy và đơn điệu theo cả hai trục trên lưới 11 × 11. Probe TC-UNIT-SKIN-003 chạy với `cargo test -p literaw-retouch --test skin_mode_a -- --nocapture` thất bại tại ngưỡng 0,995. Hai seed đối chứng 17 và 123456 cũng chỉ giữ lại 80,7518% và 77,7940% năng lượng P. Chưa kiểm identity và đốm 8σ̂_T trên mã sản phẩm.

Với alpha bằng 1, cổng ngoại lai mở, amount và texture đều 100%, một sóng sin trong vùng da đồng nhất có hệ số đầu ra `1 − 0,85·(G_P − G_T)`, trong đó G_P và G_T là đáp ứng Gaussian ở tần số của sóng. Đặt `x = G_P` và `r = (0,016/0,006)²`; với Gaussian lý tưởng, `G_T = x^r`. Giá trị lớn nhất của `x − x^r` là khoảng 0,6234, nên ở trường hợp lý tưởng này năng lượng T tái phân rã giảm tối đa khoảng 77,90%. Tỉ số năng lượng của P trên cùng sóng cũng chịu cùng hệ số bình phương. Phép phân rã rời rạc và mặt nạ thực tế được kiểm chứng bằng số đo ở trên.

## Đề xuất chờ duyệt

- Giữ các hệ số High-pass đã chốt trong Q12. Kiểm hệ số của từng số hạng trước khi tái hợp bằng TC đơn vị. Với mẫu không bị cổng ngoại lai giảm tác dụng, hệ số 0,85 tương ứng với giảm 85% biên độ T và 97,75% năng lượng của riêng số hạng T. Ghi rõ đơn vị và vị trí đo trong AC-R01-04.
- Giữ định nghĩa TRS đo trên ảnh đã tái hợp, cùng các gate theo level và Monk. Để Imaging và QA chốt lại ngưỡng đo đầu ra của TC-UNIT-SKIN-003/004 và TC-GOLD-SKIN-003 sau khi đánh giá fixture và golden. Nếu các ngưỡng hiện tại là bắt buộc trên đầu ra, cần đổi thiết kế phân dải hoặc công thức High-pass.
- Tiếp tục T-R01-04 sau khi chốt tiêu chí và phạm vi sửa. Giữ ngưỡng hiện hành trong đặc tả và golden trong thời gian chờ.

## Phê duyệt

Imaging Lead (chủ dự án ủy quyền), 2026-12-28. Đổi số từ CHG-0080 vì số đó thuộc P05.

- Giữ công thức và hằng số Q12, định nghĩa TRS, TRS_min theo level, G-01/G-02 và gate Monk. Không nới gate nào áp cho ảnh thật.
- REQ-R01-03/04/05: phép kiểm chính xác đặt trên **hệ số từng dải trước khi tái hợp**. `texture = 100` ⇒ số hạng P bằng 0 tuyệt đối. Chế độ A, s = 1, cổng mở ⇒ số hạng T = −0,85·T, số hạng M và C bằng 0 (sai số float ≤ 1e-6). Chế độ B kiểm cùng cách với 0,75·M và 0,85·T.
- AC-R01-03, chế độ A, đo trên ảnh đã tái hợp của SYN-SKIN: `texture = 100` ⇒ TRS ≥ 0,88; `texture = 70` ⇒ TRS ≥ 0,62 ở mọi `amount`; vẫn đơn điệu theo hai trục.
- AC-R01-04, chế độ A, đo trên ảnh đã tái hợp: năng lượng T giảm ≥ 55 %, M đổi ≤ 15 %, C đổi ≤ 2 %; đốm 8σ̂_T còn ≥ 60 % biên độ (không đổi).
- Chế độ B và C (T-R01-05, T-R01-06): kiểm hệ số như trên. Với ngưỡng đầu ra bị rò dải, ghi số đo vào verification.md và đặt chặn hồi quy cách số đo tối đa 5 điểm %, không cần CHG mới. Nếu số đo sai chiều, mất đơn điệu, hoặc TRS ở mặc định dưới TRS_min + 0,10 thì dừng và báo.
