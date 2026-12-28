---
id: VER-P05
spec: SPEC-P05
status: Draft
date: 2026-12-19
---
# Báo cáo kiểm chứng — SPEC-P05

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-P05-01 | REQ-P05-02, -03 | TC-UNIT-COLOR-001, -002, -003 | Đạt | `cargo test -p literaw-core --test wb_resolve` 7/7 — camera ảo 5500/0 identity ± 1e-4; m_B/m_R giảm đơn điệu 2000–50000 K; proptest round-trip ≤ 20 K, ≤ 1 tint (bỏ tổ hợp màu không thực, multiplier chạm trần 100) |
| AC-P05-02 | REQ-P05-04, -23 | TC-UNIT-WB-001 | Đạt | `cargo test -p literaw-core --test wb_resolve` 7/7 — as-shot chuẩn hóa G = 1 (bit), (temp, tint) làm tròn tái tạo m ≤ 0,5 %, hỏng/thiếu → D65 + warn; `dev_wb_info` (T-P05-21): `cargo test -p literaw-app --test wb_ipc` — as-shot trả đúng (temp, tint) ± 1 |
| AC-P05-03 | REQ-P05-05 | TC-GOLD-TONE-001 | Một phần | `cargo test -p literaw-core --test awb` 4/4 (T-P05-20) — SYN-WB 36 ca (12 illuminant × 3 Duv): sai số góc median 0,09° (≤ 3°), max 0,104° (≤ 8°), da 40% lệch ≤ 2°, bit-identical 2 lần, `AutoWbCache` LRU + `wb::resolve`, loại clip/tối/chroma top 5%/da + kẹp biên slider; AWB-REAL (M) chờ bộ ảnh S5 |
| AC-P05-04 | REQ-P05-06, -07 | TC-INT-TONE-001 | Một phần | T-P05-21: `cargo test -p literaw-app --test wb_ipc` 6/6 — thẻ xám tổng hợp (camera ảo) ΔE00 < 2, vùng clip/tối và ngoài ảnh ⇒ `E_INVALID_ARG`, ngoài biên ⇒ `clamped`. SYN-WB + 5 RAW thật chưa chạy; renderer chưa publish khung N04 (T-P11-15) |
| AC-P05-05 | REQ-P05-08 | TC-UNIT-COLOR-013 | Đạt | `cargo test -p literaw-core --test exposure` (T-P05-06) — +1/−1/+5 EV = ×2/×0,5/×32 sai số < 0,5 % sau làm tròn f16; base_ev cộng đủ 4 nguồn; fused = N06→N07 cùng bit; ev = 0 ⇒ N07 bỏ qua (key đầu vào) |
| AC-P05-06 | REQ-P05-09 | TC-UNIT-TONE-001, TC-GOLD-TONE-002 | Đạt | `off`/`clip` (T-P05-07): `cargo test -p literaw-core --test highlight_clip` — A ≠ 0 ⇒ min(x, L_min), A = 0 bit-identical, dải xám HDR qua N04 C Oklab ≤ 0,01 (off > 0,05); `cargo test -p literaw-gpu --test hl_clip` — `hl_apply.wgsl` khớp công thức; `opposed` CPU (T-P05-08): `cargo test -p literaw-core --test highlight_opposed -- --nocapture` 4/4 — giữ nguyên bit kênh không clip, kênh clip chỉ tăng tới trần 8·L_c, không có vòng biên dùng sắc độ (1,1,1), ROI trong vùng cháy khớp từng bit với ảnh đầy đủ; `opposed` GPU (T-P05-09, Vulkan llvmpipe): `cargo test -p literaw-gpu --test hl_opposed -- --nocapture` 4/4 — SYN-HL hue median 9,3453° (≤ 10°), MT-1 vs CPU mean ≤ 0,01213 / max ≤ 0,05389, tile lệch gốc lẻ (kể cả nằm trọn trong vùng cháy) khớp từng bit với full-frame dùng chung trường `ĉ`, rỗng vòng biên ⇒ (1,1,1) |
| AC-P05-07 | REQ-P05-10, -11 | TC-UNIT-CURVE-014, TC-UNIT-COLOR-014, TC-UNIT-TONE-002 | Đạt | `cargo test -p literaw-core` (lưới 5⁵ + 10⁴ proptest dốc ≥ 0,1 / riêng lẻ ≥ 0,4, Φ C¹ tại 2 & 6, S+100, H−100, identity, whites/blacks đơn điệu) |
| AC-P05-08 | REQ-P05-15 | TC-GOLD-TONE-003 | Một phần | llf CPU (T-P05-13, PR #85): `cargo test -p literaw-core tc_gold_tone_003_llf_cpu_halo` — biên −4/+2 EV, H −100/S +100, halo ≤ 3 L\* mỗi phía (proxy L\* từ Y tuyến tính, chưa qua DRT/MT-1/SYN-EDGE testkit); guided GPU (T-P05-12): `cargo test -p literaw-gpu --test tone_guided --features patent-review-filters,literaw-core/patent-review-filters` (cờ, T-P05-28) — MT-1 trên 3 biên SYN-EDGE, max 1,7374 L0 / 1,2509 L2 (ngưỡng 3), Vulkan llvmpipe. Bilateral grid CPU (T-P05-29, PR #554): `cargo test -p literaw-core --test tone_bilateral -- --nocapture` — TC-GOLD-TONE-003, 3 dạng biên SYN-EDGE ở 6000×4000 (L0) và 1500×1000 (L2), H −100/S +100; halo MT-1 lớn nhất 0,087711 L0 / 0,231793 L2 ΔL* (ngưỡng 3). Bilateral GPU chờ T-P05-30. LLF GPU chờ T-P05-14 |
| AC-P05-09 | REQ-P05-12..14 | TC-INT-PIPE-009, TC-INT-TONE-002 | Một phần | llf CPU (T-P05-13, PR #85): tile 128 + halo 48 (mức ≥ 3 toàn ảnh) vs full ≤ 1e-5 EV, Δ = 0 ⇒ identity ≤ 1e-5 EV, ảnh phẳng = guided pointwise; guided CPU (T-P05-11, PR #463): `cargo test -p literaw-core --test tone_guided` 7/7 — hằng ⇒ B = ℓ (≤ 1e-5), bước 6 EV ⇒ a ≥ 0,95, tile 512 vs full (TC-INT-PIPE-009, s = 1 & s = 4) MT-1 ΔE00 mean ≤ 0,02 / max ≤ 0,2, exposure-only ⇒ B' = B + Δ (≤ 1e-5), đổi slider tone & exposure-only cache hit; guided GPU (T-P05-12): tile lệch gốc lẻ khớp từng bit với full-frame tổng hợp trên cả hai đường nội suy. Bilateral grid CPU (T-P05-29, PR #554): `full_frame_matches_512_tiles_in_mt1` — ảnh tổng hợp 6001×4001 L0, tile 512² gồm mép lẻ, chung lưới toàn ảnh; MT-1 ΔE00 mean 0,000000 / max 0,000000 (ngưỡng 0,02 / 0,2). G2 và preview L2 vs export L0 chờ T-P05-25 |
| AC-P05-10 | REQ-P05-16, -17 | TC-INT-PIPE-005, TC-GOLD-TONE-004 | Một phần | CPU tổng hợp (T-P05-16): `cargo test -p literaw-core --test presence -- --nocapture` — 6/6; slider 0 dùng lại bộ đệm; texture −100 còn 4,25% năng lượng dải; tỉ lệ biến thiên năng lượng da +100 là 0,4067 (texture) và 0,4286 (clarity), −100 giống từng bit khi bật/tắt bảo vệ da; σ₁ L2 kẹp 0,5 px (REQ-P05-13); suy giảm ở biên mạnh, clarity tập trung midtone. Dehaze CPU (T-P05-17, CHG-0075 A; sau cờ `patent-review-filters` từ T-P05-28, mặc định trả lỗi tới T-P05-31): `cargo test -p literaw-core --test dehaze --features patent-review-filters -- --nocapture` — 7/7; 7 cảnh t cố định 0,3…0,9 (ω = 0,95) đạt ΔE00 mean 3,369 (≤ 3,5) và giảm 73,7%–98,9% (≥ 70% tại từng t); d = 0 identity; d < 0 thêm sương đơn điệu; cache t̂ tái dùng qua các mức d; min filter 2D tách khớp từng bit với naive; kết hợp dehaze+clarity+texture xác định. Đối chiếu GPU (T-P05-18) và golden G2 chờ kiểm chứng. |
| AC-P05-11 | REQ-P05-17b | TC-UNIT-CURVE-012, -015, TC-GOLD-TONE-005 | Một phần | `cargo test -p literaw-core --test vibsat` (T-P05-15, CPU): 012, 015 đạt; 005: sat +50 = 50 %, hue ≤ 1°, vib +50 da lõi 44–72° ≤ 8 % (đo 7,7 %); **toàn set h 40–76° đo tối đa 10,9 %** (xem §6); GPU (T-P05-19): `cargo test -p literaw-gpu --test vibsat_parity` 2/2 — max \|ΔC\| GPU vs CPU ≤ 1e-5 trên 343 điểm × 6 tổ hợp vib/sat; `skin_dC_max` (so ảnh tham chiếu) còn chờ |
| AC-P05-12 | REQ-P05-18 | TC-UNIT-TONE-003 | Một phần | CPU (T-P05-03): `cargo test -p literaw-color drt` 5/5 — round-trip 33³ hai chiều < 1e-5, F(grey) = grey ± 1e-6, ramp xám 2⁻¹⁶…2⁸ đơn điệu ∈ [0,1), bảng §7.1 ± 1 LSB, không NaN/Inf; GPU (T-P05-04): `cargo test -p literaw-gpu --test drt_parity` 4/4 — forward max \|Δ\| 2,4e-7 (≤ 4e-6 software), đầu vào âm/0/2¹⁶ không NaN/Inf; inverse chỉ sai tương đối 1,5e-4 (f32 tại y → y_max, ngưỡng 2e-4, inverse chưa có node dùng) |
| AC-P05-13 | REQ-P05-19 | TC-INT-TONE-003 (M) | Một phần | T-P05-22: `cargo test --release -p literaw-core --test auto_tone` 4/4 — SYN-EXP đạt ngưỡng 0,5 EV, patch xác định và đúng tập path; `cargo test -p literaw-app --test auto_tone_ipc` 2/2 — WB chỉ đổi khi yêu cầu, lệnh trả đề xuất, áp một patch và hoàn tác một lần, kiểm tra phiên và khung hình. AUTO-SET (gồm low-key) chờ chấm thủ công theo CHG-0080; renderer chưa cấp khung L3 N07 EV=0 (T-P11-15). |
| AC-P05-14 | REQ-P05-20, -21 | TC-INT-PIPE-003, -019, TC-INT-TONE-004 | Một phần | N08 CPU (T-P05-11, PR #463): `tc_int_pipe_019_tone_node_contract_and_safety` — identity passthrough cùng Arc, stress NaN/±Inf/âm/0/2¹⁶ cho 0 NaN/Inf, Auto = Guided mọi Quality, 1 vs 4 luồng rayon bit-identical; N08 GPU (T-P05-12, Vulkan llvmpipe): MT-1 mean 0,01077 / p95 0,02448 / max 0,06012 trên ramp tổng hợp, đạt với và không có `FLOAT32_FILTERABLE`. Trung tính trả texture đầu vào, 0 NaN/Inf ở stress. WB+exposure+contrast+HL/Sh với camera ảo theo R25: max ΔE00 0,03840 (ngưỡng 0,5). N10 dehaze CPU (T-P05-17): `tc_int_pipe_019_dehaze_non_negative_and_stress_safe` — 0 NaN/Inf, không âm trên đầu vào stress cho d ∈ {−100, −30, 50, 100}. Giai đoạn H `opposed` GPU (T-P05-09, Vulkan llvmpipe): MT-1 vs CPU trên SYN-HL + ảnh kích thước lẻ wb_ref=[2,1,1.5] đạt mean ≤ 0,01213 / p95 ≤ 0,02204 / max ≤ 0,05389, stress 0 NaN/Inf, `off` trả lại texture đầu vào. G2/G6, GPU vật lý và chuỗi đầy đủ chờ kiểm chứng |
| AC-P05-15 | §5 | TC-PERF-TONE-001, -002, -003 | Một phần | T-P05-09: Criterion dùng timestamp thiết bị, 30 lần mỗi kích thước. Tier A (RTX 5070 Ti, Windows, Vulkan): p95 0,754 ms L0 (≤ 4) và 0,285 ms half-size (≤ 1). Tier B/C chưa đo; llvmpipe 65,994 / 23,538 ms chỉ để kiểm tra bộ đo. `cargo test --release -p literaw-core --test awb` (T-P05-20): TC-PERF-TONE-003 Auto WB L3 24MP (750×500) ≤ 20 ms (CPU compute; GPU readback + benchmark Tier A/B/C chờ T-P05-24); T-P05-22: `cargo test --release -p literaw-core --test auto_tone` 4/4, Auto tone L3 24 MP (750×500) ≤ 20 ms cho phần tính CPU |
| AC-P05-16 | REQ-P05-22 | TC-UNIT-TONE-004 | Một phần | `cargo test -p literaw-core --test wb_resolve` 7/7 — `lerp_temp_mired`; các tham số số khác chờ preset engine |
| (contract) | uniform layout | TC-UNIT-TONE-005 | Đạt | `cargo test -p literaw-core` (size_of 128/64/112/160/32 + naga reflect + `is_identity`) |
| (CHG-0076) | Q-P05-06 | TC-UNIT-TONE-009, -006, TC-INT-PIPE-019 | Đạt | T-P05-28: `cargo test -p literaw-core -p literaw-gpu` xanh cả khi tắt cờ và khi `--features literaw-core/patent-review-filters,literaw-gpu/patent-review-filters`; Auto/Guided/Llf → `BilateralGrid` + 1 `warn` khi tắt cờ; khoá cache phân biệt thuật toán. T-P05-29: `cargo test -p literaw-core --test tone_bilateral` 5/5 — ảnh hằng B = ℓ (sai số ≤ 1e-5 EV), giữ chi tiết vùng tối, Auto khớp từng bit ở 3 Quality, đổi slider tái dùng cùng lưới, đổi input/level dựng lưới khác, stress 0 NaN/Inf. Clarity dùng nền Gauss và dehaze chưa khả dụng tới T-P05-31 |
| (CHG-0076) | RISK-018 | TC-UNIT-TONE-010, `tools/tests/check-release-features.test.sh` | Đạt | T-P05-33: cổng đồ thị feature đạt với bản mặc định, từ chối khi `literaw-core`/`literaw-gpu` bật `patent-review-filters`; `cargo check -p literaw-core --release --features patent-review-filters` dừng ở `compile_error!`; `cargo test -p literaw-core --lib params::meta` 3/3 (tắt và bật cờ); vitest `tests/develop/coverage.test.ts`: manifest không còn `/tone/method`. Bước mới trong workflow Windows/release chưa chạy trên CI |

## 2. Ngân sách
| Chỉ số | Mục tiêu (A / B / C) | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Slider Basic → frame p95 (24MP fit) | 16 / 33 / 60 ms | | | |
| Tổng GPU N05–N10 @L2 | 6 / 12 / 25 ms | | | |
| N08 guided @L2 · @L0 | 1,5/10 · 4/30 · 12/120 ms | | | |
| N08 llf @L2 · @L0 | 6/60 · 15/150 · 50/600 ms | | | |
| N10 @L2 · @L0 | 3/25 · 8/60 · 25/250 ms | | | |
| H opposed @L0 · half-size | 4/1 · 10/3 · 40/10 ms | Tier A: 0,754 / 0,285 ms p95 sau 30 mẫu; pyramid RGBA32F dùng chung 32.003.024 B ở L0 | RTX 5070 Ti (Windows, Vulkan) | A đạt; B, C chưa đo |
| Vib/Sat @L2 | 0,1 / 0,3 / 1 ms | | | |
| Auto WB / Auto tone | ≤ 20 / 20 / 40 ms | | | |
| Eyedropper | ≤ 10 ms | | | |
| VRAM tạm @L2 (guided / llf) | ≤ 24 / 48 MB | | | |
| VRAM tile 512² @L0 · lưới hệ số | ≤ 16 MB · ≤ 40 MB | | | |

## 3. Golden/Ảnh
- T-P05-02 (testkit, chưa phải kết quả gate): `cargo test -p golden-gen -p literaw-testkit` — SYN-WB/HL/EDGE/EXP/SKIN sinh lại cùng seed ⇒ sha256 giống; angular(e, e) = 0; halo(bước lý tưởng) = 0; halo(overshoot 5 L\*) = 5 ± 0,1; texture energy tỉ lệ biên độ². Bảng phổ CIE F2/F11/S0–S2 nhập tay, mới kiểm qua điểm trắng (± 0,002) — cần đối chiếu nguồn CIE trước khi đóng băng golden. Vòng tròn r = 0,1·LE: phía trong không tới d = 0,10·LE nên plateau lấy 1/3 xa nhất (lệch plan §4.4)
- SYN-WB angular median/max: 0,09° / 0,104° (T-P05-20, sau sửa bug hàng xám 18–23 không tới được trong `tools/golden-gen/src/syn_wb.rs`) · AWB-REAL (báo cáo) ___
- SYN-HL seed 1, `opposed` CPU (T-P05-08, camera ảo Rec.2020 với WB đơn vị): median hue Oklab **9,3011°** (ngưỡng 10°) trên 21.998 pixel có 1–2 bit clip A của P03, gộp cả ba biến thể, so với 19,5995° khi H là identity. GT cung cấp hue tham chiếu. Phép đo đối chiếu theo số kênh bão hòa trong GT cho 12,5174°. GPU `opposed` (T-P05-09, Vulkan llvmpipe): median hue Oklab **9,3453°** (≤ 10°), MT-1 vs CPU mean ≤ 0,00965 / max ≤ 0,05389; RTX 5070 Ti (Vulkan): 9,3768°, mean ≤ 0,01016 / max ≤ 0,06947. Viền magenta `clip`: xem AC-P05-06.
- SYN-EDGE guided GPU (T-P05-12), seed 1, nhiễu 0,1 EV, R22: biên thẳng/tròn/chéo 30° tại L0 = 1,5434 / 1,7374 / 1,6107 L\*; L2 = 0,9593 / 1,2509 / 1,2110 L\* · llf CPU proxy (T-P05-13): ≤ 3 L\* ✓
- Skin: vib +50 ΔC/C ___ · skin_protect energy ratio ___ · ΔH/ΔC G2 ___
- AUTO-SET: tỉ lệ cải thiện ___ (3 người chấm)
- Spike S-P05-1 (guided vs llf) → Q-P05-10: ___
- Spike S-P05-2 (DRT c/s, biên độ slider) → giá trị chốt: ___ ; người duyệt Imaging: ___
- Golden mới + người duyệt: ___

## 4. i18n / Tooltip / Guide / A11y
- [x] `edit.basic.wb_mode`, `edit.basic.highlight_recovery`, `edit.basic.tone_method`, `edit.basic.texture_skin_protect` (4 trường vi/en)
- [x] `edit.wb.picker`, `edit.wb.preset_*`, `edit.wb.picker_out_of_range`, `common.error.wb_pick_clipped`
- [x] Guide `#can-bang-trang`, `#phoi-sang-va-tone`, `#chi-tiet-quang-hoc`
- [ ] Bàn phím: slider ←/→, Shift ×10, double-click reset, Esc hủy eyedropper

## 5. Hiến chương
- [ ] 4.1–4.4  - [ ] 8.1/9 clean-room (mục "Nguồn tham khảo" mọi PR; không mã GPL)  - [ ] Legal: bằng sáng chế (Q-P05-06), dataset (Q-P05-07)

## 6. Vấn đề tồn đọng & ngoại lệ
- **Câu hỏi mở (T-P05-15):** công thức REQ-P05-17b + `SkinBand` v1 cho vib +50 tăng chroma da tới 10,9 % ở mép h = 40°/76° (C = 0,04, `w_skin` < 1), vượt `vib50_skin_rel_chroma_gain_max = 0,08` nếu áp cho toàn bộ da SYN-SKIN (h 40–76°). Code theo đúng công thức; test chỉ gate lõi band 44–72°. Cần Imaging chọn: nới band (`h_core`), thu hẹp dải da SYN-SKIN, hoặc định nghĩa gate là trung bình.
- Q-P05-01…17 đã chốt 2026-12-17; đề xuất đồng bộ tài liệu kiến trúc & danh mục TC được ghi tại `specs/changes/CHG-013-tone-pipeline-alignment.md` (status: `Draft`, T-P05-27 — chờ PM/Tech Lead/Imaging/QA/UX duyệt; ghi nhận `CHG-003` cho HL → N04 và `CHG-007` cho `lerp_mired` đã `Merged`; `02_IMAGE_PIPELINE` N09, `03_COLOR_SCIENCE` §5 dòng đầu và `02_UNIT_TEST_PLAN` TC-UNIT-CURVE-010/015 đã đồng bộ trước đó, còn lại N07/N08/N11/N18 của `02_IMAGE_PIPELINE`, §4.1/§5 của `03_COLOR_SCIENCE` và danh mục TC QA).
- Tiến độ task SPEC-P05 tại thời điểm lập báo cáo (2026-12-19): đã hoàn tất T-P05-23 (PR #33 — i18n/tooltip/guide, đánh dấu tại §4) và T-P05-27 (CHG-013 + Verification + RTM); các task T-P05-01…22 và T-P05-24…26 đang `Todo` → các hàng AC (§1), ngân sách (§2) và golden (§3) giữ trạng thái `Chưa chạy` và sẽ được cập nhật khi từng task hoàn tất.
- Mục kiểm chứng thủ công/bên ngoài còn chờ: Legal xác nhận bằng sáng chế guided filter/dark channel/LLF (Q-P05-06 — tới lúc đó dùng phương án dự phòng không dính bằng sáng chế); QA xác nhận Q-P05-14/-15; bảng chuyển XMP `Tint` LR với L02 (Q-P05-05); Spike S-P05-1/2 (T-P05-26) và đóng băng DRT + `process_version` trong sidecar P13 trước Beta (Q-P05-13).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Imaging: ___  UX/Content: ___  Legal: ___  PM: ___
