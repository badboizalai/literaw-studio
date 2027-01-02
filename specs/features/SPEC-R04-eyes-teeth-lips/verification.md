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
| AC-R04-01 | REQ-R04-01, REQ-R04-19 | TC-UNIT-FEAT-001, TC-UNIT-FEAT-002, TC-GOLD-FEAT-002 | Một phần: TC-UNIT-FEAT-001 đạt (T-R04-01, 5 test: serde, schema sinh, validate, legacy/sidecar v3/History, defaults/caps; chưa nối N15/IPC); TC-UNIT-FEAT-002 đạt phần `eye_enhance` CPU (T-R04-03, identity/tách tham số; chưa nối N15/GPU/IPC); TC-GOLD-FEAT-002 chưa chạy | `crates/literaw-retouch/tests/feature_params.rs`, `crates/literaw-retouch/tests/feature_eye.rs` |
| AC-R04-02 | REQ-R04-02, REQ-R04-15 | TC-INT-FEAT-001, TC-GOLD-FEAT-001 | Một phần: TC-INT-FEAT-001 đạt cho `eye_enhance` trên executor CPU dùng chung (T-R04-06): hai mặt, chỉ mặt có `face_ref` đổi, vùng đổi nằm ở cả hai bên biên tile, ΔE00 tile/full lớn nhất 0 khi tắt sharpen của N10D (tile trong test không có halo). Chưa kiểm răng và môi qua N15. Mã sản phẩm chưa gọi `with_feature_analysis`; việc nối thuộc T-R04-11. TC-GOLD-FEAT-001 chưa chạy | `crates/literaw-core/src/graph/develop.rs` (`feature_tests`) |
| AC-R04-03 | REQ-R04-03, REQ-R04-09 | TC-UNIT-EYE-001, TC-UNIT-EYE-002, TC-GOLD-EYE-001 | Một phần: TC-UNIT-EYE-001, TC-UNIT-EYE-002 đạt trên CPU tham chiếu (T-R04-03: lưới 11 bước × SYN, opacity 0,5, đầu vào vượt trần, sàn C*, catchlight bất biến, proptest 2048 ca; chưa nối N15/GPU/IPC); TC-GOLD-EYE-001 chưa chạy | `crates/literaw-retouch/tests/feature_eye.rs` |
| AC-R04-04 | REQ-R04-04 | TC-UNIT-EYE-003, TC-GOLD-EYE-001 | Một phần: TC-UNIT-EYE-003 đạt trên CPU tham chiếu (T-R04-03: mống mắt a,b bất biến, đồng tử bất biến, tương phản ≥ 0,85, proptest 2048 ca; chưa nối N15/GPU/IPC); TC-GOLD-EYE-001 chưa chạy | `crates/literaw-retouch/tests/feature_eye.rs` |
| AC-R04-05 | REQ-R04-05, REQ-R04-09 | TC-UNIT-EYE-004, TC-GOLD-EYE-001 | Một phần: TC-UNIT-EYE-004 đạt (T-R04-02: V > 0,5 trên mạch, < 0,2 trên nền). Khử đỏ đạt trên CPU tham chiếu với mạch tổng hợp (T-R04-03); TC-GOLD-EYE-001 chưa chạy | `crates/literaw-retouch/tests/feature_stats.rs`, `crates/literaw-retouch/tests/feature_eye.rs` |
| AC-R04-06 | REQ-R04-06 | TC-UNIT-EYE-005, TC-GOLD-EYE-001 | Một phần: TC-UNIT-EYE-005 đạt trên CPU tham chiếu theo [CHG-0094](../../changes/CHG-0094-r04-detail-energy/proposal.md) (T-R04-03: kẹp 5×5 overshoot ≤ 0,005, a, b và ngoài dải mắt bất biến; bảng 32 cấu hình IOD 80–800 px × mi 1–8 px × σ 0,5–1 px đạt ≥ +40 % với mi ≥ 2 px, σ ≤ 0,5 px và ≥ +10 % với mi 1 px hoặc 0,5 < σ ≤ 1 px; chưa nối N15/GPU/IPC); TC-GOLD-EYE-001 chưa chạy (gồm kiểm tra trực quan chống làm nét quá tay ở IOD 400–800 px) | `crates/literaw-retouch/tests/feature_eye.rs` |
| AC-R04-07 | REQ-R04-07, REQ-R04-13 | TC-INT-FEAT-002 | Đạt ở tầng phiên với mask tổng hợp (T-R04-07: lý do theo lớp/mặt, lỗi validate giữ History, răng tin cậy thấp giữ nguyên pixel). Mã sản phẩm đã cài `SkinBackend` khi mở ảnh (`session/skin/production.rs`); chưa kiểm mắt/răng/môi bằng model thật (T-R04-11). | `crates/literaw-app/tests/retouch_features_ipc.rs` |
| AC-R04-08 | REQ-R04-08, REQ-R04-09 | TC-UNIT-TEETH-001, TC-GOLD-TEETH-001 | Một phần: TC-UNIT-TEETH-001 đạt trên CPU tham chiếu (T-R04-04: lưới 11 bước × SYN-TEETH, opacity 0,5 và 1, trần §5, lợi ΔE00 ≤ 1,0, răng xanh giữ b, bỏ qua kèm lý do, đầu vào vượt trần, proptest 2048 ca; chưa nối N15/GPU/IPC); TC-GOLD-TEETH-001 chưa chạy | `crates/literaw-retouch/tests/feature_teeth.rs` |
| AC-R04-09 | REQ-R04-10, REQ-R04-11 | TC-UNIT-LIP-001, TC-GOLD-LIP-001 | Một phần: TC-UNIT-LIP-001 đạt trên CPU tham chiếu (T-R04-05: SYN-LIP tổng hợp, chroma ×0,6/×1,4 ± 0,01, Δh ±20° ± 0,5°, ΔL gloss ≤ 0,08, không đổi ngoài viền giãn 0,01·IOD, không RGB âm ở pixel đã đổi; chưa nối N15/GPU/IPC, chưa có mã sản phẩm gọi); TC-GOLD-LIP-001 chưa chạy | `crates/literaw-retouch/tests/feature_lip.rs` |
| AC-R04-10 | REQ-R04-12 | TC-INT-FEAT-003 | Đạt ở tầng phiên (T-R04-07: bảng §6.1, cap của R06 `limit`, một bước History, giữ lớp tay, không tạo `lip_color`). `limit` là bản thật, không mock; command chỉ lấy cap theo `contextId`, chưa đọc tệp profile. Mã sản phẩm đã cài `SkinBackend` khi mở ảnh (`session/skin/production.rs`); chưa kiểm mắt/răng/môi bằng model thật (T-R04-11). | `crates/literaw-app/tests/retouch_features_ipc.rs` |
| AC-R04-11 | REQ-R04-14 | TC-INT-FEAT-004 | Đạt với crop tổng hợp (T-R04-07: đúng phiên bản, null khi thiếu vùng, `capHits` > 5 %). Crop 384 lấy từ `DevelopExecutor::observe_retouch`. Mã sản phẩm đã cài `SkinBackend` khi mở ảnh (`session/skin/production.rs`); chưa kiểm mắt/răng/môi bằng model thật (T-R04-11). | `crates/literaw-app/tests/retouch_features_ipc.rs` |
| AC-R04-12 | REQ-R04-16 | TC-GOLD-FEAT-002, TC-UNIT-FEAT-003 | Một phần: TC-UNIT-FEAT-003 đạt trên Vulkan llvmpipe (3 test): p99 từng kênh Oklab lớn nhất 0,00000318, lặp bit-identical, kiểm chi tiết mắt và layout 64 B bằng naga. Còn WARP, các lớp adapter phần cứng và TC-GOLD-FEAT-002. | `crates/literaw-gpu/tests/features_parity.rs` |
| AC-R04-13 | REQ-R04-17 | TC-PERF-FEAT-001 | Một phần: bench pass GPU đã có và chạy trên llvmpipe (p95 3,379 ms, renderer phần mềm). Chưa đo GPU Tier A/B/C, frame tổng và export | `crates/literaw-retouch/benches/features_gpu.rs` |
| AC-R04-14 | REQ-R04-18 | TC-GOLD-FEAT-003, TC-E2E-FEAT-001 | Chưa chạy | |
| AC-R04-15 | REQ-R04-20 | TC-E2E-FEAT-002 | Đạt ở tầng UI (T-R04-08: 4 trường key, tooltip ≤ 80 ký tự, aria-label, bàn phím, vi/en; Vitest và Chromium với IPC giả). Chưa thử bằng NVDA thật, chưa chạy trong cửa sổ WebView2. | `ui/src/lib/panels/retouch/FeaturesPanel.test.ts`, `ui/e2e/retouch/features.spec.ts` |
| AC-R04-16 | REQ-R04-21 | TC-INT-FEAT-005 | Một phần (T-R04-07): log TRACE không chứa id mặt, bbox hay số đo; số đo không vào params. Đường mã không có lời gọi mạng; chưa đo byte mạng bằng trace. | `crates/literaw-app/tests/retouch_features_ipc.rs` |
| (contract) | L* ↔ L Oklab trên màu trung tính (CHG-0090), thống kê tất định | TC-UNIT-FEAT-004 | Đạt (T-R04-02): 7 mẫu trung tính trên nhánh căn bậc ba sai số < 1e-5; hai mẫu sắc độ khớp số đo Lab D50; thống kê trùng bit giữa 2 lần chạy và khi chạy song song; ROI thiếu/rỗng trả None | `crates/literaw-retouch/tests/feature_stats.rs` |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Phần R04 frame preview/mặt | ≤ 2 ms Tier B | p95 3,379 ms, ROI 960×640, IOD 400 px, 100 mẫu; chỉ tính pass pixel, dữ liệu đã nằm trên GPU | llvmpipe (CPU) trên Ryzen 9 9950X3D, WSL; không phải Tier B | Chưa đo Tier B |
| Thống kê lần đầu/mặt | ≤ 8 ms Tier B GPU; ≤ 30 ms CPU Tier B | CPU p95 10,9 ms (nền sạch), 12,6 ms (mô phỏng ISO 6400) | Máy dev Ryzen 9 9950X3D, WSL; không phải Tier B | Chưa đo Tier B |
| Export 24MP phần R04 | ≤ 0,15 s Tier B | | | |
| VRAM đỉnh R04 @61MP | ≤ 32 MB | | | |
| Trần cứng (bảng §5 contract) | 100 % ca | | | |
| Bias Monk (hiệu quả tương đối / Δh iris) | ≤ 5 điểm % / ≤ 1° | | | |

## 3. Golden/Ảnh
- Golden mới: `crates/literaw-testkit/tests/features_golden.rs` (dự kiến) (G3 × level 1–3, SYN) — người duyệt: ___
- Báo cáo BAP + red-flag checklist (chỉ ảnh có release): ___
- Báo cáo spike Frangi (T-R04-02), 2026-12-30: `cargo test --release -p literaw-retouch --bench feature_stats -- --ignored --nocapture`. Cảnh SYN 960×640, IOD 400 px, ROI mắt cạnh dài 512, 3 biến thể × 10 lần đo (30 mẫu mỗi dòng).

| Đầu vào | prepare p95 | Mạch: V trung vị | Mạch: V > 0,5 | Nền: V p95 | Nền: V ≥ 0,2 |
|---|---:|---:|---:|---:|---:|
| Nền sạch | 10,9 ms | 0,795 | 700/708 | 0,000 | 0/3180 |
| Mô phỏng ISO 6400 | 12,6 ms | 0,866 | 688/708 | 0,033 | 0/3180 |

  - Đo trên Ryzen 9 9950X3D qua WSL. Các chặng mắt, miệng và hai thang Frangi chạy trên luồng riêng; bản tuần tự đo được p95 22,3 và 24,8 ms trên cùng máy. Khi máy đang tải nặng, một lần đo bản tuần tự lên tới 108 ms.
  - Nhiễu ISO 6400 là mô hình tổng hợp (nhiễu hạt theo tín hiệu cộng nhiễu đọc, SNR khoảng 18:1 ở xám 18 %), không phải ảnh chụp.
  - Giữ đường Frangi. Chưa đo đường `V = 1` vì Frangi chưa trượt ngân sách. Quyết định phát hành chờ số đo CPU Tier B và Tier C.

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key  - [ ] tooltip  - [ ] guide `07-tao-dang-khuon-mat-va-co-the#mat-rang-moi`  - [ ] bàn phím/tương phản

## 5. Hiến chương
- [ ] Điều 1, 2, 3, 4, 5, 6, 7.1, 7.3, 7.4, 9, 10, 11, 12 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Gate S1/S2 chốt Q1–Q8 qua CHG-0086. Các kết quả ở trên chờ hiện thực và kiểm thử.
- T-R04-06/09 xác nhận trần Lab D50 trên lớp đã trộn, điểm bảo vệ, parity, tile và ảnh vốn vượt ngưỡng. Cấp Reduced/Basic cần số đo ship floor M04 trên dữ liệu thật.
- T-R04-09/10 ghi “không đủ dữ liệu” nếu dưới 30 số đo hợp lệ cho bất cứ nhóm Monk/chỉ số tương ứng nào (BLK-002). Khi đó gate phát hành chưa đạt.
- `EyeEnhancer::apply_prepared` nối `eye_enhance` với `prepare` (T-R04-03). T-R04-06 gọi chúng trong N15 của executor dùng chung. Ứng dụng chưa cấp mask A04 và landmark M03 qua `with_feature_analysis`, pass WGSL chưa được đường GPU gọi; cả hai thuộc T-R04-11.
- T-R04-02 và TC-PERF-FEAT-001 phải đo thực trên các Tier theo spec; ghi rõ đường Frangi hoặc V = 1 và kết quả golden/Monk trên đường được chọn. Kiểm Windows, WARP và Tier C vẫn mở.
- AC-R04-06 đã chốt tiêu chí theo [CHG-0094](../../changes/CHG-0094-r04-detail-energy/proposal.md) (duyệt 2026-12-30): TC-UNIT-EYE-005 đạt trên CPU tham chiếu với toàn bộ bảng 32 cấu hình IOD 80–800 px × mi 1–8 px × σ 0,5–1 px (≥ +40 % khi mi ≥ 2 px, σ ≤ 0,5 px; ≥ +10 % khi mi 1 px hoặc 0,5 < σ ≤ 1 px; bỏ cận trên 80 %; overshoot ≤ 0,005 L và ngoài dải mắt bất biến). `TC-GOLD-EYE-001` còn chờ T-R04-09 (gồm kiểm tra trực quan chống làm nét quá tay ở IOD 400–800 px).
- R04 tích hợp N15 dùng chung qua T-P11-19 và IPC của T-R01-10. G-12 của R06 ở mức vàng theo Gate G0; kích hoạt sản phẩm chờ tích hợp và các gate trên.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
