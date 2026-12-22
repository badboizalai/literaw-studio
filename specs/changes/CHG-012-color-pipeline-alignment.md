---
id: CHG-012
title: Đồng bộ tài liệu working space Rec.2020, đổi tên `adobe_standard` → `camera_matrix`, ngưỡng NFR-035/FR-045 và hợp đồng P01 ColorData
spec: SPEC-P04
status: Approved            # Draft|Review|Approved|Merged|Rejected
owner: Imaging/Color Scientist (A/R) · Tech Lead (C) · QA (C) · BA (C) · Legal (C)
---
# CHG-012 — Đồng bộ tài liệu & hợp đồng liên quan SPEC-P04

> Nguồn quyết định: Q-P04-01 (DEC-019, Gate G0 Q-01), Q-P04-02 (ngưỡng ColorChecker & NFR-035), Q-P04-03 (`camera_matrix`, Hiến chương 9.3), Q-P04-09 (P01 `ColorData` / `DngColor`), chốt 2026-12-17. Spec đích: `SPEC-P04` (ghi nhận), `SPEC-P01` (đã cập nhật `REQ-P01-21`), `SPEC-P02` (đã cập nhật `params.schema.json`). Tài liệu đích: `docs/03-requirements/01_SRS_FUNCTIONAL.md` (FR-045, FR-049), `docs/03-requirements/02_NFR.md` (NFR-035), `docs/03-requirements/05_ACCEPTANCE_CRITERIA_MVP.md` (AC-MVP-N09), `docs/04-architecture/03_COLOR_SCIENCE.md` (§2.2–§2.3), `docs/08-qa/02_UNIT_TEST_PLAN.md` (TC-UNIT-COLOR-004 và bổ sung danh mục TC mới của P04).

## Vì sao
Khi chốt Q-P04-01..03 và Q-P04-09 (2026-12-17), phần lớn tài liệu kiến trúc và hợp đồng đã được cập nhật đợt trước, nhưng rà soát cuối kỳ (T-P04-21) cho thấy vẫn còn các điểm lệch cần đóng bằng một CHG chính thức:
1. **Working space Rec.2020 (Q-P04-01, DEC-019):** `02_IMAGE_PIPELINE.md` §2, `03_COLOR_SCIENCE.md` §1, `01_SRS_FUNCTIONAL.md` FR-049 và `02_UNIT_TEST_PLAN.md` TC-UNIT-COLOR-004 đã đổi ProPhoto → Rec.2020 linear. Tuy nhiên FR-049 và TC-UNIT-COLOR-004 vẫn trích nguồn `Q-P05-03` thay vì `DEC-019`/`Q-P04-01`, và `03_COLOR_SCIENCE.md` §2.2 (dòng 40) vẫn ghi HueSatMap dùng "ProPhoto-gamma 1.8" thay vì ProPhoto linear + sRGB-gamma cho trục V khi tag `ProfileHueSatMapEncoding = 1` (DNG Spec, `REQ-P04-09`).
2. **Đổi tên `adobe_standard` → `camera_matrix` (Q-P04-03, Hiến chương 9.3):** `SPEC-P02` `contracts/params.schema.json`, `crates/literaw-core/src/params/mod.rs`, `02_IMAGE_PIPELINE.md` N06 và user guide đã đổi sang `camera_matrix` (không còn chuỗi `adobe_standard` trong schema/code). Tuy nhiên `03_COLOR_SCIENCE.md` §2.3 (dòng 44) vẫn mô tả `camera_matrix` là `Gần LR "Adobe Color" (khi không có DCP)` — còn tên thương hiệu bên thứ ba và sai bản chất (không kèm tone curve).
3. **Ngưỡng ColorChecker mâu thuẫn (Q-P04-02):** `02_NFR.md` (NFR-035) đã đổi chuẩn đối chiếu sang Lab tham chiếu của chart (darktable là tham chiếu phụ), nhưng **ngưỡng số** tại `02_NFR.md` (`ΔE2000 trung bình ≤ 2, p95 ≤ 5`) và `05_ACCEPTANCE_CRITERIA_MVP.md` (`AC-MVP-N09: ≤ 2 (p95 ≤ 5)`) vẫn lệch với quyết định Q-P04-02 / Concept §3 / `REQ-P04-18` (`vn_neutral`: mean ≤ 3.0, max ≤ 6.0; `camera_matrix`: chỉ báo cáo, mục tiêu mean ≤ 4.0, max ≤ 9.0). `FR-045` (`01_SRS_FUNCTIONAL.md`) cũng đang ghi chung `≤ 4` chưa tách hai profile.
4. **P01 `ColorData` / `DngColor` (Q-P04-09):** `SPEC-P01` (`REQ-P01-21` và `contracts/raw_types.rs`) đã bổ sung đầy đủ 4 trường `analog_balance`, `camera_calibration`, `profile_hue_sat_map`, `baseline_exposure_offset`. Cần ghi nhận hợp đồng P01 đã sẵn sàng, giữ nguyên giả định `AB = CC = I` của `SPEC-P04` cho 1.0, và định nghĩa rõ lộ trình tiêu thụ ở follow-up mà không phá vỡ tương thích ngược.
5. **Danh mục TC mới của P04:** `SPEC-P04` bổ sung các TC `TC-UNIT-COLOR-016…025`, `TC-GOLD-COLOR-001…006`, `TC-INT-COLOR-001…003`, `TC-PERF-COLOR-001…003` cần ghi vào kế hoạch QA (`docs/08-qa/`).

## Ảnh hưởng
- **Hiện trạng đã đồng bộ (không cần sửa lại):**
  - `docs/04-architecture/02_IMAGE_PIPELINE.md` §2 & N06: đã là linear Rec.2020 (DEC-019) và `camera_matrix`.
  - `docs/04-architecture/03_COLOR_SCIENCE.md` §1: đã là linear Rec.2020 D65 (DEC-019, loại ProPhoto).
  - `specs/features/SPEC-P02-processing-graph-params/contracts/params.schema.json` & `crates/literaw-core/src/params/mod.rs`: `profile.id` pattern đã dùng `camera_matrix`.
  - `specs/features/SPEC-P01-raw-decode-metadata/spec.md` (`REQ-P01-21`) & `contracts/raw_types.rs` (`DngColor`): đã có `analog_balance`, `camera_calibration`, `profile_hue_sat_map`, `baseline_exposure_offset`.
- **Tài liệu cần cập nhật sau khi CHG-012 được duyệt:**
  - `docs/03-requirements/01_SRS_FUNCTIONAL.md`: FR-045 (tách ngưỡng `vn_neutral` vs `camera_matrix`), FR-049 (trích nguồn `DEC-019` / `Q-P04-01`).
  - `docs/03-requirements/02_NFR.md`: NFR-035 (đồng bộ ngưỡng `mean ≤ 3.0, max ≤ 6.0` cho `vn_neutral`, báo cáo `camera_matrix`).
  - `docs/03-requirements/05_ACCEPTANCE_CRITERIA_MVP.md`: AC-MVP-N09 (đồng bộ theo NFR-035).
  - `docs/04-architecture/03_COLOR_SCIENCE.md`: §2.2 (mã hóa trục V HueSatMap theo DNG Spec / `REQ-P04-09`), §2.3 (mô tả trung tính cho `camera_matrix`, bỏ tên thương hiệu).
  - `docs/08-qa/02_UNIT_TEST_PLAN.md` (và `03_INTEGRATION_TEST_PLAN.md`, `04_GOLDEN_IMAGE_VISUAL_REGRESSION.md`, `05_PERFORMANCE_TEST_PLAN.md` nếu cần): sửa trích nguồn `TC-UNIT-COLOR-004` (`DEC-019`), bổ sung danh mục TC mới `TC-UNIT-COLOR-016…025`, `TC-GOLD-COLOR-001…006`, `TC-INT-COLOR-001…003`, `TC-PERF-COLOR-001…003`.
- **Không sửa spec Approved:** `SPEC-P04` v0.2, `SPEC-P01`, `SPEC-P02` không đổi yêu cầu cốt lõi 1.0.

## Delta yêu cầu
### ADDED
- (Đề xuất cho P04 v0.3 / follow-up sau 1.0) `REQ-P04-23` (đề xuất, Ubiquitous): Khi `ColorData.dng` cung cấp `analog_balance` và/hoặc `camera_calibration`, `cam_to_work` SHALL áp đầy đủ `CM_eff(T) = diag(AB) · CC(T) · CM(T)` theo DNG Spec (thiếu ⇒ `I`, giữ tương thích bit-identical với 1.0).
- Bổ sung vào `docs/08-qa/`: danh mục TC của `SPEC-P04` (`TC-UNIT-COLOR-016…025`, `TC-GOLD-COLOR-001…006`, `TC-INT-COLOR-001…003`, `TC-PERF-COLOR-001…003`).

### MODIFIED
- **NFR-035** (`docs/03-requirements/02_NFR.md`):
  - Trước: `ΔE2000 trung bình ≤ 2, p95 ≤ 5 so với Lab tham chiếu của chart trên ColorChecker (darktable chỉ là tham chiếu phụ; Q-P04-02)`
  - Sau: `Với ColorChecker 24 (MT-0, Lab tham chiếu chart, D50/D65 & StdA), profile vn_neutral đạt ΔE2000 mean ≤ 3.0, max ≤ 6.0; camera_matrix báo cáo (mục tiêu mean ≤ 4.0, max ≤ 9.0); darktable chỉ là tham chiếu phụ (Q-P04-02, REQ-P04-18).`
- **AC-MVP-N09** (`docs/03-requirements/05_ACCEPTANCE_CRITERIA_MVP.md`):
  - Trước: `≤ 2 (p95 ≤ 5)`
  - Sau: `vn_neutral: mean ≤ 3.0, max ≤ 6.0 (camera_matrix báo cáo ≤ 4.0 / ≤ 9.0)`
- **FR-045** (`docs/03-requirements/01_SRS_FUNCTIONAL.md`):
  - Trước: `Đổi profile cập nhật preview ≤ 100 ms; ΔE2000 so với tham chiếu ≤ 4 trên ColorChecker.`
  - Sau: `Đổi profile cập nhật preview ≤ 100 ms; ColorChecker (MT-0): vn_neutral ΔE2000 mean ≤ 3.0 / max ≤ 6.0, camera_matrix báo cáo mục tiêu ≤ 4.0 / ≤ 9.0.`
- **FR-049** (`docs/03-requirements/01_SRS_FUNCTIONAL.md`) & **TC-UNIT-COLOR-004** (`docs/08-qa/02_UNIT_TEST_PLAN.md`):
  - Đổi trích nguồn `(Q-P05-03)` → `(DEC-019, Q-P04-01)`.
- **`docs/04-architecture/03_COLOR_SCIENCE.md`**:
  - §2.2 (dòng 40): `ProPhoto linear → ProPhoto-gamma 1.8` → `ProPhoto linear (trục V dùng sRGB OETF nếu tag ProfileHueSatMapEncoding = 1 theo DNG Spec, REQ-P04-09)`.
  - §2.3 (dòng 44): thay `Gần LR "Adobe Color" (khi không có DCP) | ma trận + tone curve nhẹ tự dựng` → `Ma trận hiệu chuẩn DNG trực tiếp (mặc định không LUT) | ma trận camera không LUT (DRT v1 xử lý đường cong ở N18; Q-P04-03)`.

### REMOVED
- Không xóa yêu cầu nào; chỉ gỡ tham chiếu thương hiệu `"Adobe Color"` khỏi mô tả `camera_matrix` trong `03_COLOR_SCIENCE.md` (Hiến chương 9.3).

## Rủi ro & phương án lui
- **Rủi ro nới ngưỡng NFR-035 (mean 2 → 3):** Ngưỡng cũ `≤ 2` so với darktable không khả thi về mặt vật lý cho máy ảnh phi-Luther chỉ dùng ma trận 3×3 và tạo xung đột với Concept §3 (`≤ 3 / ≤ 6`). Đồng bộ về `≤ 3.0 / ≤ 6.0` loại bỏ mâu thuẫn giữa SRS/NFR/Spec.
- **Lui:** Nếu PM muốn giữ ngưỡng chặt hơn `≤ 2.0` cho một tập body cụ thể, tách thành mục tiêu phụ (target) trong `IMP-COL-006` (`vn_neutral` v1) mà không đổi gate MVP của NFR-035.

## Tasks
- T-P04-CHG12-01 (sau khi CHG-012 Approved) — Cập nhật `01_SRS_FUNCTIONAL.md` (FR-045, FR-049), `02_NFR.md` (NFR-035), `05_ACCEPTANCE_CRITERIA_MVP.md` (AC-MVP-N09), `03_COLOR_SCIENCE.md` (§2.2–§2.3) và danh mục TC trong `docs/08-qa/` (Haiku, low).
- Follow-up (v0.3 / sau 1.0): tiêu thụ `DngColor.analog_balance` và `DngColor.camera_calibration` trong `crates/literaw-color/src/dng.rs`.

## Duyệt
Tech Lead (chủ dự án ủy quyền), 2026-12-23. Áp dụng ở T-P04-CHG12-01.
