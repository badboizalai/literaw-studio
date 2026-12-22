---
id: CHG-013
title: Đồng bộ tài liệu vị trí & công thức DRT v1 (N18), band da Oklab, thứ tự Vibrance/Saturation ở N11 và danh mục TC SPEC-P05
spec: SPEC-P05
status: Approved            # Draft|Review|Approved|Merged|Rejected
owner: Imaging Lead (A/R) · Tech Lead (C) · QA (C) · UX/Content (C)
---
# CHG-013 — Đồng bộ tài liệu & kiểm thử liên quan SPEC-P05

> Nguồn quyết định: Q-P05-01 (DEC-036, đã áp qua CHG-003), Q-P05-02 (Vibrance/Saturation trong N11 trước HSL), Q-P05-03 (DRT v1 chỉ ở N18), Q-P05-09 (band da Oklab tâm 58° ± 22°), Q-P05-10 (`tone.method = auto` dùng guided mọi Quality), Q-P05-12 (`lerp_mired`, đã áp qua CHG-007), Q-P05-15 (định nghĩa halo SYN-EDGE), chốt 2026-12-17. Spec đích: `SPEC-P05` (ghi nhận), `SPEC-P07` (đã đồng bộ `REQ-P07-01`), `SPEC-P02` (đã áp `CHG-003` và `CHG-007`). Tài liệu đích: `docs/04-architecture/02_IMAGE_PIPELINE.md` (N07, N08, N11, N18), `docs/04-architecture/03_COLOR_SCIENCE.md` (§4.1, §5), `docs/08-qa/` (bổ sung danh mục TC mới của P05).

## Vì sao
Khi chốt Q-P05-01…17 (2026-12-17) và áp `CHG-003` (HL → N04 giai đoạn H) cùng `CHG-007` (`lerp_mired` cho `/wb/temp_k`), một số tài liệu kiến trúc và kế hoạch QA đã cập nhật một phần, nhưng rà soát cuối kỳ (`T-P05-27`) cho thấy vẫn còn các điểm lệch cần đóng bằng một CHG chính thức:
1. **Vị trí & công thức DRT v1 (Q-P05-03, `REQ-P05-18`):** `02_IMAGE_PIPELINE.md` N09 và `03_COLOR_SCIENCE.md` §5 dòng đầu đã ghi nhận DRT không ở N09 mà chỉ ở N18. Tuy nhiên:
   - `02_IMAGE_PIPELINE.md` N18 (mermaid dòng 29 & bảng dòng 69) chưa liệt kê bước **DRT v1** trước gamut mapping/OETF.
   - `03_COLOR_SCIENCE.md` §5 (dòng 85–86) vẫn mô tả DRT là `y = filmic(x)` (`rational-spline kiểu darktable "filmic v7" 3 tham số`, `"Adobe-like"`) thay vì **DRT v1** (`F(x) = M_in⁻¹ · T(M_in · x)`, inset luminance `s = 0,12`, log-logistic `T(x) = x^c/(x^c + k^c)`, `c = 1,4`, `T(0,1845) = 0,1845`, khả nghịch giải tích, không tham số người dùng) và còn chứa tên sản phẩm bên thứ ba (Hiến chương 9.3).
   - `03_COLOR_SCIENCE.md` §5 (dòng 88–89) vẫn ghi `σ_r = 0.25·log` và `halo score (độ vượt trội gradient > 5%)` thay vì Fast LLF `K = 8, σ_r = 1 EV` (`REQ-P05-12`) và halo MT-1 `≤ ΔL* 3` trong dải 2–64 px quanh biên trên SYN-EDGE (`REQ-P05-15`, `Q-P05-15`).
2. **Band da Oklab & kiểm thử (Q-P05-09, `REQ-P05-17/-17b`):** `docs/08-qa/02_UNIT_TEST_PLAN.md` (`TC-UNIT-CURVE-010`, `TC-UNIT-CURVE-015`) đã đổi sang band da Oklab tâm 58°, nửa rộng 22°. Tuy nhiên:
   - `03_COLOR_SCIENCE.md` §4.1 (dòng 77) vẫn ghi `Okhsl, hue h ∈ [15°, 55°], s ∈ [0.15, 0.75], l ∈ [0.15, 0.95]` — lệch với `SkinBand` v1 (Oklab tâm 58°, nửa rộng 22°, mềm 10° / lõi 44–72°; `C`, `L` theo `plan.md` §6) và chưa phân tách rõ với `protect_weight` Lab của `SPEC-P08` (`DEC-037`).
   - `02_IMAGE_PIPELINE.md` N11 (dòng 62) vẫn ghi `hue da (≈ 20°–50° Okhsl)` và `Okhsl conversion`.
3. **Vibrance/Saturation ở N11 (Q-P05-02, `REQ-P05-17b`, `REQ-P07-01`):** `SPEC-P07` đã chốt thứ tự thực thi trong N11 là `vibrance → saturation` (hàm `vibsat_apply` của P05) → `HSL 8 dải` (P07) trên cùng không gian **OkLCh** (từ Rec.2020 linear), và giữ `TC-UNIT-CURVE-012/-015` ở P05. `02_IMAGE_PIPELINE.md` N11 (dòng 62) cần cập nhật đúng thứ tự, không gian OkLCh và công thức vibrance có bảo vệ da `w_skin`.
4. **Dư âm `CHG-003` & `Q-P05-10` trong `02_IMAGE_PIPELINE.md`:** Bảng & sơ đồ N07 (dòng 18, 58) vẫn ghi `Exposure + Highlight recovery` và `"inpaint-opposed" (darktable-style)` dù `CHG-003` (`Merged`) đã dời giai đoạn H về cuối N04; bảng N08 (dòng 59) vẫn ghi `Preview Interactive dùng guided filter` dễ hiểu nhầm `auto` đổi thuật toán khi settle (`Q-P05-10` chốt `auto` dùng guided mọi Quality).
5. **Danh mục TC mới của SPEC-P05:** Bổ sung `TC-UNIT-TONE-001…005`, `TC-UNIT-WB-001`, `TC-GOLD-TONE-001…006`, `TC-INT-TONE-001…004`, `TC-PERF-TONE-001…003` vào kế hoạch kiểm thử `docs/08-qa/`.

## Ảnh hưởng
- **Hiện trạng đã đồng bộ (không cần sửa lại):**
  - `SPEC-P02` (`CHG-003` Merged, `DEC-036`): `/exposure/hl_reconstruct` → N04 (giai đoạn H), N07 chỉ đọc `exposure.*` trừ `hl_reconstruct`, halo N07 = 0 (`REQ-P02-33…37`). Đóng `Q-P05-01`.
  - `SPEC-P02` (`CHG-007` Merged, `DEC-092`): kiểu Amount `lerp_mired` cho `/wb/temp_k` (`REQ-P02-42`). Đóng `Q-P05-12`.
  - `SPEC-P07` (`REQ-P07-01`, `contracts/hsl_types.rs`, `contracts/hsl_uniforms.wgsl`): đã lắp `vibsat_apply` (P05) vào N11 trước HSL 8 dải trong OkLCh.
  - `docs/04-architecture/02_IMAGE_PIPELINE.md` N09 (dòng 20, 60) & `docs/04-architecture/03_COLOR_SCIENCE.md` §5 (dòng 84): đã ghi DRT chỉ ở N18, không ở N09 (`Q-P05-03`).
  - `docs/08-qa/02_UNIT_TEST_PLAN.md` (`TC-UNIT-CURVE-010`, `TC-UNIT-CURVE-015`): đã đổi sang band da Oklab tâm 58°, ±22° (`Q-P05-09`).
- **Tài liệu cần cập nhật sau khi CHG-013 được duyệt:**
  - `docs/04-architecture/02_IMAGE_PIPELINE.md`: N04/N07 (giai đoạn H ở cuối N04 theo `CHG-003`, bỏ `"darktable-style"`), N08 (`auto` = guided mọi Quality theo `Q-P05-10`), N11 (thứ tự `vibrance → saturation (P05) → HSL (P07)`, không gian OkLCh, band da Oklab `Q-P05-09`), N18 (bổ sung bước DRT v1 theo `Q-P05-03`).
  - `docs/04-architecture/03_COLOR_SCIENCE.md`: §4.1 (đồng bộ band da Oklab `SkinBand` v1 của P05 và ghi rõ ranh giới `DEC-037` với N13/P08), §5 (thay mô tả `filmic v7` / `"Adobe-like"` bằng DRT v1 `REQ-P05-18`, cập nhật Fast LLF `K=8, σ_r=1 EV` và ngưỡng halo `≤ ΔL* 3` MT-1).
  - `docs/08-qa/02_UNIT_TEST_PLAN.md`, `03_INTEGRATION_TEST_PLAN.md`, `04_GOLDEN_IMAGE_VISUAL_REGRESSION.md`, `05_PERFORMANCE_TEST_PLAN.md`: bổ sung danh mục TC mới `TC-UNIT-TONE-001…005`, `TC-UNIT-WB-001`, `TC-GOLD-TONE-001…006`, `TC-INT-TONE-001…004`, `TC-PERF-TONE-001…003`.
- **Không sửa spec Approved:** `SPEC-P05` v0.2, `SPEC-P02`, `SPEC-P07` không đổi yêu cầu cốt lõi 1.0.

## Delta yêu cầu
### ADDED
- Bổ sung vào `docs/08-qa/`: danh mục TC của `SPEC-P05` (`TC-UNIT-TONE-001…005`, `TC-UNIT-WB-001`, `TC-GOLD-TONE-001…006`, `TC-INT-TONE-001…004`, `TC-PERF-TONE-001…003`).

### MODIFIED
- **`docs/04-architecture/02_IMAGE_PIPELINE.md`**:
  - Mermaid dòng 18 & bảng N07 dòng 58:
    - Trước: `N07 Exposure + Highlight recovery (reconstruct)` / `lan truyền "inpaint-opposed" (darktable-style) 2 mức` / `exposure:{ev:-5..5, hl_reconstruct:...}`
    - Sau: `N07 Exposure (linear 2^(ev+base_ev), fused vào color_base N05+N06+N07)` đọc `exposure.ev` (bỏ `hl_reconstruct`); ghi chú giai đoạn H (`exposure.hl_reconstruct: "off"|"clip"|"opposed"`, thuật toán tự thiết kế `HighlightStage`) chạy cuối N04 theo `CHG-003` / `DEC-036`.
  - Bảng N08 dòng 59:
    - Trước: `Preview Interactive dùng guided filter (≈4×nhanh)`
    - Sau: `tone.method = "auto"` dùng **guided filter ở mọi Quality** (preview = export, không nhảy khi settle — `Q-P05-10`); `"llf"` (Fast LLF `K = 8, σ_r = 1 EV`) là lựa chọn tường minh.
  - Bảng N11 dòng 62:
    - Trước: `hàm trọng số cosine mềm trên hue LCh/Okhsl ... Vibrance: tăng sat theo (1−sat)^γ và trọng giảm quanh hue da (≈ 20°–50° Okhsl)` / `GPU (Okhsl conversion ≈ 3 ms)`
    - Sau: Thứ tự **Vibrance → Saturation (toán & WGSL fn thuộc SPEC-P05, `REQ-P05-17b`) → HSL 8 dải (SPEC-P07, `REQ-P07-01`)** trên cùng không gian **Oklab/OkLCh** (từ linear Rec.2020); Vibrance dùng band da Oklab tâm 58°, nửa rộng 22°, mềm 10° (`Q-P05-09`).
  - Mermaid dòng 29 & bảng N18 dòng 69:
    - Trước: `Working→XYZ→target gamut (sRGB/Display P3/AdobeRGB/Rec2020) → gamut mapping → OETF → quantize`
    - Sau: `Working → DRT v1 (SPEC-P05 REQ-P05-18, Q-P05-03) → XYZ/target gamut → gamut mapping → OETF → quantize 8/16-bit + blue-noise dither`.
- **`docs/04-architecture/03_COLOR_SCIENCE.md`**:
  - §4.1 dòng 77:
    - Trước: `trong Okhsl, hue h ∈ [15°, 55°], saturation s ∈ [0.15, 0.75], lightness l ∈ [0.15, 0.95]`
    - Sau: **Band da MVP cho N10/N11 (`SkinBand` v1, `SPEC-P05` plan §6, `Q-P05-09`):** trong **Oklab/OkLCh**, `h` tâm 58° nửa rộng 22° mềm 10° (lõi 44–72°, bằng 0 ngoài 24–92°), `C` smoothstep `[0,015..0,03]` đến `[0,16..0,22]`, `L` smoothstep `[0,25..0,35]` đến `[1,1..1,3]` (hiệu chỉnh trên 60 ảnh ở `IMP-COL-008`). Ghi rõ: bảo vệ LUT tại N13 (`SPEC-P08`) dùng `protect_weight` Lab `h_ab` 20–75° đỉnh 48° (`DEC-037`).
  - §5 dòng 85–89:
    - Trước: `y = filmic(x)` (`rational-spline kiểu darktable "filmic v7" đơn giản hóa 3 tham số`, `Mặc định "Adobe-like"`), `Local Laplacian (σ_r = 0.25·log)`, `metric "halo score" (độ vượt trội gradient > 5% quanh biên)`.
    - Sau: **DRT v1 (`REQ-P05-18`, `Q-P05-03`):** `F(x) = M_in⁻¹ · T(M_in · x)` với inset luminance `s = 0,12`, log-logistic Naka–Rushton `T(x) = x^c/(x^c + k^c)`, `c = 1,4`, `T(0,1845) = 0,1845`, khả nghịch giải tích trên `[0, 1 − 2⁻¹⁰]³`, không tham số người dùng (c/s đóng băng trước Beta — `Q-P05-13`); Local tone N08 dùng guided filter (`auto`) hoặc Fast LLF (`K = 8, σ_r = 1 EV`); chỉ tiêu halo = overshoot MT-1 `L*` `≤ ΔL* 3` trong dải 2–64 px quanh biên trên SYN-EDGE (`REQ-P05-15`, `Q-P05-15`).

### REMOVED
- Không xóa yêu cầu nào; chỉ gỡ các tham chiếu tên sản phẩm/thuật toán bên thứ ba (`"darktable-style"`, `"filmic v7"`, `"Adobe-like"`) khỏi `02_IMAGE_PIPELINE.md` và `03_COLOR_SCIENCE.md` theo Hiến chương 9.3.

## Rủi ro & phương án lui
- **Rủi ro hai định nghĩa band da song song (Oklab `SkinBand` v1 cho P05/N10-N11 vs Lab `protect_weight` `DEC-037` cho P08/N13):** Nếu không ghi rõ phạm vi trong `03_COLOR_SCIENCE.md` §4.1, người cài đặt dễ nhầm lẫn góc hue giữa Oklab (~58°) và CIELAB (~48°). CHG-013 tách rõ hai phạm vi và gắn hiệu chỉnh thống nhất cho `IMP-COL-008`.
- **Rủi ro hệ số DRT v1 (c = 1,4, s = 0,12) là provisional:** Spike `S-P05-2` (`T-P05-26`) có thể tinh chỉnh trước Beta; `Q-P05-13` yêu cầu đóng băng trước Beta và thêm `process_version` ở sidecar P13.
- **Lui:** Nếu sau Spike `S-P05-1` (`T-P05-26`) Imaging/UX quyết định `tone.method = auto` chuyển sang `llf` ở Export/Settled, chỉ cần mở CHG bổ sung cập nhật `REQ-P05-12` và dòng N08 mà không ảnh hưởng các mục DRT/N11/band da của CHG-013.

## Tasks
- T-P05-CHG13-01 (sau khi CHG-013 Approved) — Cập nhật `02_IMAGE_PIPELINE.md` (N04/N07, N08, N11, N18), `03_COLOR_SCIENCE.md` (§4.1, §5) và danh mục TC SPEC-P05 trong `docs/08-qa/` (Haiku, low).

## Duyệt
Tech Lead (chủ dự án ủy quyền), 2026-12-23. Áp dụng ở T-P05-CHG13-01.
