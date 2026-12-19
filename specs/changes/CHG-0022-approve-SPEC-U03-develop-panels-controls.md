---
id: CHG-0022
title: Duyệt SPEC-U03-develop-panels-controls (đóng câu hỏi mở Q-U03-01..09, đồng bộ hợp đồng, Draft→Approved)
spec: SPEC-U03-develop-panels-controls
status: Approved
owner: Tech Lead
---
# CHG-0022 — Duyệt SPEC-U03-develop-panels-controls (Gate S1/S2)

> Thực hiện theo ủy quyền duyệt của chủ dự án (tiền lệ `8dd2b61` / `CHG-0001`). Toàn bộ câu hỏi mở `Q-U03-01`…`Q-U03-09` trong `specs/features/SPEC-U03-develop-panels-controls/spec.md` được đóng, đối chiếu chéo với mã đã merge (`crates/literaw-app/src/ipc/events.rs`, `ui/src/lib/ipc/frames.ts`, `tools/eslint-plugin-literaw/`) và các spec đã `Approved` (`SPEC-F04`, `SPEC-F05`, `SPEC-P02`, `SPEC-P03`, `SPEC-P05`…`SPEC-P09`, `SPEC-P13`), sau đó chuyển `SPEC-U03` sang `Approved` (`spec.md` v0.2, `plan.md` v0.2, `tasks.md` `Active`). Không sửa spec đã `Approved` nào, không sửa `specs/README.md` hay `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md` (để đợt đồng bộ sau).

## 1. Quyết định đóng câu hỏi mở (Q-U03-01…09)

| Câu hỏi | Quyết định | Căn cứ & tác động |
|---|---|---|
| **Q-U03-01** (key i18n chưa có cho path trong catalog) | **Theo đề xuất:** test phủ ở mức cảnh báo (`DEVUI_COVERAGE_STRICT=0`) tới khi P05–P10 Done i18n, bật lỗi ở `T-U03-16`; chỉ path `i18n ≠ null` bắt buộc phủ. Trục bánh xe dùng chuỗi thường `edit.grading.axis.*` (aria), tooltip dùng key cha `edit.grading.{shadows,midtones,highlights,global}`. | Khớp `Q-P07-05` (lá wheel giữ `i18n = null`) và `Q-P06-03` (key `edit.curve.param_*` qua CHG P02 ở `T-P06-15`). |
| **Q-U03-02** (nhấp đúp về `default` hay `neutral`) | **`default` theo loại nguồn** (`defaultRgb` cho ảnh không RAW). | Đã chốt bởi `DEC-098`; khớp `FR-031`, `REQ-P02-21`. |
| **Q-U03-03** (phím tắt mới) | **`W` = eyedropper WB** (phạm vi `edit`); **Crop = `Shift+C`** (đã công bố ở guide `11-phim-tat`), **không** dùng `R`. | Phương án thận trọng: không đổi tài liệu người dùng, tránh một phím hai nghĩa giữa `edit`/`retouch`; `W` không trùng `shortcuts.default.json` U01. |
| **Q-U03-04** (cuộn chuột đổi giá trị) | **Giữ REQ-U03-10:** chỉ đổi khi slider có focus hoặc giữ `Alt`. | Tránh đổi nhầm khi cuộn panel (Hiến chương 2); phản hồi beta ghi `verification.md` §6, đổi hành vi ⇒ CHG. |
| **Q-U03-05** (anchor guide không khớp mục lục) | **Chỉ dùng anchor đã có** trong `03-chinh-sua-co-ban` và `04-mau-sac-hsl-color-grading`; tool-leaf mới: thao tác slider → `#che-do-su-dung`, histogram → `#phoi-sang-va-tone`. | Đã kiểm anchor có thật trong `docs/05-ux/user-guide/vi/`; U05 lint chặn anchor gãy. |
| **Q-U03-06** (loupe 1:1 trong Chi tiết) | **Nút "Xem 100 %"** (`edit.detail.view_100`) gọi zoom U04; loupe nhúng hoãn v1.x. | Khớp `SPEC-P09` §6 (Approved). |
| **Q-U03-07** (`Alt` xem mặt nạ Masking) | **Chủ sở hữu SPEC-P09**; lệnh chẩn đoán (đề xuất `dev_set_view_debug`) qua CHG cộng thêm vào `SPEC-F04` do P09 mở. **U03 1.0 không hiện thực** (chuyển vào Ngoài phạm vi). | P09 sinh đầu ra debug `m` (`T-P09-09`); F04 Approved không sửa trực tiếp. |
| **Q-U03-08** (định nghĩa "cháy") | **Một định nghĩa chung với U04** (`DEC-099`, `REQ-U04-15`) trên khung hiển thị 8-bit: cháy sáng = ≥ 1 kênh = 255; mất tối = mọi kênh = 0. Chỉ báo histogram: cháy sáng = ∃c `bins[c][255] > 0`; mất tối = ∀c∈{R,G,B} `bins[c][0] > 0`. | Mã 255/0 nằm trong ngưỡng `≥ 99 %/≤ 1 %` của FR-027; histogram F04 (Approved) chỉ có bin theo kênh nên chỉ báo mất tối là điều kiện cần (overlay U04 chính xác từng pixel). |
| **Q-U03-09** (vị trí lint `no-param-literal`) | **`tools/eslint-plugin-literaw/src/rules/no-param-literal.ts`**, đăng ký ở `src/index.mjs`; U03 sở hữu rule, chủ F05 review. | Khớp cấu trúc plugin đã merge (`no-literal-ui-string`, `require-help-key`). |

## 2. Đồng bộ hợp đồng với mã đã merge & spec Approved

- **Manifest (`contracts/panel-manifest.develop.json`) khớp `SPEC-P02` `params.schema.json`:** sửa path sai `/look/lut_amount` → `/look/amount`, `/grading/midtones/*` → `/grading/mids/*`, `/sharpen/masking` → `/sharpen/mask`, `/denoise/color` → `/denoise/chroma`, `/geometry/angle` → `/geometry/crop/angle`. Bổ sung path có `i18n ≠ null` còn thiếu: `/denoise/mode` (toggle, `Q-P09-07`), `/lens/enable`, `/geometry/rotate` + `/geometry/flip_h` (action `rotate_flip` qua `geom_rotate`, `REQ-P10-09`); thêm `/denoise/ai_strength`, `/profile/intensity`, `/geometry/crop/{x,y,w,h}` (tương đương bàn phím cho crop). `/demosaic/method` chuyển từ `ownedElsewhere` vào panel Chi tiết (Select) theo `SPEC-P03` §6 (Approved). `ownedElsewhere` thêm `/heal` (M06), `/ai` (M03/M04), `/look/film_sim` (P08, v1). Kiểm bằng script: 0 path thừa, 0 trùng, 0 path thiếu so với schema.
- **Panel `edit.color` (U01 `panel-registry.md`):** Vibrance/Saturation chuyển từ `edit.basic` sang `edit.color`; `resetSections` của `edit.basic` = `wb, exposure, tone, presence` — khớp AC-U03-10.
- **Đặt lại nhóm (REQ-U03-13):** `dev_reset_params` của P02 chỉ nhận 1 `path`; để "Đặt lại" nhiều section thành **1 bước History**, U03 gửi 1 `dev_set_params{patch:{<section>:null,…}, label:'reset'}` (RFC 7396, `REQ-P02-06`); "Đặt lại tất cả" giữ `dev_reset_params{scope:'all'}`.
- **Tên IPC theo spec Approved:** `dev_pick_wb` → `dev_wb_pick(sessionId, x, y, radius=2)` + xử lý `clamped`/`E_INVALID_ARG{path:"wb_pick"}` (`REQ-P05-06/07`); `dev_auto_tone(sessionId, include_wb=false)` (`Q-P05-04`); nhập LUT `look_import_lut`/`look_import_lut_bytes`, lỗi qua `E_INVALID_ARG` `params.path = lut|hald` → `common.error.lut_invalid`/`hald_invalid` (`DEC-154`, CHG-0017).
- **`dev://params-changed`:** liệt kê nguồn theo `ChangeSource` đã merge (`ui|undo|redo|preset|auto|snapshot|reset`), bỏ `sync` không tồn tại.
- **Thang mired:** hàm thuần `scales.ts` theo P05 plan §2.5, chọn bằng `scale:"mired"` của manifest — không cần CHG thêm `x-literaw.scale` vào P02.
- **Bánh xe màu:** `h` = hue HSV sRGB theo `REQ-P07-13`; hiển thị 0° ở 3 giờ, ngược chiều kim đồng hồ (bỏ tham chiếu không tồn tại tới `hsl_types.rs`).
- **Không thêm dependency:** thay property test fast-check (chưa có trong `ui/package.json`) bằng duyệt toàn bộ lưới `step`.
- **`devui_types.ts`:** thêm `widget:"toggle"`, action `rotate_flip` có `paths`.
- **`tasks.md`:** bổ sung Depends còn thiếu (`T-F04-04/05/07/08`, `T-U01-04/08`, `T-U04-08`, `T-P05-21/22`, `T-P07-10`, `T-P08-12`, `T-P10-03/09`; tất cả tồn tại), sửa đường dẫn plugin ESLint, thêm `ui/package.json` (script `fixtures:catalog`) và `ColorPanel.svelte` vào `Files`, sửa đồ thị phụ thuộc cho khớp `Depends`, "Test trước" cho `T-U03-16`; front matter `status: Active`, 16 task giữ `Todo`.

## 3. Rủi ro còn lại & hạng mục theo dõi

1. **`dev_get_histogram` và `dev_get_pixel_info` chưa có task core** ở spec nào (F04 binary-frames ghi chủ `SPEC-P11/U03`). Khi duyệt SPEC-P11 (Draft) phải nhận hai lệnh; T-U03-06 làm trên mock IPC tới khi có.
2. **Chỉ báo mất tối** là điều kiện cần (bin theo kênh), có thể sáng khi overlay U04 không có pixel nào; chính xác hóa cần thêm số đếm clip vào khung HISTOGRAM ⇒ CHG F04.
3. **`Alt` xem mặt nạ Masking** (P09) chờ CHG F04 do P09 mở.
4. **Tọa độ eyedropper:** `dev_wb_pick` nhận px ảnh gốc, còn `CanvasToolHost` trả tọa độ chuẩn hóa khung V; phép đổi V→nguồn cần `map_view_to_source` (P10, Draft) — xác nhận khi duyệt P10/U04.
5. **Phụ thuộc spec Draft:** U01 (`PanelRegistry`, `ShortcutRegistry`), U04 (`CanvasToolHost`, `toggleClipping`), P10 (`geom_rotate`, `fit_crop`), P11 — nếu các spec này đổi khi duyệt, U03 cập nhật qua CHG.
