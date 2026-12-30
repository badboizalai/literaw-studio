---
id: VER-R03
spec: SPEC-R03
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-R03 (Đều màu da, khử đỏ, tông da)

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-R03-01 | REQ-R03-01, REQ-R03-21 | TC-UNIT-SKIN-070, TC-UNIT-SKIN-071, TC-GOLD-SKIN-070 | Một phần: TC-UNIT-SKIN-071 đạt (T-R03-01); TC-UNIT-SKIN-070 đạt trên CPU cho `skin_tone` (3 test: identity, alpha bán trong/opacity, phạm vi mask); GOLD-070 chưa chạy | `crates/literaw-retouch/tests/{tone_params,tone_apply}.rs`, `crates/literaw-io/tests/sidecar_migrate.rs` |
| AC-R03-02 | REQ-R03-02, REQ-R03-03, REQ-R03-11 | TC-GOLD-SKIN-070, TC-UNIT-SKIN-072 | TC-UNIT-SKIN-072 đạt (chỉ CPU thư viện, chưa nối N15 cho tới T-R03-08). Trên SYN-TONE với `protect_weight`, chênh vùng giảm 30,5–31,1 %, dải M giảm 33,0–34,1 %, ửng còn 72,2–72,8 %, ΔL ≤ 1e-6. CPU lấy tâm elip ở trung điểm giữa gò má và `eye_corner_outer_*` của M03. Vị trí này và GOLD-070 chờ Imaging xác nhận trên G3 | `crates/literaw-retouch/tests/tone_even.rs` |
| AC-R03-03 | REQ-R03-04, REQ-R03-09 | TC-GOLD-SKIN-071 | **Chưa đạt** (theo [CHG-0084](../../changes/CHG-0084-r03-body-match-target/proposal.md), chỉ CPU thư viện, chưa nối N15 cho tới T-R03-08). Preset CPU đạt trên SYN-TONE và mẫu buộc hạ Amount (2 test, T-R03-04). `body_match` giảm ΔE00 đơn điệu, ΔL ≤ 0,04, vùng > 4·face_h giữ nguyên, alpha đối chứng giảm ≥ 40 % cả bốn nhóm (54,5/58,7/60,7/51,4 %). Với `protect_weight` ở 100, ΔE00 giảm 36,9/42,8/42,7/22,1 % (L* 75/62/48/32; chênh 20,7 điểm %, rủi ro công bằng còn mở); CI giữ mốc chống hồi quy −2 điểm % (34,9/40,8/40,7/20,1 %) và giữ phép thử 40 % ở `ignore` trỏ tới CHG-0084 chờ `IMP-COL-008` và G3 | `crates/literaw-retouch/tests/{tone_apply,tone_even}.rs`, [CHG-0084](../../changes/CHG-0084-r03-body-match-target/proposal.md) |
| AC-R03-04 | REQ-R03-05, REQ-R03-12 | TC-UNIT-SKIN-073, TC-GOLD-SKIN-072 | **Chưa đạt** ở mạch mảnh nhóm L* 32 (theo [CHG-0088](../../changes/CHG-0088-r03-thin-vessel-redness/proposal.md); chỉ CPU thư viện, chưa nối N15 cho tới T-R03-08). TC-UNIT-SKIN-073 đạt (3 test). SYN-TONE ở W_f = 512 với `protect_weight`, Amount 100, nhóm L* 75/62/48/32: vùng đỏ giảm 69,5/73,2/72,6/59,6 %; mạch giảm 54,9/59,0/56,7/**37,8 %** (mục tiêu ≥ 50 %); ΔL* tối đa 0,35/0,30/0,02/0,24; hue đổi 0,86/0,78/0,80/1,01°. Nhóm L* 32 bị chặn bởi trọng số P08 trung bình 0,51 trên mạch. CI giữ mốc chống hồi quy 35,8 % cho nhóm này và giữ phép thử 50 % ở `ignore` chờ `IMP-COL-008` và G3 (BLK-002). Khi w = 1, mức giảm so với đỏ tổng hợp biết trước là 90,5–93,0 %; trần 90 % trong 073 tính trên đỏ dư `a − a_b` của REQ-R03-05 | `crates/literaw-retouch/tests/tone_redness.rs` |
| AC-R03-05 | REQ-R03-06, REQ-R03-07 | TC-UNIT-SKIN-074, TC-GOLD-SKIN-073 | TC-UNIT-SKIN-074 đạt (5 test, sai số ứng viên ≤ 1e-5); GOLD-073 chờ G3 | `crates/literaw-retouch/tests/tone_preset.rs` |
| AC-R03-06 | REQ-R03-08 | TC-GOLD-SKIN-073, TC-UNIT-SKIN-075 | TC-UNIT-SKIN-075 đạt (6 test, 101 mức Amount trên ROI sinh và bốn nhóm SYN-TONE); GOLD-073 chờ G3 | `crates/literaw-retouch/tests/tone_caps.rs` |
| AC-R03-07 | REQ-R03-10 | TC-GOLD-SKIN-074 | Chờ G3; đo thăm dò hue trên SYN-TONE | [Báo cáo preset CPU](../../../docs/08-qa/reports/tone-presets-r03.md) |
| AC-R03-08 | REQ-R03-13, REQ-R03-14 | TC-INT-SKIN-070 | Chưa chạy | |
| AC-R03-09 | REQ-R03-15 | TC-INT-SKIN-071 | Chưa chạy | |
| AC-R03-10 | REQ-R03-16 | TC-GOLD-SKIN-075 | Chưa chạy | |
| AC-R03-11 | REQ-R03-17 | TC-E2E-SKIN-070 | Chưa chạy | |
| AC-R03-12 | REQ-R03-18, REQ-R03-19 | TC-INT-SKIN-072, TC-PERF-SKIN-070 | Một phần: TC-INT-SKIN-072 đạt ở cấp kernel (chưa có lời gọi sản phẩm trong N15 cho tới T-R03-08) trên bốn nhóm SYN-TONE. ΔE00 p99 lớn nhất (mục tiêu ≤ 0,05): Windows DX12/Vulkan — NVIDIA RTX 5070 Ti (Tier A) 0,000089 / 0,000092, AMD Radeon iGPU 0,000097 / 0,000097, Microsoft Basic Render Driver (DX12 WARP, Tier C/CI) 0,000375; WSL Vulkan llvmpipe (Tier C) 0,000102. Layout Rust/WGSL khớp cả ba pass, RGBA giữ đúng bit khi hiệu chỉnh bằng 0. Chờ máy chuẩn Tier B rời, tích hợp N15 cùng đối chiếu tile/preview/export (T-R03-08) và TC-PERF-SKIN-070 (T-R03-11) | `cargo test -p literaw-gpu --test tone_parity -- --nocapture` (WSL + Windows DX12/Vulkan/WARP), `crates/literaw-gpu/tests/tone_parity.rs` |
| AC-R03-13 | REQ-R03-20 | TC-INT-SKIN-073 | Chưa chạy | |
| AC-R03-14 | REQ-R03-22 | TC-E2E-SKIN-071 | Chưa chạy | |
| AC-R03-15 | REQ-R03-23 | TC-INT-SKIN-074 | Chưa chạy | |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Kéo slider R03 → frame | ≤ 16/33/60 ms (A/B/C) | | | |
| Mức tăng ΔE00 mặt–cổ ở lớp preset all_skin | ≤ +0,5 khi có số đo | SYN-TONE tối đa +0,499984. Mẫu buộc hạ Amount: +1,801065 tại 100%, còn +0,499501 tại 15,7471%. | CPU WSL, Lab D50 MT-1 | Đạt |
| Phần R03 trong frame | ≤ 5 ms Tier B | | | |
| Render 24MP | ≤ 0,5 s Tier B / ≤ 1,2 s CPU | | | |
| Giảm chênh màu vùng (even 70) | ≥ 30 % | 30,5–31,1 % (SYN-TONE, `protect_weight`) | CPU WSL | Đạt trên SYN-TONE; chờ G3 |
| a*-dư sau redness 100 | giảm 50–90 %; mạch ≥ 50 % | SYN-TONE W_f = 512, `protect_weight`: vùng đỏ 59,6–73,2 %; mạch 54,9/59,0/56,7/37,8 % (L* 75/62/48/32) | CPU WSL, Lab D50 MT-1 | Vùng đỏ đạt; mạch chưa đạt ở L* 32 |
| Trần preset (Δh, C*, ΔL*) | ≤ 4° · [0,85; 1,10] · ≤ +6 / +4 corporate | SYN-TONE đạt 4,0000° · [0,8500; 1,1000] · +3,3539 | CPU WSL | Đạt trên SYN-TONE; chờ G3 |
| Hue trong 42–55° sau preset | ≥ 95 % mặt | | | |
| Bias Monk (Δh / ΔL*/L* / mức giảm) | ≤ 1° / ≤ 5 điểm % / ≤ 5 điểm % | | | |

## 3. Golden/Ảnh
- Golden tại `testdata/golden/tone/` — người duyệt: ___ · [Báo cáo số đo SYN-TONE (T-R03-03)](../../../docs/08-qa/reports/tone-presets-r03.md) · G3 và xác nhận Imaging/Trend Curator còn chờ BLK-002

## 4. Monk và BAP rút gọn mỗi preset
Ghi CI95, số mặt hợp lệ và số bị loại ở bốn nhóm Monk. Yêu cầu n ≥ 30 hợp lệ/nhóm và BAP đạt trước khi bật từng preset. `keep` là identity.
| Preset | Người xem | Ảnh | "Da đẹp" preset 40 vs gốc | Nhóm Monk thấp nhất vs TB | Phát hành? |
|---|---|---|---|---|---|
| cool_white | | | | | |
| warm_white | | | | | |
| cream | | | | | |
| honey | | | | | |

## 5. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key  - [ ] tooltip  - [ ] guide `06-retouch-da#tong-da`  - [ ] bàn phím/NVDA  - [ ] Content duyệt nội dung đạo đức

## 6. Hiến chương
- [ ] Điều 1, 2, 3, 4, 7.1, 7.2, 7.4, 9, 10, 11, 12 đã đạt

## 7. Vấn đề tồn đọng & ngoại lệ
- Q1–Q9 đã chốt trong CHG-0078. S1/S2 duyệt đặc tả và kế hoạch. Còn chờ golden/BAP/Monk trên ảnh có release (BLK-002), chất lượng mask Reduced, parity/tile và hiệu năng trên Tier A/B/C. Nhãn và tooltip sẽ kiểm cùng T-R03-10.
- [CHG-0084](../../changes/CHG-0084-r03-body-match-target/proposal.md) (duyệt 2026-12-30): giữ nguyên ngưỡng 40 % của AC-R03-03 và công thức P08; AC-R03-03 giữ trạng thái **chưa đạt** với phép thử 40 % P08 ở `ignore`. Chênh 20,7 điểm % giữa các nhóm L* trên SYN-TONE (nhóm L* 32 giảm thấp nhất 22,1 %) là rủi ro công bằng còn mở; `IMP-COL-008` phải đo lại chênh lệch này và đo trên G3 trước khi bỏ `ignore`. Phần CPU của `skin_even` chưa có lời gọi sản phẩm cho tới T-R03-08 (N15).
- [CHG-0088](../../changes/CHG-0088-r03-thin-vessel-redness/proposal.md) (duyệt 2026-12-30): giữ nguyên ngưỡng của AC-R03-04. Chênh mức giảm giữa các nhóm L* trên SYN-TONE là 13,6 điểm % (vùng đỏ) và 21,2 điểm % (mạch), cao hơn gate 5 điểm % của REQ-R03-16. Đây là rủi ro công bằng còn mở, cùng nguyên nhân trọng số P08 với CHG-0084; đo lại sau `IMP-COL-008` và trên G3. `skin_redness` CPU chưa có lời gọi sản phẩm cho tới T-R03-08 (N15).

## 8. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
