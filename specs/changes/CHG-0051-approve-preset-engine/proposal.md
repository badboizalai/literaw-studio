---
id: CHG-0051
title: Duyệt SPEC-L01-preset-engine (đóng câu hỏi mở Q1..Q9, đồng bộ hợp đồng, Draft→Approved)
spec: SPEC-L01-preset-engine
status: Approved
owner: Tech Lead
---
# CHG-0051 — Duyệt SPEC-L01-preset-engine (Gate S1/S2)

> Thực hiện theo ủy quyền duyệt của chủ dự án (tiền lệ `8dd2b61` / `CHG-0001`, `CHG-0033`). Phạm vi do chủ dự án chốt: hoàn thành v1 trước, không thêm tính năng; phần không cần cho v1 ghi "hoãn". `spec.md` và `plan.md` v0.2 `Approved`, `tasks.md` `Active`. Không sửa spec `Approved` nào, không sửa `specs/README.md` hay `06_CONSISTENCY_DECISIONS.md` (đợt đồng bộ sau).

## 1. Quyết định đóng câu hỏi mở

| Câu hỏi | Quyết định | Căn cứ |
|---|---|---|
| **Q1** (loại Amount, lớp/nhóm lá) | Dùng lại `literaw_core::params::AmountRule`; lớp/nhóm lá là bảng trong `literaw-preset` có test phủ mọi lá của `params_schema()`, không thêm `x-literaw.preset/group` vào P02. | CHG-007 và T-P02-24 đã merge; tránh sửa schema P02 Approved. |
| **Q2** (phạm vi `skin_protect`) | Toàn chuỗi màu (`look.skin_protect_scope = color_stack`) khi nhóm `color` được áp; chỉ nhóm `look` thì giữ phạm vi hiện tại. | DEC-092, REQ-P08-30. |
| **Q3** (gốc Amount) | Trạng thái trước khi áp preset. | DEC-090, FR-119, BR-003. |
| **Q4** (đơn vị WB nghiên cứu) | Preset lưu `temp_mired_delta`, `tint_delta`. Hệ số `−3·temp` là ước lượng, nằm ở công cụ chuyển đổi của L04 và hiệu chỉnh ở đó. | Không ảnh hưởng định dạng L01. |
| **Q5** (lưu lớp retouch dạng mẫu) | Không ở v1, chỉ `retouch_recipe`. Hoãn v1.x. | Đề xuất của spec; lớp retouch phụ thuộc mặt trong ảnh. |
| **Q6** (tên preset qua locale) | Preset hệ thống qua key; preset user/pack là văn bản `{vi, en?}`. | IMP-I18N-007; nội dung người dùng. |
| **Q7** (khóa tin cậy pack) | Chỉ khóa nhà phát hành nhúng trong ứng dụng. Người dùng thêm khóa và marketplace hoãn v2. | Phương án thận trọng nhất. |
| **Q8** (key lỗi) | `common.error.preset_invalid`. | DEC-011, DEC-154; 05_API_CONTRACTS §2 đã đúng. |
| **Q9** (curve 0–255) | Xác nhận quy tắc P06 §7, áp trong công cụ chuyển đổi của L04. | Q-P06-06 đã chốt. |

## 2. Quyết định thêm khi đối chiếu với mã đã merge và spec Approved

- **Vị trí mã:** crate `literaw-preset` (khung có sẵn, 01_REPO_STRUCTURE) thay cho `literaw-io/src/preset`. Duyệt cạnh phụ thuộc mới `literaw-preset → literaw-core`; `tools/check-crate-graph.sh` và 01_REPO_STRUCTURE §2 đang cấm, T-L01-01 sửa cả hai. Không tạo vòng.
- **WB tương đối** tính từ WB as-shot, không từ WB đang chỉnh, để thử nhiều preset không cộng dồn. Khi nội suy, A dùng nhiệt độ hiệu dụng vì `wb.temp_k` lưu trong params không đúng khi `mode = as_shot`.
- **`skin_protect` gốc** là trường tùy chọn, vắng = không chạm (DEC-091); các path tương ứng trong `params` bị bỏ qua có báo cáo.
- **Lớp `never` thêm** `tone.method`, `exposure.hl_reconstruct` (bản nháp ghi `opt_in`), `ai.*`, `heal.ops`: phụ thuộc máy hoặc ảnh, không phải look.
- **`crop_aspect`** tính lại khung bằng `geom::fit_crop` trong cùng patch, vì chỉ đổi `aspect` sẽ làm méo ảnh; `free`/`custom` bị bỏ qua.
- **Amount sau khi mở lại ảnh:** tệp preset bị xóa/sửa hoặc entry gốc đã bị cắt ⇒ "đã tách". Bản nháp định lấy B từ `value` trong History, nhưng `value` là P(t) đã làm tròn/kẹp nên không suy lại được B.
- **`params_schema_version` tối thiểu = 2** (giá trị hiện tại của P02); 1.0 phát hành với chuỗi migrate rỗng.
- **IPC:** bỏ các mã `E_CONFLICT`, `E_READONLY`, `E_IO` (không có trong `ErrorCode`) ⇒ `E_INVALID_STATE`, `E_PERMISSION` và ánh xạ `CoreError::Io` hiện có. Bỏ `job://prompt` và `preset://library-changed` (F04 không có) ⇒ trả `needs_confirmation`, UI gọi lại `preset_list`. Bỏ command `preset_thumb` ⇒ URL `literaw://preset-thumb`. Hover dùng `variant = after` với `gen` mới, không thêm trường vào `dev://preview-frame`.
- **i18n:** `locale.schema.json` (F05) chỉ cho module `preset` chứa tool-leaf ⇒ chuỗi đơn, tag và category chuyển sang `common.preset.*`; `common.history.*` là key mới.
- **Tên preset** chỉ có `vi`, `en` (bỏ `zh` khỏi hợp đồng nháp).
- **Tasks:** 14 task giữ nguyên id và `Todo`; sửa đường dẫn, Depends và đồ thị; golden đặt ở `literaw-testkit` như `curve_golden.rs`.

## 3. Hoãn

- v1.x: texture light leak trong `assets` (DEC-093: leak sinh thủ tục); LUT Hald trong preset (T-P08-11 chưa xong, v1 chỉ `.cube`); lưu tham số lớp retouch dạng mẫu (Q5).
- v2: khóa tin cậy do người dùng thêm, marketplace.

## 4. Rủi ro còn lại

1. **Gộp History 3 s:** `COALESCE_WINDOW` là 800 ms và `ParamChange`/`ParamChangeLite` chưa có `label_params`. Cần CHG cộng thêm P02/P13 (T-L01-01 soạn), phải duyệt trước T-L01-05.
2. **`color_stack`** cũng làm yếu chỉnh HSL tay của người dùng trên vùng da. Hiệu lực ảnh chờ T-P08-16.
3. **Khóa ký pack** chưa có; tới khi chủ dự án cấp, mọi pack hiện "không rõ nguồn".
4. **SPEC-L04 (Draft)** mô tả `pack.json` và `provenance` khác hợp đồng L01 (`name_key`, `signature`, `refs`, `date`); phải sửa theo L01 khi duyệt L04.
5. **Hiệu năng chưa đo:** hover ≤ 150 ms, P(t) ≤ 0,5 ms, tìm kiếm ≤ 100 ms là mục tiêu.
6. **Đợt sync tài liệu:** 06_DATA_MODEL §3 (công thức Amount "từ neutral"), 05_API_CONTRACTS §8, `specs/README.md`, `06_CONSISTENCY_DECISIONS.md`; `refs.depends` của `spec.md` còn thiếu `SPEC-P10` (`fit_crop`) và `SPEC-U02` (khung protocol `literaw://`), Depends trong `tasks.md` đã có đủ (`T-P10-09`, `T-U02-07`).
