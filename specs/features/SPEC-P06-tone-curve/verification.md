---
id: VER-P06
spec: SPEC-P06
status: Draft
date: 2026-12-25
---
# Báo cáo kiểm chứng — SPEC-P06

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-P06-01 | REQ-P06-01, -02 | TC-UNIT-CRV-001 | Đạt (CHG-0026) | `cargo test -p literaw-color curvespace`: 6 đạt; 1e-5 khi max(M_in·x) ≤ 16, 1e-4 phần còn lại |
| AC-P06-02 | REQ-P06-03 | TC-UNIT-CURVE-001, -002, -003, -004 | Đạt | `cargo test -p literaw-core --test curve_pchip`: 8 đạt; proptest 10⁴ |
| AC-P06-03 | REQ-P06-04 | TC-UNIT-CURVE-005, TC-UNIT-CRV-002 | Đạt (mức validate) | `curve_pchip`: JSON Pointer đúng, y giảm hợp lệ; `dev_set_params`/`paramsVersion` chưa kiểm qua IPC |
| AC-P06-04 | REQ-P06-05 | TC-UNIT-CRV-003 | Đạt | `cargo test -p literaw-core --test curve_parametric`: 4 đạt; proptest 10⁴ |
| AC-P06-05 | REQ-P06-06, -08 | TC-UNIT-CRV-004, TC-GOLD-CRV-001 | Đạt trên G1 tổng hợp (baseline chờ Imaging ký) | `cargo test -p literaw-core --test curve_bake`: 4 test CRV-004 đạt; `cargo test -p literaw-testkit --test curve_golden tc_gold_crv_001` đạt (4 preset VN, ramp xám không giảm) |
| AC-P06-06 | REQ-P06-07 | TC-UNIT-CURVE-006 | Đạt (CHG-0035) | `cargo test -p literaw-core --test curve_bake`: 1e-5 tại mẫu; 2e-4 ở ô có độ cong bị chặn; đường cong thông thường đạt 2e-4 ở mọi ô |
| AC-P06-07 | REQ-P06-09 | TC-UNIT-CURVE-007, TC-GOLD-CRV-002 | Đạt trên chart tổng hợp (baseline chờ Imaging ký) | `cargo test -p literaw-core curve::node`: kênh G/B giữ nguyên trong Π khi chỉ đặt `curve.r`; `curve_golden tc_gold_crv_002` đạt (xám q = 0,05 ngả xanh: h ∈ [230°, 290°], C ≥ 0,02) |
| AC-P06-08 | REQ-P06-10 | TC-INT-CRV-001 | Một phần (node đạt; key_ext đạt; Mega-Pass tắt `HAS_CURVE` giữ nguyên bit; render graph chưa gọi Mega-Pass) | `cargo test -p literaw-gpu --test curve_parity neutral`; `cargo test -p literaw-core curve::node`: params trung tính trả cùng payload (`Arc::ptr_eq`); `cargo test -p literaw-core curve::key`: 3 đạt (A→B→A cùng khóa, splits bỏ qua khi parametric = 0, trung tính rỗng) |
| AC-P06-09 | REQ-P06-11 | TC-UNIT-CRV-005 | Đạt | `cargo test -p literaw-core --test curve_lerp`: 5 đạt (t=0/0,5/1/2, ≤16 điểm, không giảm) |
| AC-P06-10 | REQ-P06-12 | TC-UNIT-CRV-006, TC-PERF-CRV-001 | Đạt | `cargo test -p literaw-core --test curve_sample`: 3 đạt (rgb/r/g/b khớp bake ≤ 1e-6; curve lỗi ⇒ `E_INVALID_ARG`); `cargo test -p literaw-app --test curve_sample_ipc`: 1 đạt; `cargo bench -p literaw-core --bench curve_sample`: ~23 µs (≤ 1 ms) |
| AC-P06-11 | REQ-P06-13, -14 | TC-INT-PIPE-004, TC-INT-PIPE-019, TC-GOLD-CRV-003 | Một phần (T-P06-07, chart tổng hợp, 8 đường cong, llvmpipe: MT-1 mean ≤ 0,023, p95 ≤ 0,17, max 0,54; curve + vibsat mean ≤ 0,007, p95 ≤ 0,017; NaN/±Inf hữu hạn. T-P06-11, bộ R30_curve 11 đường cong, chart G1 16×16, llvmpipe: GPU vs CPU mean ≤ 0,024, p95 ≤ 0,15, max 0,24; golden CPU đạt, preview bit-identical export. Còn thiếu G2, dgpu/igpu, Imaging ký golden; chuỗi có grading chờ T-P07-09) | `cargo test -p literaw-gpu --test curve_parity` 6/6; `cargo test -p literaw-testkit --test curve_golden` 4/4 |
| AC-P06-12 | REQ-P06-15 | TC-PERF-CRV-002 | Một phần | `cargo bench -p literaw-core --bench curve`: bake 3×4096 ≈ 125 µs (≤ 0,2 ms, WSL). `cargo bench -p literaw-gpu --bench mega_curve` (llvmpipe, không phải phần cứng Tier B): N09 bật/tắt @L2 ≈ +1,6 ms, không đại diện cho ngân sách 0,3 ms. e2e `e2e/perf/curve_drag.spec.ts` chưa chạy (cần app Develop, `LITERAW_E2E_URL`); chưa có baseline hồi quy 10 % |
| (contract) | uniform layout | TC-UNIT-CRV-007 | Đạt (cục bộ: `cargo test -p literaw-core --test curve_layout` 2/2 xanh; clippy -D warnings + fmt OK) | |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Kéo điểm → frame p95 (A/B/C) | 16 / 33 / 60 ms | chưa đo (cần app Develop, `LITERAW_E2E_URL`) | — | Chưa đo |
| Bake 3 LUT | ≤ 0,2 ms | ~0,125 ms (~125 µs) | WSL (CPU, T-P06-12) | Đạt |
| N09 Mega-Pass @L2 · @L0 (B) | ≤ 0,3 · 2 ms | +1,6 ms @L2 (software, không đại diện Tier B) | llvmpipe (Vulkan) | Chưa đo phần cứng Tier B |
| `curve_sample` | ≤ 1 ms | ~0,023 ms (~23 µs) | WSL (CPU, T-P06-10) | Đạt |
| Parity MT-1 | mean ≤ 0,1 · p95 ≤ 0,5 · max ≤ 1,0 | 0,023 · 0,17 · 0,54 (chart tổng hợp, đường cong xấu nhất) | llvmpipe (Vulkan) | Đạt trên llvmpipe; dgpu/igpu chưa đo |

## 3. Golden/Ảnh
- Golden mới (TC-GOLD-CRV-001…003, `testdata/golden/curve/manifest.json`, T-P06-11; chỉ G1 tổng hợp, chưa có G2) + người duyệt Imaging: ___
- Spike S-P06-1 (đóng băng trước Beta S8 đồng bộ Q-P05-13): phần số liệu xong (T-P06-14), **chưa đóng băng**. λ = ___ (v1: 0,2; số liệu không cho lý do đổi), b = ___ (v1: 0,20; như trên), xác nhận thứ tự `C_c ∘ F ∘ C_rgb ∘ P`: ___ (số liệu khớp mục tiêu "fade xanh"); người duyệt Imaging: ___

### Báo cáo spike S-P06-1 (T-P06-14, 2026-12-24)
Công cụ `spikes/curve-tuning` (`report`), gọi mã sản phẩm `crv-v1.0`/`drt-v1.0`. Chart tổng hợp 161 pixel (97 mức xám −8…+4 EV, 64 mảng màu), 20 preset có `curve` (10 VN, 10 CN), ΔE00 đo theo MT-1. **Không có ảnh G7 trong repo và chưa có người chấm**, nên phần cảm nhận chưa làm.

| λ | Shadows +100 tại q = 0,125 (mức 8 bit) | Độ dốc nhỏ nhất (81 tổ hợp −100/0/+100, splits mặc định) | ΔE00 mean / max, Shadows +100 |
|---|---|---|---|
| 0,10 | +6,4 | 0,600 | 0,52 / 2,40 |
| 0,15 | +9,6 | 0,401 | 0,78 / 3,62 |
| **0,20** | +12,7 | 0,201 | 1,05 / 4,87 |
| 0,22 | +14,0 | 0,121 | 1,16 / 5,38 |
| 0,24 | +15,3 | 0,041 | 1,27 / 5,89 |

| fade_k | Điểm đen ở lift 100 (mức 8 bit) | L* điểm đen | Xám 18 % dịch (mức 8 bit) | Lift để đạt điểm đen cao nhất của preset (22/255) |
|---|---|---|---|---|
| 0,10 | 25,5 | 9,0 | +13,6 | 86 |
| 0,15 | 38,2 | 15,3 | +20,4 | 58 |
| **0,20** | 51,0 | 21,2 | +27,2 | 43 |
| 0,25 | 63,8 | 27,0 | +34,0 | 35 |
| 0,30 | 76,5 | 32,5 | +40,8 | 29 |

Khác biệt so với thứ tự đã chốt (λ, b chuẩn v1; G = C_rgb; mean trung bình trên 20 preset, max là preset xấu nhất). Mọi tổ hợp đã đo đều không giảm.

| Cộng thêm vào curve preset | Thứ tự khác | ΔE00 mean / max | C*ab điểm đen: đã chốt → thứ tự khác |
|---|---|---|---|
| không thêm, hoặc lift 50 | cả ba | 0 / 0 | 0 → 0 |
| lift 50 + B nâng đen (0; 0,1) | F∘C∘G∘P | 0 / 0 | 16,7 → 16,7 |
| lift 50 + B nâng đen (0; 0,1) | F∘G∘C∘P | 0,61 / 4,32 | 16,7 → 14,4 |
| lift 50 + B neo (0; 0), (0,25; 0,32) | F∘C∘G∘P | 1,76 / 6,53 | 9,5 → 3,0 |
| lift 50 + B neo (0; 0), (0,25; 0,32) | F∘G∘C∘P | 2,66 / 9,08 | 9,5 → 0,0 |
| Shadows +60, Highlights −60 | C∘F∘P∘G | 0,45 / 2,06 | 0 → 0 |

Nhận xét:
- **Preset không phân biệt được λ, b hay thứ tự:** cả 20 curve chỉ dùng `rgb`, không có parametric, `lift_blacks` hay curve kênh. Các hàng trên phải cộng thêm trường; đây là lựa chọn của người đo, không lấy từ preset.
- **λ:** độ dốc nhỏ nhất ≈ 1 − 4λ, về 0 tại λ = 0,25. λ = 0,20 còn dư 0,20; tăng lên 0,24 chỉ thêm 2,5 mức nhưng gần như làm phẳng tông ở tổ hợp cực đại.
- **b:** ở 0,20, mọi điểm đen của preset nằm trong lift 0–43, phần còn lại của thanh trượt mạnh hơn mọi preset hiện có.
- **Thứ tự:** thứ tự đã chốt giữ sắc xanh ở điểm đen do Fade nâng kể cả khi curve B neo tại (0; 0). Khi curve B là đường thẳng qua (1; 1) thì C và F giao hoán, nên đổi chỗ hai hàm này không khác gì.

Còn lại để đóng băng: 10 ảnh trung tính (bộ G7 trong `docs/08-qa/04` chỉ định 5 ảnh, task yêu cầu 10), chạy `blind` theo `spikes/curve-tuning/README.md`, 3 người chấm, Imaging ký.

## 4. i18n / Tooltip / Guide / A11y
- [x] vi/en đủ key (`edit.curve.param_*` qua CHG-0023 PR #111; `monotone_lock`, `reset_channel` qua T-P06-13 PR #320)  - [x] tooltip (≤ 80 ký tự — DEC-010, `pnpm i18n:check` xanh)  - [x] guide `04-mau-sac-hsl-color-grading#duong-cong` (bản vi; bản en chưa tạo)  - [ ] bàn phím/tương phản (U03)

## 5. Hiến chương
- [ ] Điều 4.1–4.4, 9 (clean-room), 10 liên quan đã đạt (Điều 4.1–4.3, 9, 10 đã đạt; còn Điều 4.4 chờ Imaging ký duyệt golden)

## 6. Vấn đề tồn đọng & ngoại lệ
- **Q-P06-01…06 đã chốt (CHG-0015, 2026-12-19).**
- Ngoại lệ phạm vi FR-036 (Q-P06-01): `curve.luma` hoãn sang v1.x; 1.0 giữ 4 kênh `curve.{rgb,r,g,b}` theo SPEC-P02 `params/2`.
- Hạng mục duyệt còn chờ: Spike S-P06-1 (T-P06-14) đã có số liệu (§3), còn chấm mù trên ảnh G7 và chữ ký Imaging để xác nhận và đóng băng hằng số λ/b cùng thứ tự hợp thành trước Beta (S8) đồng bộ Q-P05-13.
- Câu hỏi mở (T-P06-07, cùng câu hỏi với T-P07-05 trong SPEC-P07 verification §6): "fused vs unfused ΔE00 < 0,05" không nêu thống kê và định dạng texture trung gian. Đo curve + vibsat gộp so với N09 pass riêng: trung gian f32 trùng khớp (max 0); trung gian binary16 mean ≤ 0,012, p95 ≤ 0,037, max 0,29 do pass tách làm tròn thêm một lần. Test chặn: f32 max < 0,05; binary16 chỉ mean < 0,05. Cần Imaging xác nhận.
- Q-P06-03 (`SPEC-P02` `params.schema.json`, 5 key `edit.curve.param_*`): đã áp dụng qua `CHG-0023` (PR #111).
- CHG đã mở ở T-P06-15 (`specs/changes/CHG-0064-p06-curve-qa-contract/proposal.md`, trạng thái `Approved`, đã áp dụng): đồng bộ `fn sanitize` trong `SPEC-P06/contracts/curve_uniforms.wgsl` theo `curve.wgsl` (lệch contract ghi nhận từ T-P06-07) và đăng ký 13 TC mới của SPEC-P06 vào `docs/08-qa/`.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Imaging: ___  PM: ___
