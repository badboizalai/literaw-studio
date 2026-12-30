---
id: VER-R04
spec: SPEC-R04
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-R04 (Mắt, răng, môi)

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-R04-01 | REQ-R04-01, REQ-R04-19 | TC-UNIT-FEAT-001, TC-UNIT-FEAT-002, TC-GOLD-FEAT-002 | Một phần: TC-UNIT-FEAT-001 đạt (T-R04-01, 5 test); TC-UNIT-FEAT-002 đạt phần `eye_enhance` CPU (T-R04-03, identity/tách tham số; chưa nối N15/GPU/IPC); TC-GOLD-FEAT-002 chưa chạy | `crates/literaw-retouch/tests/feature_params.rs`, `crates/literaw-retouch/tests/feature_eye.rs` |
| AC-R04-02 | REQ-R04-02, REQ-R04-15 | TC-INT-FEAT-001, TC-GOLD-FEAT-001 | Chưa chạy | |
| AC-R04-03 | REQ-R04-03, REQ-R04-09 | TC-UNIT-EYE-001, TC-UNIT-EYE-002, TC-GOLD-EYE-001 | Một phần: TC-UNIT-EYE-001, TC-UNIT-EYE-002 đạt trên CPU tham chiếu (T-R04-03: lưới 11 bước × SYN, opacity 0,5, đầu vào vượt trần, sàn C*, catchlight bất biến, proptest 2048 ca; chưa nối N15/GPU/IPC); TC-GOLD-EYE-001 chưa chạy | `crates/literaw-retouch/tests/feature_eye.rs` |
| AC-R04-04 | REQ-R04-04 | TC-UNIT-EYE-003, TC-GOLD-EYE-001 | Một phần: TC-UNIT-EYE-003 đạt trên CPU tham chiếu (T-R04-03: mống mắt a,b bất biến, đồng tử bất biến, tương phản ≥ 0,85, proptest 2048 ca; chưa nối N15/GPU/IPC); TC-GOLD-EYE-001 chưa chạy | `crates/literaw-retouch/tests/feature_eye.rs` |
| AC-R04-05 | REQ-R04-05, REQ-R04-09 | TC-UNIT-EYE-004, TC-GOLD-EYE-001 | Chưa chạy (phần khử mạch CPU đã kiểm trên mạch tổng hợp trong T-R04-03; Frangi TC-UNIT-EYE-004 chờ T-R04-02; TC-GOLD-EYE-001 chưa chạy) | `crates/literaw-retouch/tests/feature_eye.rs` |
| AC-R04-06 | REQ-R04-06 | TC-UNIT-EYE-005, TC-GOLD-EYE-001 | Một phần: TC-UNIT-EYE-005 đạt trên CPU tham chiếu (T-R04-03: kẹp 5×5 overshoot ≤ 0,005, a, b và ngoài dải mắt bất biến; chưa nối N15/GPU/IPC). Mức tăng năng lượng tần cao 40–80 % CHƯA đạt trên mẫu tổng hợp: đo +22 % ở IOD 80 px; TC-GOLD-EYE-001 chưa chạy | `crates/literaw-retouch/tests/feature_eye.rs` |
| AC-R04-07 | REQ-R04-07, REQ-R04-13 | TC-INT-FEAT-002 | Chưa chạy | |
| AC-R04-08 | REQ-R04-08, REQ-R04-09 | TC-UNIT-TEETH-001, TC-GOLD-TEETH-001 | Một phần: TC-UNIT-TEETH-001 đạt trên CPU tham chiếu (T-R04-04: lưới 11 bước × SYN-TEETH, opacity 0,5 và 1, trần §5, lợi ΔE00 ≤ 1,0, răng xanh giữ b, bỏ qua kèm lý do, đầu vào vượt trần, proptest 2048 ca; chưa nối N15/GPU/IPC); TC-GOLD-TEETH-001 chưa chạy | `crates/literaw-retouch/tests/feature_teeth.rs` |
| AC-R04-09 | REQ-R04-10, REQ-R04-11 | TC-UNIT-LIP-001, TC-GOLD-LIP-001 | Một phần: TC-UNIT-LIP-001 đạt trên CPU tham chiếu (T-R04-05: SYN-LIP tổng hợp, chroma ×0,6/×1,4 ± 0,01, Δh ±20° ± 0,5°, ΔL gloss ≤ 0,08, không đổi ngoài viền giãn 0,01·IOD, không RGB âm ở pixel đã đổi; chưa nối N15/GPU/IPC, chưa có mã sản phẩm gọi); TC-GOLD-LIP-001 chưa chạy | `crates/literaw-retouch/tests/feature_lip.rs` |
| AC-R04-10 | REQ-R04-12 | TC-INT-FEAT-003 | Chưa chạy | |
| AC-R04-11 | REQ-R04-14 | TC-INT-FEAT-004 | Chưa chạy | |
| AC-R04-12 | REQ-R04-16 | TC-GOLD-FEAT-002, TC-UNIT-FEAT-003 | Chưa chạy | |
| AC-R04-13 | REQ-R04-17 | TC-PERF-FEAT-001 | Chưa chạy | |
| AC-R04-14 | REQ-R04-18 | TC-GOLD-FEAT-003, TC-E2E-FEAT-001 | Chưa chạy | |
| AC-R04-15 | REQ-R04-20 | TC-E2E-FEAT-002 | Chưa chạy | |
| AC-R04-16 | REQ-R04-21 | TC-INT-FEAT-005 | Chưa chạy | |
| (contract) | L* ↔ L Oklab, thống kê tất định | TC-UNIT-FEAT-004 | Chưa đạt phần xấp xỉ: sai số 0,62439204 tại C*ab 14,96570694 (yêu cầu < 0,6). Thống kê tất định và ROI thiếu/rỗng chờ duyệt | [CHG-0089: số đo và mã tái hiện](../../changes/CHG-0089-r04-oklab-lightness-bound/proposal.md) |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Phần R04 frame preview/mặt | ≤ 2 ms Tier B | | | |
| Thống kê lần đầu/mặt | ≤ 8 ms Tier B | | | |
| Export 24MP phần R04 | ≤ 0,15 s Tier B | | | |
| VRAM đỉnh R04 @61MP | ≤ 32 MB | | | |
| Trần cứng (bảng §5 contract) | 100 % ca | | | |
| Bias Monk (hiệu quả tương đối / Δh iris) | ≤ 5 điểm % / ≤ 1° | | | |

## 3. Golden/Ảnh
- Golden mới: `crates/literaw-testkit/tests/features_golden.rs` (dự kiến) (G3 × level 1–3, SYN) — người duyệt: ___
- Báo cáo BAP + red-flag checklist (chỉ ảnh có release): ___
- Báo cáo spike Frangi (T-R04-02): ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key  - [ ] tooltip  - [ ] guide `07-tao-dang-khuon-mat-va-co-the#mat-rang-moi`  - [ ] bàn phím/tương phản

## 5. Hiến chương
- [ ] Điều 1, 2, 3, 4, 5, 6, 7.1, 7.3, 7.4, 9, 10, 11, 12 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Gate S1/S2 chốt Q1–Q8 qua CHG-0086. Các kết quả ở trên chờ hiện thực và kiểm thử.
- T-R04-06/09 xác nhận trần Lab D50 trên lớp đã trộn, điểm bảo vệ, parity, tile và ảnh vốn vượt ngưỡng. Cấp Reduced/Basic cần số đo ship floor M04 trên dữ liệu thật.
- T-R04-09/10 ghi “không đủ dữ liệu” nếu dưới 30 số đo hợp lệ cho bất cứ nhóm Monk/chỉ số tương ứng nào (BLK-002). Khi đó gate phát hành chưa đạt.
- T-R04-02 và TC-PERF-FEAT-001 phải đo thực trên các Tier theo spec; ghi rõ đường Frangi hoặc V = 1 và kết quả golden/Monk trên đường được chọn. Kiểm Windows, WARP và Tier C vẫn mở.
- AC-R04-06: mô phỏng 1-D công thức §3.4 (mi Gauss σ 0,5–4 px, IOD 80–600 px) cho tỉ lệ năng lượng tần cao ×0,95 đến ×3,65, tức phụ thuộc cỡ mặt và độ dày mi. Trước TC-GOLD-EYE-001 cần chốt IOD, độ dày mi và cách đo; nếu không thì đề xuất CHG.
- R04 tích hợp N15 dùng chung qua T-P11-19 và IPC của T-R01-10. G-12 của R06 ở mức vàng theo Gate G0; kích hoạt sản phẩm chờ tích hợp và các gate trên.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
