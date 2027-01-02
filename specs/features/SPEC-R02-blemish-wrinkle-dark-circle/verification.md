---
id: VER-R02
spec: SPEC-R02
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-R02 (Khuyết điểm và quầng thâm)

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-R02-01 | REQ-R02-01, REQ-R02-02, REQ-R02-03 | TC-UNIT-BLM-001 | Đạt (3 test CPU). Tìm đủ 25/25 đốm hợp lệ có c ≥ 2,6. Không có đề xuất trong vùng loại trừ. Reduced chạy khi thiếu plane Hair. Hai lần dò cho cùng danh sách và thứ tự. | `cargo test -p literaw-retouch --test blemish_detect` |
| AC-R02-01 | REQ-R02-01, REQ-R02-02, REQ-R02-03 | TC-UNIT-BLM-002 | Đạt (4 test trên Vulkan llvmpipe). Hai lần chạy GPU khớp CPU về 43 ID đề xuất và thứ tự trên SYN-BLEM. Sai số đáp ứng LoG tuyệt đối lớn nhất 6,20 × 10⁻⁶ (giới hạn 10⁻⁴). Đã kiểm tra cực trị bằng nhau và cực trị giáp biên dải ROI. API thư viện dùng Gaussian, độ tròn, tương phản và kind từ CPU. Tích hợp IPC thuộc T-R02-07. | `cargo test -p literaw-gpu --test blemish_parity -- --nocapture` |
| AC-R02-02 | REQ-R02-04, REQ-R02-05 | TC-UNIT-BLM-003 | Đạt (4 test CPU). Phân loại đúng ≥ 95 % đốm SYN-BLEM ở ba tông da và cho cùng kết quả tại mức phơi sáng ×0,5, ×1, ×2. Cả 30 chấm trong cụm là `freckle_field`, được giữ mặc định. Đã kiểm tra mật độ, độ đồng đều màu, năng lượng P của sẹo sáng, điểm tin cậy và gợi ý chọn. | `cargo test -p literaw-retouch --test blemish_kinds` |
| AC-R02-03 | REQ-R02-06 | TC-INT-BLM-001 | Hoãn sau v1 | |
| AC-R02-04 | REQ-R02-07, REQ-R02-08, REQ-R02-22 | TC-INT-BLM-002, TC-E2E-BLM-001 | Đạt phần node (2 test CPU), phần IPC (mock backend trong `retouch_blemish_ipc`) và phần UI unit (`BlemishReview.test.ts`, 5 test Vitest: dò đồng bộ/bất đồng bộ, cập nhật overlay ngay khi bật/tắt, áp dụng `proposalIds` + `deselectedIds`, thông báo `info_no_source`, chỉnh `blemish_amount` và `dark_circle_amount`). Tệp E2E `ui/e2e/retouch/blemish.spec.ts` đã viết cho CI (Playwright Chromium không chạy cục bộ trên WSL này vì thiếu `libnspr4.so`). Nối node vào executor preview/export thuộc T-R02-15. | `cargo test -p literaw-core --test retouch_blemish_node -- --nocapture`; `pnpm -C ui exec vitest run --configLoader runner src/lib/panels/retouch/BlemishReview.test.ts` |
| AC-R02-05 | REQ-R02-09, REQ-R02-10, REQ-R02-11 | TC-UNIT-BLM-004 | Đạt (4 test CPU). Kiểm toàn đĩa nguồn theo ngưỡng da, owner, protect và giao đĩa ứng viên. Chọn theo chi phí và hòa theo góc. Heal Poisson M06 dùng nguồn đã lưu, ROI có halo và feather 0,4r. Tỷ số năng lượng P đĩa/vành là 1,0023 trên ảnh tổng hợp (đích 0,7–1,3). Thiếu nguồn thì không gọi engine và pixel giữ nguyên bit. Ghép lớp N15 thuộc T-R02-06. | `cargo test -p literaw-retouch --test blemish_heal -- --nocapture` |
| AC-R02-05 | REQ-R02-09, REQ-R02-10, REQ-R02-11, REQ-R02-18 | TC-GOLD-BLM-001 | Đạt phần tổng hợp theo CHG-0106 (2 test CPU). Cảnh 4 đốm ở W_f = 384 có TRS level 0/1/2/3 lần lượt 1,000000 / 0,992293 / 0,980887 / 0,980887. Ở W_f = 560, TRS là 1,000000 / 0,991070 / 0,977499 / 0,977499. SYN-BLEM đạt ΔE00 trung bình vành biên tối đa 0,211378, độ lớn bước ΔL tối đa 0,015078 và E(P) đĩa/vành trong [0,7028; 1,2096]. TRS trước → sau ở level 1, level 2/3 và 25 điểm lần lượt là 0,983785 / 0,949774 / 0,921636 tại W_f = 384 và 0,981176 / 0,940992 / 0,911048 tại W_f = 560. Tỷ số thực đo/oracle thấp nhất 0,996577 và TRS so với da sạch thấp nhất 1,030128. Gate ảnh thật G3 chờ bộ ảnh có release (T-R02-12). | `cargo test -p literaw-testkit --test blemish_golden -- --nocapture` |
| AC-R02-06 | REQ-R02-12, REQ-R02-15 | TC-INT-BLM-003, TC-GOLD-BLM-002 | Đạt một phần (TC-INT-BLM-003): level 1–3, cổng công bằng đóng/mở, nốt ruồi không tự chọn, lớp tay giữ nguyên, một bước History. Chỉ kiểm với `SkinBackend` tiêm trong test (mặt tổng hợp): chưa có mã sản phẩm nào cài backend hay `FaceIpcState`, nên chưa dùng được trên ảnh thật. TC-GOLD-BLM-002 (tổng hợp, CPU): ma trận mặc định level × Context Profile khớp §6.1; amount 50 lệch trung điểm tuyến tính tối đa ΔE00 0,000002 (giới hạn 0,5). Chưa chạy trên bộ BAP. Context Profile theo id, chưa đọc tệp profile. | `cargo test -p literaw-app --test retouch_blemish_ipc`; `cargo test -p literaw-testkit --test blemish_golden` |
| AC-R02-07 | REQ-R02-13 | TC-UNIT-SKIN-040, TC-GOLD-SKIN-040 | Hoãn sau v1 | |
| AC-R02-08 | REQ-R02-14 | TC-UNIT-SKIN-041 | Đạt trên ảnh tổng hợp (5 test CPU, 1 test GPU, 2 test node). Ở amount 100, B1 tính lại sau lớp vượt L_ref tối đa 0,0056 (giới hạn 0,01) khi vùng sáng dưới mắt chuyển mềm. Với đốm sáng gắt (+0,20 L trong khoảng 0,03·W_f), B1 tính lại vượt 0,018 do bộ lọc gộp điểm lân cận, còn B1 + ΔL của từng pixel vẫn ≤ L_ref. ΔL ≤ 0,10 và pixel có B1 trên L_ref không tăng L. Năng lượng P đổi 0,36 %. C*ab bằng 0,841 lần má. ΔE00 dưới mắt–má giảm 37,5 % (50) và 72,1 % (100). Hai má hỏng thì ảnh giữ nguyên bit. Sai số GPU/CPU lớn nhất 7,75 × 10⁻⁷ tuyến tính trên Vulkan llvmpipe. Chưa có đường chạy sản phẩm nào gọi node, việc nối vào executor preview/export thuộc T-R02-15. | `cargo test -p literaw-retouch --test skin_dark_circle -- --nocapture`; `cargo test -p literaw-gpu --test dark_circle_parity -- --nocapture`; `cargo test -p literaw-core --lib dark_circle` |
| AC-R02-08 | REQ-R02-14 | TC-GOLD-SKIN-041 | Đạt phần tổng hợp (CPU), chưa chạy trên G3 và chưa có người duyệt golden. ΔE00 dưới mắt–má giảm 40,5 % (50) và 78,0 % (100); B1 tính lại vượt L_ref tối đa 0,008; P đổi khoảng 1 %; amount 0 giữ nguyên bit. C*ab so với má: 0,87 ở 100, nhưng chỉ 0,78 ở 50 (dưới 0,8) với cảnh mất 30 % chroma, nên test chỉ chặn 0,8 ở 100 (cần Imaging xác nhận cách đọc AC). Đốm sáng gắt hơn (+0,15 trong elip nhỏ) làm B1 tính lại vượt 0,012. | `cargo test -p literaw-testkit --test blemish_golden -- --nocapture` |
| AC-R02-09 | REQ-R02-16 | TC-GOLD-BLM-003 | Chưa chạy | |
| AC-R02-10 | REQ-R02-17 | TC-GOLD-BLM-004 | Chưa chạy | |
| AC-R02-11 | REQ-R02-19, REQ-R02-20 | TC-INT-BLM-004 | Đạt (TC-INT-BLM-004, 2 test): mặt nhỏ, profile, kết quả dò cũ, hủy job, giới hạn đối số, upsert không đổi `spots`, `wrinkle` bị từ chối. Chỉ kiểm với `SkinBackend` tiêm trong test (mặt tổng hợp): chưa có mã sản phẩm nào cài backend hay `FaceIpcState`, nên chưa dùng được trên ảnh thật. | `cargo test -p literaw-app --test retouch_blemish_ipc` |
| AC-R02-12 | REQ-R02-21 | TC-PERF-BLM-001, TC-PERF-BLM-002 | Đã đo phần dò của TC-PERF-BLM-001 trên Vulkan llvmpipe. Mỗi kịch bản có 20 mẫu ở bản release, gồm LoG, lọc và kind tại L1 (W_f = 750 px). p95 230,10 ms cho một mặt 24 MP và 1.411,33 ms tổng cho sáu mặt 45 MP. Phép đo bắt đầu từ ROI SYN-BLEM đã dựng. Đo thêm đường CPU tham chiếu (release, máy đang tải nặng, load ~28): dò 24 MP một mặt p95 443 ms, sáu mặt 45 MP tổng 1.280 ms; heal 50 điểm preview 83 ms (ngân sách 900); bật/tắt 1 điểm 2,8 ms; dark_circle preview 1,7 ms (ngân sách 40); riêng các lớp R02 khi xuất 24 MP 392 ms (ngân sách 3 s), 45 MP sáu mặt 441 ms. Không gồm decode/encode. Tier A/B/C (GPU) chưa đo. | `cargo test --release -p literaw-gpu --test blemish_parity benchmark_24mp_one_face_and_45mp_six_faces -- --ignored --nocapture`; `cargo test --release -p literaw-retouch --bench blemish -- --ignored --nocapture --test-threads=1` |
| AC-R02-13 | REQ-R02-23 | TC-INT-BLM-005 | Đạt một phần (TC-INT-BLM-005): `blemish_healed`, `heal_area_pct` (tổng đĩa 1,6r, không trừ phần chồng), `wrinkle_factor` = 0. `dark_circle_dl` lấy từ `SkinBackend::measure`; chưa có phép đo thật. Chỉ kiểm với `SkinBackend` tiêm trong test (mặt tổng hợp): chưa có mã sản phẩm nào cài backend hay `FaceIpcState`, nên chưa dùng được trên ảnh thật. | `cargo test -p literaw-app --test retouch_blemish_ipc` |
| AC-R02-14 | REQ-R02-24 | TC-E2E-BLM-002 | Đạt phần UI unit và i18n (`BlemishReview.test.ts`, `pnpm i18n:check` 0 lỗi): nhãn vi/en đọc đủ "loại, độ tin cậy %, trạng thái", bật/tắt bằng phím Space và Tab, hình overlay theo trạng thái (tròn đặc = chọn, tròn rỗng = bỏ, tam giác = giữ mặc định), đủ 4 trường tooltip ≤ 80 ký tự và đã sửa `retouch.heal.auto_detect` sang heuristic. `ui/e2e/retouch/blemish.spec.ts` chạy trên CI; kiểm thực tế với NVDA trên Windows còn mở. | `pnpm -C ui exec vitest run --configLoader runner src/lib/panels/retouch/BlemishReview.test.ts`; `pnpm i18n:check` |
| AC-R02-15 | REQ-R02-25 | TC-INT-BLM-006 | Đạt phần manifest (6 test `beauty-eval`) và phần log (TC-INT-BLM-006): log và `Debug` không có tọa độ hay đường dẫn. Đường IPC không có mã mạng nhưng chưa đo byte mạng. Thu thập ảnh thật có release (BLK-002) còn mở. | `cargo test -p beauty-eval --test blemish_manifest`, `cargo test -p literaw-app --test retouch_blemish_ipc` |
| (contract) | schema/params | TC-UNIT-BLM-005 | Đạt (7 test) | `cargo test -p literaw-retouch --test blemish_params`; `cargo run -p gen-contracts` không đổi thêm |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Dò 1 mặt 24MP | ≤ 400 ms Tier B / ≤ 1,2 s CPU | CPU tham chiếu p95 388 ms, trung vị 333 ms (20 lần, W_f = 1500 px ở L0, dò ở L1, trước T-R02-03 nên phép đo bỏ qua kind và dựng pyramid). Đường WGSL trên llvmpipe p95 230,10 ms, trung vị 224,10 ms (20 lần, gồm kind). | Ryzen 9 9950X3D, WSL2, bản release | CPU đạt trong phạm vi đã đo. Cổng Tier B còn mở. |
| Heal 50 điểm preview | ≤ 300 ms Tier B | | | |
| Bật/tắt điểm → frame | ≤ 33 ms Tier B | | | |
| Recall / precision heuristic | ≥ 0,75 / ≥ 0,80 | | | |
| Nốt ruồi bị tự chọn | ≤ 2 % | | | |
| Bias Monk recall/precision | ≤ 5 điểm % | | | |

## 3. Golden/Ảnh
- Golden mới `golden/blemish/` — người duyệt: ___
- Spike nhãn sớm (T-R02-02) chưa đo được recall/precision trên ảnh thật vì chưa có bộ nhãn kèm release kiểm thử (BLK-002). Kết quả SYN-BLEM kiểm chứng bộ dò CPU. Cổng chất lượng DEC-075 còn chờ phép đo trên ảnh có nhãn.

## 4. i18n / Tooltip / Guide / A11y
- [x] vi/en đủ key  - [x] tooltip  - [x] guide `06-retouch-da#xoa-vat-the`  - [ ] bàn phím/NVDA (đã kiểm bàn phím/ARIA trong Vitest; NVDA thực tế trên Windows còn mở)

## 5. Hiến chương
- [ ] Điều 1, 2, 3, 4, 7.1, 7.3, 7.4, 8, 9, 10, 11, 12 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Q1–Q9 đã đóng (spec §9, CHG-0077). Còn chờ bằng chứng: engine heal M06 và FTO, bộ nhãn BLK-002, BAP, ngân sách Tier A/B/C.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
