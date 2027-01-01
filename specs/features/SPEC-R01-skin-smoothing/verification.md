---
id: VER-R01
spec: SPEC-R01
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-R01 (Làm mịn da)

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-R01-01 | REQ-R01-01, REQ-R01-23 | TC-UNIT-RET-001, TC-UNIT-RET-002, TC-GOLD-SKIN-003 | Một phần: hai TC đơn vị đạt (T-R01-04); TC-GOLD-SKIN-003 chưa chạy | `cargo test -p literaw-retouch --test skin_mode_a`: mask 0, amount 0 và ΔL = 0 giữ nguyên bit; với alpha hiệu lực > 0, sai khác a, b ≤ 1e-6 |
| AC-R01-02 | REQ-R01-02 | TC-UNIT-SKIN-001, TC-UNIT-SKIN-002, TC-GOLD-SKIN-003 | Một phần: TC-UNIT-SKIN-001, TC-UNIT-SKIN-002 đạt (T-R01-02); TC-GOLD-SKIN-003 chưa chạy | `cargo test -p literaw-retouch --test skin_bands` (5 test). Lệch năng lượng P/T/M giữa W_f 480 và 768 px: 0,17% / 0,33% / 0,001% (ngưỡng 3%). [CHG-0079](../../changes/CHG-0079-r01-gaussian-accuracy/proposal.md) |
| AC-R01-03 | REQ-R01-03 | TC-UNIT-RET-002, TC-UNIT-SKIN-003, TC-UNIT-DB-001, TC-GOLD-SKIN-003 | Một phần: hai TC đơn vị đạt với A (T-R01-04); B đạt phần tương ứng trong TC-UNIT-SKIN-005 (T-R01-05); C đạt phần tương ứng trong TC-UNIT-DB-001 và TC-UNIT-SKIN-003 (T-R01-06); TC-GOLD-SKIN-003 chưa chạy | `cargo test -p literaw-retouch --test skin_mode_a`: số hạng P = 0 ở texture 100; TRS đơn điệu trên lưới SYN-SKIN 11×11, thấp nhất 0,893402 (texture 100) và 0,634309 (texture 70). B (`--test skin_mode_b`, fs_low = fs_high = 100, fs_radius 1, chưa gồm D&B): đơn điệu trên cùng lưới, thấp nhất 0,887745 (texture 100) và 0,626682 (texture 70), chặn hồi quy 0,84 và 0,58; mặc định level 3 khi chưa có D&B đạt 0,769894 (≥ TRS_min + 0,10 = 0,50; chặn hồi quy 0,72). C (`--test skin_mode_c`): số hạng P = 0 tuyệt đối ở texture 100; dnb = 50 cho TRS đơn điệu trên lưới 11×11, thấp nhất 0,963279 (texture 100) và 0,710183 (texture 70), chặn hồi quy 0,92 và 0,67. Mặc định A+C (level 2) và B+C (level 3): TRS 0,848538 / 0,734915, vượt TRS_min + 0,10 = 0,65 / 0,50; chặn hồi quy 0,80 / 0,69; ΔL̄ −0,00000643 / +0,00003070. [CHG-0082](../../changes/CHG-0082-r01-highpass-band-metrics/proposal.md) |
| AC-R01-04 | REQ-R01-04, REQ-R01-05 | TC-UNIT-SKIN-004, TC-UNIT-SKIN-005, TC-GOLD-SKIN-003 | Một phần: TC-UNIT-SKIN-004 (T-R01-04) và TC-UNIT-SKIN-005 (T-R01-05) đạt theo CHG-0082; TC-GOLD-SKIN-003 chưa chạy | `cargo test -p literaw-retouch --test skin_mode_a`: trước tái hợp, số hạng T = −0,85·T đầu vào khi s = 1 và cổng mở, số hạng M/C bằng 0; trên ảnh đã tái hợp, năng lượng T giảm 57,8209 %, M đổi 12,8442 %, C đổi 0,0098 %, đốm 8σ̂_T còn 91,9 % (đốm tối) và 100,6 % (đốm sáng) biên độ T. `--test skin_mode_b`: trước tái hợp, số hạng M = −w_low·0,75·M, T = −w_high·0,85·T khi s = 1 và cổng mở, số hạng C bằng 0 (sai số ≤ 1e-6); trên ảnh đã tái hợp với amount = texture = 100, w_low = 1, w_high = 0, fs_radius 1: năng lượng M giảm 66,6569 % (chặn hồi quy ≥ 62 %), T giảm 38,5709 % do rò dải (chặn: giảm 0–43 %), C đổi 0,0906 % (≤ 1 %). Ngưỡng cũ M 70–78 % và T ≤ 2 % không đạt trên ảnh đã tái hợp, thay theo [CHG-0082](../../changes/CHG-0082-r01-highpass-band-metrics/proposal.md). fs_radius 0,5 / 1 / 2: năng lượng T 0,138 / 2,124 / 8,239, M 30,24 / 23,50 / 12,50 |
| AC-R01-05 | REQ-R01-06, REQ-R01-21 | TC-GOLD-DB-001, TC-UNIT-DB-001 | Một phần: TC-UNIT-DB-001 đạt (T-R01-06); TC-GOLD-DB-001 trên G3 chưa chạy | `cargo test -p literaw-retouch --test skin_mode_c -- --nocapture`: trước tái hợp kiểm H theo ngưỡng 0,4–1,2σ̂ và trọng số dodge/burn; xác nhận hệ số cường độ 0,9, cân bằng theo alpha, kẹp G_s và trọng số tông. SYN-SKIN seed 2026, W_f = 384 px, amount = 35, texture = 90, dnb = 30/50/80: độ lệch chuẩn T+M giảm 5,837953 / 9,499419 / 14,729846 % (chặn 2–10 / 5–14 / 10–19 %), TRS 0,947483 / 0,933500 / 0,914798 (sàn 0,90 / 0,89 / 0,87), ∣ΔL̄∣ ≤ 0,000001063. Chặn trên dữ liệu tổng hợp theo [CHG-0082](../../changes/CHG-0082-r01-highpass-band-metrics/proposal.md). |
| AC-R01-06 | REQ-R01-07, REQ-R01-08, REQ-R01-09 | TC-INT-SKIN-001, TC-GOLD-SKIN-001 | Một phần: TC-INT-SKIN-001 đạt (T-R01-10); TC-GOLD-SKIN-001 chưa chạy | `cargo test -p literaw-app --test retouch_skin_ipc`: `ret_apply_auto` ánh xạ mặc định level 1–3, kẹp theo phần trăm profile, bỏ qua mặt nhỏ/tin cậy thấp/thiếu mặt với đúng lý do, giữ nguyên lớp thủ công và xóa nguyên tử qua một bước History; kiểm tra 5 lệnh F04 allowlist và `capability-audit: OK` (API 0.53.0). Chưa gắn `SkinBackend` vào phiên sản phẩm (chờ T-R01-14). |
| AC-R01-07 | REQ-R01-10, REQ-R01-11 | TC-UNIT-SKIN-006, TC-INT-SKIN-002, TC-GOLD-SKIN-001 | Một phần: TC-UNIT-SKIN-006 (T-R01-03) và TC-INT-SKIN-002 (T-R01-10) đạt; TC-GOLD-SKIN-001 chưa chạy | `cargo test -p literaw-retouch --test skin_metrics` (7 test): nhân kết cấu P với 0,5 cho TRS = 0,5004 / 0,5007 / 0,5006 ở W_f 384 / 560 / 1000 px; W_f < 384 → `trs_reliable = false`. `cargo test -p literaw-app --test retouch_skin_ipc`: `ret_get_metrics` gom debounce 150 ms ở nền, trả `trs: null` và `faces: []` khi phiên bản hiện tại chưa đo xong, không trả số đo phiên bản cũ. |
| AC-R01-08 | REQ-R01-12 | TC-INT-SKIN-003, TC-GOLD-SKIN-001 | Một phần: TC-INT-SKIN-003 đạt (T-R01-10); TC-GOLD-SKIN-001 chưa chạy | `cargo test -p literaw-app --test retouch_skin_ipc`: `skin_restore_texture` tăng `texture` tối đa 100 cho mọi lớp `skin_smooth` của mặt trong một bước History và hoàn tác nguyên tử; mặt không có lớp trả `E_NOT_FOUND`. |
| AC-R01-09 | REQ-R01-13, REQ-R01-14 | TC-INT-SKIN-004, TC-GOLD-SKIN-002 | Một phần: TC-INT-SKIN-004 đạt ở mức node (T-R01-09); TC-GOLD-SKIN-002 chưa chạy | `cargo test -p literaw-core --test retouch_skin_node -- --nocapture`: mặt tin cậy thấp, mặt gốc 50 px và mặt thiếu plane bị bỏ qua với đúng lý do; lớp thủ công vẫn dùng được plane tin cậy thấp; mask cọ không gắn mặt báo `scale_fallback`, mask cọ gắn mặt không lan sang mặt bên cạnh. Chưa có mã sản phẩm gọi node: executor nối ở T-R01-14, IPC ở T-R01-10. |
| AC-R01-10 | REQ-R01-15 | TC-INT-SKIN-005, TC-GOLD-SKIN-002 | Một phần: TC-INT-SKIN-005 đạt ở mức node trên ảnh tổng hợp (T-R01-09); ảnh 61MP và TC-GOLD-SKIN-002 chưa chạy | `cargo test -p literaw-core --test retouch_skin_node -- --nocapture`: đổi amount/texture/dnb/fs_low/fs_high không chuẩn bị lại dải; đổi fs_radius, dnb_scale, dnb_burn, dnb_contour hoặc ảnh đầu vào thì chuẩn bị lại. Ảnh 320×160 hai mặt: tile vs full ΔE00 max 0,000000 (≤ 0,1); preview L1 vs export thu nhỏ ΔE00 p95 0,004541 (≤ 1,0), SSIM 0,999980 (≥ 0,98). Quầng biên đo trên da không kết cấu cạnh nền 0,01 và 0,9: ∣ΔL∣ max 0,000120 trong dải 2 px (≤ 0,01), cả A/B/C. Trên da có kết cấu, ∣ΔL∣ ở dải này tới 0,0111 do làm mịn kết cấu (trung bình mỗi hàng ≤ 0,0002, trong mặt tới 0,0099). ROI 2400×1200 thu về ≤ 1024: dải thẳng hàng ở L0/L1/L2. |
| AC-R01-11 | REQ-R01-16 | TC-GOLD-SKIN-003, TC-UNIT-SKIN-007 | Một phần: TC-UNIT-SKIN-007 đạt trên Vulkan llvmpipe. Còn đối chiếu 3 lớp adapter và TC-GOLD-SKIN-003 trên G3. | `cargo test -p literaw-gpu --test skin_parity -- --nocapture` (3 test đạt). SYN-SKIN 321×289, seed 2026: ∣ΔL∣ p99 = 0,00012506 (A), 0,00013386 (A+C), 0,00011620 (B+C), 0,00007716 (C), ngưỡng 0,0002. Kết quả hai lần chạy khớp từng bit. Đầu ra tile có halo khớp đầu ra nguyên khung từng bit. Uniform Rust/WGSL khớp mọi offset, kích thước 64 B. Dùng tháp Gaussian có tâm, lọc tent và bù phương sai khi nội suy; stride 1/2/4/8/16. Trên 16 giá trị σ từ 0,48 đến 200 px, 16 pha trên mỗi trục ở giữa và sát hai biên: sai khác năng lượng lớn nhất 0,69389%, năng lượng phần dư lớn nhất 0,00298% (mỗi ngưỡng 1% theo CHG-0079). Riêng σ = 200 px: 0,10891% / 0,00007%. |
| AC-R01-12 | REQ-R01-17 | TC-PERF-SKIN-001, TC-PERF-SKIN-002 | Chưa chạy | |
| AC-R01-13 | REQ-R01-18 | TC-GOLD-DB-002, TC-E2E-DB-001 | TC-GOLD-DB-002 đạt (T-R01-07); phần giao diện TC-E2E-DB-001 đạt với IPC mô phỏng (T-R01-11) | `cargo test -p literaw-testkit --test skin_dnb_manual -- --nocapture`: 2/2 đạt. 20 nét dodge flow 2% có ΔL đỉnh 0,00859754, bước kề lớn nhất 0,00053738 (≤ 0,005); ngoài mask da giữ nguyên từng bit. Ca chồng nét flow 10% kiểm tra cả hai trần ±0,15, cộng nét trái dấu trước khi kẹp, trọng số tông và alpha da. Playwright `ui/e2e/retouch/skin.spec.ts`: hai nét cọ sáng/tối gửi hai lần upsert `lrs1`, giữ mặt đã chọn và `skin_only`, hai lần Ctrl+Z gỡ lần lượt từng nét. |
| AC-R01-14 | REQ-R01-19 | TC-E2E-DB-002, TC-GOLD-DB-001, TC-UNIT-DB-001 | Một phần: hàm CPU đạt (T-R01-06); phần giao diện TC-E2E-DB-002 đạt với IPC mô phỏng (T-R01-11); ảnh thật và golden chưa đo | `cargo test -p literaw-retouch --test skin_mode_c observation_uses_raw_b0_minus_reference_and_is_neutral_off_skin`: V theo B0 − R với sai số ≤ 1/255, kẹp [0; 1], ngoài da xám 0,5. Playwright `ui/e2e/retouch/skin.spec.ts`: cùng phím Space bật/tắt `dnb_observe`; phiên bản và History giữ nguyên. T-R01-14 còn phải nối dữ liệu ảnh thật cho N15. |
| AC-R01-15 | REQ-R01-20 | TC-INT-SKIN-006, TC-GOLD-SKIN-003 | Một phần: TC-INT-SKIN-006 đạt (T-R01-10); TC-GOLD-SKIN-003 chưa chạy | `cargo test -p literaw-app --test retouch_skin_ipc`: `ret_layer_upsert` từ chối tạo lớp mới `mode:"ai"` (`E_INVALID_ARG`), nhưng lớp `mode:"ai"` có sẵn từ sidecar vẫn giữ nguyên `mode` và các trường lạ khi cập nhật; lớp quan sát `ret_set_overlay` chỉ đổi trạng thái viewer, không đổi `paramsVersion`/History. |
| AC-R01-16 | REQ-R01-21, REQ-R01-22 | TC-GOLD-SKIN-004 | Chưa chạy | |
| AC-R01-17 | REQ-R01-22, REQ-R01-09 | TC-E2E-SKIN-001, TC-GOLD-SKIN-004 | Chưa chạy | |
| AC-R01-18 | REQ-R01-24 | TC-E2E-SKIN-002 | Đạt kiểm tra tự động vi/en (T-R01-11); chưa kiểm tra NVDA | Playwright `ui/e2e/retouch/skin.spec.ts`: trợ giúp đủ 4 trường, tooltip ngắn ≤ 80 ký tự, tên truy cập, Tab và mũi tên bước 1/10. Toàn tệp 4/4 đạt. `pnpm i18n:check`: 0 lỗi. |
| AC-R01-19 | REQ-R01-25 | TC-INT-SKIN-007 | Chưa chạy | |
| (contract) | schema/params | TC-UNIT-SKIN-008 | Đạt | `cargo test -p literaw-retouch` (`tests/skin_params.rs`, 8 test) |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Kéo slider frame p95 | ≤ 16/33/60 ms (A/B/C) | | | |
| Phần R01 trong preview B+C, dải thô đã cache (T-R01-08) | p95 ≤ 8 ms Tier B | 11,257 ms p95 trên tile 640×512, W_f = 480 px, 30 mẫu sau 5 lần làm nóng. Đo lệnh tính L, B0 và ghép đến khi queue hoàn tất. | WSL2, Vulkan llvmpipe | Chờ máy chuẩn Tier B. Chạy `cargo test -p literaw-gpu --test skin_parity cached_preview_budget -- --ignored --nocapture`. |
| Lần đầu thêm lớp 24MP | ≤ 80 ms Tier B | | | |
| Render đầy đủ 24MP | ≤ 1,0 s Tier B GPU; CPU ≤ 1,5 s (A), ≤ 2,5 s (B+C) | | | |
| Dải + MAD ở ROI 1024² (CPU, T-R01-02) | ≤ 60 ms Tier B | trung vị 42,6 ms, p95 48,2 ms (30 mẫu, release) | Máy phát triển WSL2, chưa phải máy chuẩn Tier B | Chưa xác nhận trên Tier B |
| TRS + metrics mỗi mặt (T-R01-03) | ≤ 5 ms Tier B; DoD task ≤ 20 ms CPU | trung vị 11,2 ms, p95 13,5 ms (W_f 384); 15,6 / 17,3 ms (W_f 767); 30 mẫu, release, CPU | Máy phát triển WSL2 32 luồng, chưa phải máy chuẩn Tier B | Đạt DoD ≤ 20 ms; chưa đạt mục tiêu 5 ms, chờ TC-PERF-SKIN-003 |
| VRAM đỉnh R01 @61MP | ≤ 96 MB | | | |
| TRS mặc định theo level | ≥ TRS_min; TB level 1–3 ≥ TRS_min + 0,10; level 0 = 1,00 | | | |
| Bias Monk (TRS / uneven) | ≤ 0,05 / ≤ 5 điểm % | | | |

## 3. Golden/Ảnh
- Golden mới: `testdata/golden/skin/` (G3, SYN-SKIN, level 0–3 và các chế độ) — người duyệt: ___
- Ảnh before/after (chỉ ảnh có release), báo cáo BAP: ___
- Spike sai số Gauss T-R01-02 (xung đơn vị, mask toàn 1), dẫn tới [CHG-0079](../../changes/CHG-0079-r01-gaussian-accuracy/proposal.md) (Approved). Ở σ = 200 px, IIR 1995 lệch năng lượng 56,0578%, tháp trung bình 2×2 lệch 6,2549%.
- Đo trên mã đã hiện thực (IIR 1998 bậc 4) ở σ = 200 px: xung giữa ảnh lệch năng lượng 0,4643%, phần dư 0,0031%; xung sát biên 0,3219% / 0,0015%; xung cách biên σ 0,4469% / 0,0017%. Lớn nhất trên σ từ 4,001 tới 200 (bước 0,25), 256 và 512 px, ba vị trí xung: 0,4885% / 0,0038% (ngưỡng 1% cho cả hai).

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key  - [ ] tooltip  - [ ] guide `06-retouch-da`  - [ ] bàn phím/tương phản

## 5. Hiến chương
- [ ] Điều 1, 2, 3, 4, 5, 6, 7.1, 7.3, 7.4, 9, 10, 11, 12 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Q1–Q12 đã chốt trong SPEC-R01 §9 và CHG-0072. Bằng chứng triển khai còn chờ: tái lập fixture legacy và cache preview/export; parity/benchmark Tier A/B/C; golden và BAP có duyệt.
- BLK-002: cần dữ liệu có release và đủ số đo hợp lệ cho cả bốn nhóm Monk. Ghi rõ nhóm thiếu; mặc định liên quan chờ gate đạt.
- AI backend/model, FR-095, làm mịn thân/cổ, Contrast Curve và sắp xếp lại lớp hoãn sau v1. AC-R01-15 chỉ kiểm tương thích đọc.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
