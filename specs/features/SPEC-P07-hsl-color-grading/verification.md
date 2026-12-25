---
id: VER-P07
spec: SPEC-P07
status: Draft
date: 2026-12-26
---
# Báo cáo kiểm chứng — SPEC-P07

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-P07-01 | REQ-P07-01, -02 | TC-UNIT-HSL-001, thứ tự vibsat → HSL | Đạt (CPU N11; khớp bước CPU ±1e-6) | `cargo test -p literaw-core --lib nodes::hsl` (T-P07-04) |
| AC-P07-02 | REQ-P07-03 | TC-UNIT-CURVE-008, -009 | Đạt | `cargo test -p literaw-core --lib hsl` (T-P07-02) |
| AC-P07-03 | REQ-P07-04, -06, -07 | TC-UNIT-HSL-002 | Đạt (CPU) | `cargo test -p literaw-core --lib hsl` (T-P07-03) |
| AC-P07-04 | REQ-P07-05 | TC-UNIT-HSL-003 | Đạt (CPU) | `cargo test -p literaw-core --lib hsl` (T-P07-03) |
| AC-P07-05 | REQ-P07-08 | TC-UNIT-CURVE-011, TC-INT-HSL-001 | Một phần: TC-UNIT-CURVE-011 đạt (N11 mặc định bit-identical); TC-INT-HSL-001 phần N12 đạt (CPU: mặc định và chỉ blending/balance ⇒ skipped, bit-identical); TC-INT-HSL-001 phần pipeline/fused vs unfused chờ Mega-Pass | `cargo test -p literaw-core --lib nodes::hsl::node` (T-P07-04); `cargo test -p literaw-core --lib nodes::grading::node` (T-P07-08) |
| AC-P07-06 | REQ-P07-09 | TC-UNIT-CURVE-010, TC-GOLD-HSL-001 | Đạt (tổng hợp): TC-UNIT-CURVE-010 pass; TC-GOLD-HSL-001 đạt trên G1 (Cam H ±100 giữ hue ≥ Vàng ΔE00 < 0,5) và G3 tổng hợp (Cam S −20/L +10: nền lục/lam ΔE00 < 0,5, `skin_shift` ΔH 0,17° / ΔC 2,59 / ΔE00 p95 2,94; chỉ Lục/Lam: ΔH 0° / ΔC 0); G3 RAW thực chưa có | `cargo test -p literaw-core --lib hsl` (T-P07-02); `cargo test -p literaw-testkit --test hsl_grading` (T-P07-13) |
| AC-P07-07 | REQ-P07-10, -11 | TC-INT-HSL-002, TC-UNIT-HSL-004 | Một phần: TC-INT-HSL-002 đạt trên patch da tổng hợp (chưa có G3 và pipeline publish N08); TC-UNIT-HSL-004 đạt (T-P07-11) | `cargo test -p literaw-app --test color_sample_ipc` (T-P07-10); `cargo test -p literaw-core nodes::hsl::tat` (T-P07-11) |
| AC-P07-08 | REQ-P07-12 | TC-UNIT-CURVE-013 | Đạt (CPU) | `cargo test -p literaw-core --lib grading` (T-P07-06) |
| AC-P07-09 | REQ-P07-13 | TC-UNIT-CG-001 | Đạt (CPU, xám tổng hợp): hướng tint ± 0,5°, bất biến phơi sáng, Global đều mọi L | `cargo test -p literaw-core --lib grading` (T-P07-07) |
| AC-P07-10 | REQ-P07-14 | TC-UNIT-CG-002, TC-GOLD-CG-001 | Một phần: TC-UNIT-CG-002 đạt (CPU), độ dốc nhỏ nhất ở các góc 0,384 (≥ 0,25, τ_min 0,22 theo CHG-0048); TC-GOLD-CG-001 đạt (GPU, ramp xám 16-bit, blending 0, l = ±100: max ΔL* 0,024 đo sau DRT MT-1, chưa qua N18; llvmpipe) | `cargo test -p literaw-core --lib grading` (T-P07-07); `cargo test -p literaw-gpu --test grading_parity` (T-P07-09) |
| AC-P07-11 | REQ-P07-15 | TC-INT-PIPE-019 | Một phần: N11 CPU và GPU hữu hạn với NaN/±Inf/±2¹⁶/laser; N12 CPU và GPU hữu hạn với NaN/±Inf/±2¹⁶ | `cargo test -p literaw-gpu --test grading_parity` (T-P07-09); `cargo test -p literaw-core --lib nodes::hsl::node` (T-P07-04); `cargo test -p literaw-core --lib nodes::grading::node` (T-P07-08); `cargo test -p literaw-gpu --test hsl_parity` (T-P07-05) |
| AC-P07-12 | REQ-P07-16 | TC-UNIT-HSL-005 | Đạt (CPU: số và wheel) | `cargo test -p literaw-core --lib nodes::grading::lerp` (T-P07-12) |
| AC-P07-13 | REQ-P07-17 | TC-INT-PIPE-004, TC-GOLD-HSL-002, TC-GOLD-CG-002 | Một phần: TC-INT-PIPE-004 phần HSL (N11) đạt trên chart tổng hợp, llvmpipe và RTX 5070 Ti (Vulkan); N12 và chuỗi curve + HSL + grading đạt trên chart tổng hợp, llvmpipe (N12 max 0,086; chuỗi mean 0,007, p95 0,017); TC-GOLD-HSL-002 và TC-GOLD-CG-002 đạt trên G1 + bộ R40 (31 preset VN/CN, baseline chờ Imaging duyệt; GPU vs CPU N11+N12 xấu nhất mean 0,0132, p95 0,0335, max 0,0594 trên llvmpipe); G3/G4 RAW thực và dgpu/igpu cho N12 chưa có | `cargo test -p literaw-gpu --test hsl_parity` (T-P07-05); `cargo test -p literaw-gpu --test grading_parity` (T-P07-09); `cargo test -p literaw-testkit --test hsl_grading` (T-P07-13) |
| AC-P07-14 | REQ-P07-18 | TC-PERF-HSL-001 | Một phần | `cargo bench -p literaw-gpu --bench mega_hsl` (llvmpipe, không phải phần cứng Tier B): N11+N12 bật/tắt @L2 ≈ +2,0 ms (budget 0,6 ms @Tier B), @L0 ≈ +16 ms (budget 2 ms). e2e `e2e/perf/hsl_drag.spec.ts` chưa chạy (cần app Develop, `LITERAW_E2E_URL`); chưa có baseline hồi quy 10 % trên Tier B |
| (contract) | uniform layout | TC-UNIT-HSL-006 | Một phần: naga offset 224/96 (`hsl_layout.rs`) pass; unit core `is_identity`/size chưa chạy (cần cmake/libraw ở máy này) | T-P07-01 |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Slider → frame p95 (A/B/C) | 16 / 33 / 60 ms | | | |
| N11+N12 @L2 · @L0 (B) | ≤ 0,6 · 4 ms | | | |
| `dev_color_sample` | ≤ 10 ms | < 10 ms (mock IPC, ô 5×5, bản debug) | WSL2 dev | Đạt (synthetic) |
| Parity MT-1 (N11) | mean ≤ 0,1 · p95 ≤ 0,5 · max ≤ 1,0 | xấu nhất trong 10 bộ tham số: mean 0,010 · p95 0,028 · max 0,110 | llvmpipe; RTX 5070 Ti (Vulkan) | Đạt (synthetic) |

## 3. Golden/Ảnh
- Da DEC-037: w_Cam(48°) ≥ 0,55 (T-P07-02); ΔH/ΔC G3 tổng hợp: Cam S −20/L +10 ⇒ ΔH 0,17° / ΔC 2,59 / ΔE00 p95 2,94; không chỉnh Cam/Đỏ ⇒ ΔH 0° / ΔC 0 (T-P07-13)
- Preset R40 (31 preset VN/CN, G1 16×16 trong `testdata/golden/hsl/manifest.json`) + người duyệt Imaging/Trend Curator: chờ duyệt (`status: pending-imaging-approval`)
- Spike S-P07-1 (đóng băng trước Beta S8 đồng bộ `Q-P07-04`): phần số liệu xong (`T-P07-15`), **chưa đóng băng**. Hằng đề xuất giữ nguyên `hsl-v1.0` (`hue_frac = 0,30`, `lum_ev = 1,00`, `gate_lo = 0,01`, `gate_hi = 0,04`) và `cg-v1.1` (`kappa = 0,15`, `lum_ev = 0,50`, `tau_min = 0,22`, `tau_span = 0,20`); người duyệt Imaging / Trend Curator: ___

### Báo cáo spike S-P07-1 (T-P07-15, 2026-12-25)
Công cụ `spikes/hsl-tuning` (`report`), khóa `hsl_apply_with` với `HSL_CONSTS` trùng từng bit với `literaw_core::nodes::hsl::hsl_apply`, gọi thẳng `GradingResolved::apply` (`hsl-v1.0` / `cg-v1.1`). Chart tổng hợp 256 pixel (64 xám, 128 vòng sắc/bão hòa, 45 pixel da DEC-037(1), 19 HDR), 31 preset nghiên cứu VN/CN (22 có HSL, 20 có Grading hoạt động; 9 `vn-src-*` không có HSL/Grading; `vn-cuoi-phongsu-01` có grading s = 0), ΔE00 đo theo MT-1. **Không có ảnh G3/G4 RAW thực trong repo và chưa có người chấm**, nên phần cảm nhận chấm mù chưa làm (đã có lệnh `blind` và kịch bản trong `spikes/hsl-tuning/README.md`).

| `hue_frac` | Cam +100 (°) | Đạo hàm nhỏ nhất (≥ 0,05) | TB ΔE00 (preset H≠0) | Max ΔE00 | Da DEC-037: max ΔH / ΔE00 p95 |
|---|---|---|---|---|---|
| 0,20 | +11,4° | 0,372 | 0,95 | 15,72 | 1,12° / 4,45 |
| 0,25 | +14,2° | 0,215 | 0,96 | 15,75 | 1,40° / 4,47 |
| **0,30** | +17,1° | 0,058 | 0,97 | 15,77 | 1,67° / 4,50 |
| 0,35 | +19,9° | −0,100 (không đạt) | 0,98 | 16,01 | 1,95° / 4,53 |
| 0,40 | +22,8° | −0,257 (không đạt) | 0,99 | 16,68 | 2,22° / 4,57 |

| `HSL lum_ev` | Cam L+15: ΔL* TB da | TB ΔE00 (preset L≠0) | Max ΔE00 | Da DEC-037: max ΔE00 p95 |
|---|---|---|---|---|
| 0,50 | +0,64 | 0,83 | 15,77 | 3,65 |
| 0,75 | +0,96 | 0,88 | 15,77 | 4,05 |
| **1,00** | +1,28 | 0,93 | 15,77 | 4,50 |
| 1,25 | +1,60 | 0,98 | 15,77 | 5,31 |
| 1,50 | +1,92 | 1,04 | 15,77 | 6,09 |

| `gate_lo / gate_hi` | `gate(C=0,015)` | Gate nhỏ nhất trên da DEC-037 | ΔE00 cận trung tính (C=0,015, H+100) |
|---|---|---|---|
| 0,005 / 0,02 | 0,741 | 1,000 | 0,81 |
| **0,010 / 0,04** | 0,074 | 1,000 | 0,08 |
| 0,020 / 0,06 | 0,000 | 0,680 | 0,00 |

| `kappa` | C*ab xám tối (Shadows S=10) | C*ab xám sáng (Highlights S=12) | TB ΔE00 (20 preset grading) | Max ΔE00 | Da DEC-037: max ΔE00 p95 |
|---|---|---|---|---|---|
| 0,10 | 1,00 | 1,59 | 0,54 | 2,67 | 1,40 |
| 0,12 | 1,20 | 1,91 | 0,65 | 3,16 | 1,67 |
| **0,15** | 1,50 | 2,41 | 0,81 | 3,88 | 2,09 |
| 0,18 | 1,81 | 2,91 | 0,97 | 4,58 | 2,50 |
| 0,22 | 2,21 | 3,58 | 1,18 | 5,47 | 3,05 |

| `tau_min` | `CG lum_ev` | `m_s(0,10) / m_h(0,90)` @B=50 | Độ dốc log-log nhỏ nhất (≥ 0,25) | Banding max ΔL* @B=0 (≤ 0,50) | Đạt cổng |
|---|---|---|---|---|---|
| 0,10 | 0,50 | 1,00 / 1,00 | −0,351 | 0,013 | Không |
| 0,15 | 0,50 | 0,97 / 0,97 | 0,099 | 0,010 | Không |
| **0,22** | **0,50** | 0,91 / 0,91 | 0,385 | 0,009 | **Đạt** |
| 0,22 | 0,65 | 0,91 / 0,91 | 0,201 | 0,010 | Không |
| 0,28 | 0,50 | 0,86 / 0,86 | 0,517 | 0,008 | Đạt |

Nhận xét số liệu:
- **`hue_frac = 0,30`:** đạt cận trên không gập (`0,058 ≥ 0,05`); tăng lên `0,35` đã gập (`−0,100`).
- **`HSL lum_ev = 1,00`:** Cam L+15 nâng da `+1,28 L*`; mọi preset có L≠0 giữ da DEC-037 ΔE00 p95 ≤ `4,50` (dưới ngưỡng BR-013 `8,0`).
- **`gate_lo / gate_hi = 0,01 / 0,04`:** triệt nhiễu cận xám (`ΔE00 = 0,08` ở C = 0,015) trong khi giữ `gate = 1,000` trên toàn bộ da DEC-037; nâng lên `0,02 / 0,06` làm suy hao da sáng (`0,680`).
- **`kappa = 0,15`:** tạo sắc tinh tế (`C*ab 1,50 / 2,41` ở S 10/12), khớp dải preset VN/CN (S 5–15), da DEC-037 ΔE00 p95 ≤ `2,09`.
- **`tau_min = 0,22`, `CG lum_ev = 0,50` (`cg-v1.1`, CHG-0048):** xác nhận `tau_min` cũ `0,10` (`−0,351`) và `0,15` (`0,099`) không đạt cổng đơn điệu `TC-UNIT-CG-002`; `0,22 / 0,50` đạt cả đơn điệu (`0,385`) và banding 16-bit (`0,009`). Lưu ý: cả 31 preset nghiên cứu chưa đặt `grading.*.l` hay `blending` khác 50, nên trục `CG lum_ev` và `tau_min` được kiểm qua overlay trong kịch bản `blind`.
- **Tổng hợp 31 preset (`hsl-v1.0` + `cg-v1.1`):** trên da DEC-037, preset đổi da mạnh nhất là `vn-douyin-01` (ΔE00 p95 `4,90`, chủ đích Cam S −25 / L +20), vẫn dưới ngưỡng BR-013 (`8,0`); preset không chạm Cam/Đỏ (`vn-src-05`) giữ da `ΔH = 0,00°`, `ΔC* = 0,00`.

Còn lại để đóng băng: ảnh G3/G4 trung tính thật, chạy `blind` theo `spikes/hsl-tuning/README.md`, Trend Curator + Imaging chấm mù và ký duyệt.

## 4. i18n / Tooltip / Guide / A11y
- [x] vi/en đủ key (`edit.hsl.tat`, `edit.grading.link_preview`; trục wheel giữ `i18n = null` dùng key cha theo Q-P07-05 — T-P07-15)  - [x] tooltip (≤ 80 ký tự — DEC-010, `pnpm i18n:check` 0 lỗi, `pnpm help:catalog` & `pnpm i18n:gen` đồng bộ)  - [x] guide `docs/05-ux/user-guide/{vi,en}/04-mau-sac-hsl-color-grading.md` (`#hsl`, `#color-grading`)  - [ ] bàn phím wheel (U03)

## 5. Hiến chương
- [ ] Điều 4.1–4.4, 7, 9, 10 liên quan đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Hạng mục đo / theo dõi chuyển từ `CHG-0016` (đóng `Q-P07-01..06`):
  - `Q-P07-01` / `DEC-058`: N11 gọi `vibsat_apply` của P05 (`SkinBand` v1 Oklab 58° ±22°); CHG hậu kỳ hợp nhất `ops::skin` sang `protect_weight` (`SPEC-P08`, Lab D50) đã mở tại `specs/changes/CHG-0068-p05-skin-band-protect-weight/proposal.md` (`Draft`, chờ `IMP-COL-008`); đối chiếu bổ sung DEC-037(1) cho `TC-UNIT-CURVE-010` và danh mục 15 TC mới P07 vào `docs/08-qa/` đã lập tại `specs/changes/CHG-0070-p07-hsl-grading-alignment/proposal.md` (`T-P07-16`).
  - `Q-P07-04`: số liệu spike `S-P07-1` xong (`T-P07-15`, đề xuất giữ nguyên `hsl-v1.0`/`cg-v1.1`, ghi nhận trong `CHG-0070`); đóng băng trước Beta (S8) chờ ảnh G3/G4 RAW thực và chấm mù bởi Trend Curator + Imaging.
  - `Q-P07-06`: UX xác nhận cảm giác kéo TAT (ngưỡng `w ≥ 0,1`) ở bước E2E/UAT cùng `SPEC-U03`.
- Câu hỏi mở (T-P07-05): REQ-P07-08 ghi "fused vs unfused ΔE00 < 0,05" nhưng không nêu thống kê (mean/p95/max) và định dạng texture trung gian. Đo vibsat + HSL gộp so với hai pass:
  - Trung gian f32: p95 ≤ 0,0002; max 0,002 trên màu trong Rec.2020. Màu ngoài gamut max 0,052 (llvmpipe) / 0,091 (RTX 5070 Ti), vì LMS ≈ 0 làm `cbrt` mất chính xác khi pass tách đi vòng qua RGB.
  - Trung gian binary16 như pipeline: AC-P07-01 p95 0,034, max 0,084; vibrance +100 và 8 dải xen kẽ ±100: mean 0,020, p95 0,058, max 0,44 trong gamut (9,2 ngoài gamut). Sai số là của pass tách; bản gộp khớp CPU với max 0,093.
  - Test đang chặn: f32 mean, p95 (mọi màu) và max (trong gamut) < 0,05; binary16 chỉ mean < 0,05. Cần Imaging xác nhận cách đọc này.
- `HslParamsGpu` chưa có hàm đóng gói từ `HslResolved` và `color_mega.wgsl` chưa có host trong `literaw-gpu` (ngoài Files của T-P07-05); hiện chỉ test đóng gói uniform.
- `GradingParamsGpu` cũng vậy (T-P07-09): `MegaPass::set_grading` nhận byte đã đóng gói, hàm đóng gói hiện chỉ có trong `grading_parity.rs`. T-P07-09 sửa thêm `literaw-gpu/src/megapass.rs` (ngoài Files) vì shader mới cần host bind `GP`.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Imaging: ___  Trend Curator: ___  PM: ___
