---
id: CHG-0019
title: Duyệt SPEC-P10-optics-geometry (Gate S1/S2 — đóng câu hỏi mở Q-P10-01..09, rà soát đồng bộ, Draft → Approved)
spec: SPEC-P10-optics-geometry
status: Approved
owner: Tech Lead
---
# CHG-0019 — Duyệt SPEC-P10-optics-geometry (Draft → Approved)

> Ủy quyền duyệt từ chủ dự án (Gate S1/S2, tiền lệ commit `8dd2b61` / CHG-0001). Ngày duyệt: 2026-12-19.
> Không chỉnh sửa bất kỳ spec nào đã `Approved` (`SPEC-P01`..`SPEC-P05`, `SPEC-P13`, `SPEC-F04`, `SPEC-F05`), không chỉnh `specs/README.md` hay `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md` (đồng bộ ở lượt sau).

## 1. Bối cảnh & mục tiêu
Chuẩn bị `SPEC-P10-optics-geometry` (`spec.md`, `plan.md`, `tasks.md`, `verification.md`, `contracts/`) từ `Draft` lên `Approved` (Gate S1/S2):
1. Đóng toàn bộ câu hỏi mở `Q-P10-01`..`Q-P10-09` theo khuyến nghị của spec/plan, Hiến chương, `DEC-nnn` hiện hành (`DEC-046`, `DEC-056`, `DEC-057`, `DEC-061`, `DEC-132`, `DEC-159`, `DEC-162`) và mã đã merge trong `crates/`.
2. Rà soát và sửa các sai lệch trong spec Draft so với mã đã merge và các spec đã `Approved`.
3. Kiểm tra đồ thị phụ thuộc, `Files`, `Routing`, test-first và trạng thái `Todo` trong `tasks.md`.

## 2. Quyết định đóng câu hỏi mở (`Q-P10-01`..`Q-P10-09`)
| Câu hỏi | Quyết định | Lý do & tham chiếu | Hạng mục xác minh / theo dõi |
|---|---|---|---|
| **Q-P10-01** | Chốt công thức chuẩn hóa bán kính theo tài liệu công khai lensfun: distortion/TCA `R_n = (diag_cam_px / 2)·(cf_cam / cf_cal) / √(1 + a_cal²)` (nửa cạnh ngắn khung hiệu chuẩn, `a_cal` mặc định `1.5`); vignetting `R_n_vig = (diag_cam_px / 2)·(cf_cam / cf_cal)` (nửa đường chéo khung hiệu chuẩn). Sửa nhầm tỉ số `cf_cal/cf_cam` → `cf_cam/cf_cal` trong `plan.md` §2.2. | Đúng vật lý ảnh: ống FF (`cf_cal=1`) lắp trên APS-C (`cf_cam=1,5`) chỉ dùng vòng ảnh `2/3`, nên `R_n` lớn hơn `1,5×` để `r = \|p−c\|/R_n` nhỏ đi `1,5×`. Tuân thủ clean-room (Hiến chương 9, `DEC-057`). | **Rủi ro cao nhất của P10**: tách thành `T-P10-18` (Spike `S-P10-1`, Opus high, 1 ngày) xác minh hộp đen trên 5 ống kính chụp lưới thật (FF/APS-C/MFT) trước khi chốt `T-P10-07`; ghi `verification.md` `V-P10-Q01`. |
| **Q-P10-02** | Đã đóng trước đó bởi `CHG-005` / `DEC-056` (TCA nằm ở N17 trong `GeomMap`, `/lens/ca` → N17, N02 chỉ còn vignetting). | Khớp `crates/literaw-core/src/graph/registry.rs` và `params/mod.rs`. | Không còn việc tồn đọng. |
| **Q-P10-03** | Chốt theo `DEC-057`: 1.0 **không** link thư viện lensfun (LGPL); tự cài đặt clean-room từ tài liệu công khai; phân phối DB XML CC-BY-SA 3.0 tách rời trong `resources/lensfun-db/` kèm `ATTRIBUTION.md` + bản văn license và ghi công trong About; người dùng ghi đè qua `AppPaths` (`%APPDATA%/LiteRAW/lensfun-db/`, `DEC-132`). | Tránh nghĩa vụ LGPL-3.0 trên Windows (Hiến chương 8.2, 9); đúng `01_OSS_CATALOG.md` §4 & §16. | Soạn ADR mới (đề xuất) và trình Legal ký duyệt ghi công CC-BY-SA (`T-P10-17`, `verification.md` `V-P10-Q03`). |
| **Q-P10-04** | **Hoãn defringe màu dọc trục (FR-055)** sang v1.1 (giữ trong Out of scope 1.0). | `SPEC-P02` `params/2` đã Approved chỉ có `lens.ca: bool`; `FR-055` ưu tiên `S` và được đáp ứng ≥ 70 % giảm viền bằng TCA profile + auto-TCA (`REQ-P10-05/-06`). Không sửa `SPEC-P02`. | Mở CHG bổ sung `lens.defringe` ở v1.1 nếu cần. |
| **Q-P10-05** | **Hoãn DNG opcode list** (`WarpRectilinear`, `FixVignetteRadial`, `GainMap`) sang v1.1 (giữ trong Out of scope 1.0). | `SPEC-P01` đã Approved không xuất opcode; không sửa `SPEC-P01`. Ảnh DNG ở 1.0 dùng profile lensfun + auto-TCA. | Xét ở v1.1 cùng nâng cấp `SPEC-P01`. |
| **Q-P10-06** | (1) Chốt hằng số v1: `PERSPECTIVE_MAX_DEG = 30.0°` (`v/h = ±100`), `DEFAULT_F35_MM = 28.0 mm` khi thiếu EXIF `focal_35mm`; (2) **không thêm `perspective.aspect` ở 1.0**, hoãn sang v1.1. | `SPEC-P02` `params/2` đã Approved chỉ có `geometry.perspective.{v, h, rotate, scale}`; `FR-059` là ưu tiên `S` / release `v1` sau cờ `geom.perspective`. | UX rà soát cảm giác slider trước khi bật cờ `geom.perspective` (`verification.md` `V-P10-Q06`). |
| **Q-P10-07** | **Có — gộp vào cùng 1 bước undo**: khi "Giới hạn trong ảnh" bật, thay đổi tham số nguồn (`crop.angle`, `perspective.*`, `lens.distortion`) và `geometry.crop` do `fit_crop` tính ra được áp trong **cùng một patch nguyên tử** kèm `coalesce_key` của thao tác kéo. | Dùng trực tiếp cơ chế `REQ-P13-17/-18` của `SPEC-P13` đã Approved, không cần sửa P13; 1 lần Undo hoàn nguyên cả hai. | Kiểm chứng trong `TC-UNIT-GEO-003` (`AC-P10-08`). |
| **Q-P10-08** | Đặt thành **module `literaw-core::optics`** (`crates/literaw-core/src/optics/`), **không tạo crate mới `literaw-optics`**. | Giữ nguyên cấu trúc workspace (`Cargo.toml`, `01_REPO_STRUCTURE.md` §1–2), tránh phụ thuộc vòng giữa `optics` ↔ `geom`/`raw`/`ops::pyramid`/`nodes`; khớp tiền lệ `literaw-core::nodes::*`. Thêm `quick-xml` (MIT, BOM §11) vào `literaw-core` sau `cargo deny check`. | Đã cập nhật toàn bộ `Files:` trong `plan.md` và `tasks.md`. |
| **Q-P10-09** | Chốt theo `DEC-046`: **resize đầu ra khi export gộp vào lần resample tuyến tính duy nhất của N17** (`GeomMap.out_scale`, `WarpParams.out_size` là kích thước đích cuối cùng; downscale > 4× đọc từ pyramid level để bán kính Lanczos-3 ≤ 12 px); N19 chỉ còn output sharpening (P12). | Nhất quán với `DEC-046`, `SPEC-P11` `REQ-P11-14`, `SPEC-P12` `REQ-P12-13`. | Kiểm chứng cùng `TC-GOLD-GEO-001` và `SPEC-P12` `TC-GOLD-EXP-002`. |

## 3. Rà soát đồng bộ với mã đã merge & spec đã Approved
1. **Đường dẫn crate & IPC (`SPEC-F04`, `DEC-162`, `crates/literaw-app/`)**:
   - Sửa toàn bộ tham chiếu `src-tauri/src/commands/geom.rs` (không tồn tại) → `crates/literaw-app/src/ipc/geom.rs` + re-export `pub` command trong `crates/literaw-app/src/ipc/commands.rs` (tránh lỗi `E0255` của `tauri-specta`, `DEC-162`).
   - Sửa `crates/literaw-optics/` → `crates/literaw-core/src/optics/`, `tests/data/` & `tests/golden/` → `testdata/optics/` & `testdata/golden/` (khớp `01_REPO_STRUCTURE.md` và `SPEC-P04`).
   - Cập nhật `contracts/geom_types.rs` và `contracts/geom_ipc.schema.json`: bổ sung `#[serde(rename_all = "camelCase")]` bị thiếu trên `CropRect` (`angle_deg` → `angleDeg`), đổi `LensMatch.reason` từ `String` sang enum `LensMatchReason` khớp schema, thêm `specta::Type` và các struct IPC (`GeomMapRequest/Response`, `GeomRotateRequest`, `GeomFitCropRequest`, `LensListRequest/Response`, `LensProfileItem`) không dùng `u64`/`i64` (`DEC-162`).
   - Đồng bộ chữ ký lệnh IPC trong `REQ-P10-09` (`geom_rotate({sessionId, delta, flipH, flipV})`) và `REQ-P10-15` (`{sessionId, points}`).
2. **Tham số `params.schema.json` (`SPEC-P02` v0.5) & `ImageMeta` (`SPEC-P01`)**:
   - Xác nhận mọi path `lens.{enable, profile_id, distortion, vignette, ca}` và `geometry.{crop.{x,y,w,h,angle,aspect}, rotate, flip_h, perspective.{v,h,rotate,scale}}` cùng ánh xạ node `N02`/`N17` khớp `crates/literaw-core/src/params/mod.rs` và `registry.rs` (`DEC-159`).
   - Làm rõ hành vi `lens.enable = false` và `lens.profile_id = "none"` (`REQ-P10-02/-07`); đổi `lens.ca*` → `lens.ca`; ghi rõ `distance_m` vắng trong `SPEC-P01` `ExposureInfo` 1.0 ⇒ `1/d = 0` (`∞`).
3. **Event `dev://render-state` (`SPEC-F04`/`SPEC-P02`)**:
   - `SPEC-F04` `contracts/events.md` chưa có trường `outOfBounds` trên `dev://render-state`. Giữ `SPEC-F04` không đổi trong CHG này; ghi rõ trong `REQ-P10-14` và `T-P10-17` rằng `outOfBounds?: boolean` là trường tùy chọn tương thích ngược cần CHG nhỏ cho F04/P02.
4. **Sửa lỗi đánh máy & số điều Hiến chương**:
   - Sửa "kết quả bất định" → **"kết quả tất định"** (`REQ-P10-20`, `plan.md` §1) theo `NFR-034`.
   - Hiệu chỉnh số điều Hiến chương trong `plan.md` §1 và `verification.md` §5 (`3, 4.1–4.4, 8.1, 9, 10, 12.1`).
5. **Đồ thị task (`tasks.md`) & trạng thái front matter**:
   - Tách Spike `S-P10-1` khỏi `T-P10-17` (Haiku, cuối cùng) thành `T-P10-18` (Opus high, phụ thuộc `T-P10-01`, là tiền điều kiện của `T-P10-07`) mà không đánh số lại `T-P10-01..17` (giữ nguyên liên kết `T-P10-08` từ `SPEC-P07`, `T-P10-13` từ `SPEC-P02`).
   - Xác minh mọi task đều có `Depends` (ID tồn tại, không vòng), `Files`, `Routing` (model + effort), `Test trước`, `Trạng thái: Todo`.
   - Trạng thái front matter: `spec.md` → `Approved` (`v0.3`), `plan.md` → `Approved` (`v0.2`), `tasks.md` → `Active` (theo `tools/speclint/speclint.rules.yaml`, `tasks` chỉ cho phép `Draft|Active|Done`), `verification.md` giữ `Draft`.

## 4. Kiểm chứng
- `cargo run -q -p speclint -- check specs docs` → 0 error(s), 0 warning(s).
