# Nhóm chép / dán / đồng bộ — SPEC-U08 (DEC-105)

Status: Approved (CHG-0065). Nguồn phân lớp lá: `literaw_preset::rule_of(path)` (SPEC-L01 `amount-rules.md` §1–§2, đã merge). U08 dùng lại 8 nhóm preset và thêm 4 nhóm chỉ dành cho chép/đồng bộ, phân loại các lá lớp `never`. Giá trị dán là **tuyệt đối**. Nhóm `retouch` dùng hệ số cường độ riêng (CHG-0109). TC-UNIT-BAT-001 đi qua mọi lá của `params_schema()` và fail nếu một lá không thuộc đúng một nhóm hoặc danh sách "Không bao giờ chép".

| Nhóm (`CopyGroup`) | Path (`DevelopParams`) | Mặc định | Ghi chú |
|---|---|---|---|
| `tone` | `exposure.ev`, `tone.{highlights, shadows, whites, blacks, contrast}`, `curve.*`, `presence.{texture, clarity, dehaze}` | ✔ | như L01 |
| `color` | `profile.{id, intensity}`, `hsl.*`, `vibrance`, `saturation`, `grading.*`, `presence.skin_protect` | ✔ | như L01 |
| `look` | `look.{lut_id, amount, film_sim, skin_protect, skin_protect_scope}` | ✔ | LUT tham chiếu id, không sao chép tệp |
| `detail` | `sharpen.*`, `denoise.*` | ✔ | |
| `effects` | `effects.{grain, vignette, glow, halation}.*` | ✔ | seed grain không phải tham số: theo hash ảnh đích (DEC-093) |
| `wb` | `wb.{mode, temp_k, tint}` | ✔ | **khác preset** (L01 mặc định không chọn), Q-U08-01. `as_shot`/`auto` được chép là chế độ: ảnh đích dùng as-shot/auto WB của chính nó; `custom`/`picker` chép số |
| `optics` | `lens.{enable, ca, vignette, distortion}` | ✔ | `lens.profile_id` không chép: ảnh đích tự dò profile của nó |
| `crop_aspect` | `geometry.crop.aspect` | ✘ | như L01 (`geom::fit_crop`) |
| `crop` *(U08)* | `geometry.crop.{x, y, w, h, angle}`, `geometry.{rotate, flip_h}`, `geometry.perspective.*` | ✘ | chọn `crop` thì áp cả `crop_aspect`. Ảnh đích khác hướng (dọc/ngang) ⇒ bỏ nhóm này, báo `orientation_mismatch`, các nhóm khác vẫn áp |
| `masks` *(U08)* | `masks` | ✘ | xem "Quy tắc mask" |
| `retouch` *(U08)* | `skin_smooth` gắn mặt chính, `blemish`, `dark_circle`, `skin_even`, `skin_redness`, `skin_tone`, `eye_enhance`, `teeth_whiten` | ✘ | chỉ hiện khi T-U08-08 xong; xem "Quy tắc retouch và liquify" |
| `liquify` *(U08)* | `retouch.layers[]` có `type = liquify_face` | ✘ | chỉ hiện khi T-U08-18 xong; cần xác nhận (REQ-U08-08, REQ-R05-11) |

**Không bao giờ chép:** `heal.ops`, mask có cọ, mask gắn `face_ref`, lớp retouch vẽ tay (`dnb_manual`, `liquify_manual`) cùng `liquify_body` và `lip_color`, `demosaic.method`, `tone.method`, `exposure.hl_reconstruct`, `lens.profile_id`, `ai.*`, metadata (sao/cờ/nhãn — thao tác thư viện U02), snapshot, history.

`preset.group.retouch` của L01 là `retouch_recipe` (không nằm trong `DevelopParams`), nên **không** dùng lại cho `CopyGroup::Retouch`.

## Quy tắc mask
- Chép mask không có thành phần `brush` nào (kể cả trong `components[]`) và không có `face_ref`: tuyến tính, tròn, dải sáng, dải màu, AI `subject`/`sky`/`person`/`person_seg`. Mask khác bị loại lúc Chép; hộp thoại nêu số mask không chép được (`skippedMasks`).
- Mask AI chép `task`, `classes`, `model`, bỏ `maskset_hash`: khóa cache theo ảnh đích (REQ-P02-26) nên vùng chọn được tính lại trên ảnh đích.
- Ở ảnh đích, mask chép **thay** các mask thuộc loại chép được; mask có cọ hoặc `face_ref` của ảnh đích được **giữ nguyên**, đứng trước. Trùng `id` thì mask chép nhận `id` trống nhỏ nhất (tất định). Tổng > 32 (`MAX_MASKS`) ⇒ bỏ nhóm này, báo `too_many_masks`.

## Quy tắc retouch và liquify
- `retouch`: mỗi loại lớp lấy từ **mặt chính** của ảnh chủ (hộp lớn nhất), áp cho mọi mặt hợp lệ của ảnh đích, nhân hệ số `retouchScale`, rồi qua `limit(LimitSource::Sync)` theo ngữ cảnh ảnh đích. Chỉ thay lớp khi cùng mặt đích và cùng loại lớp được áp. Giữ nguyên lớp màu môi, lớp vẽ tay và lớp dùng mask riêng. Không có mặt hợp lệ thì báo `no_face` cho nhóm retouch. Khi không chạy được phân tích mặt thì báo `face_analysis_unavailable` cho nhóm này.
- `blemish` (CHG-0109): chỉ chuyển cường độ và cấu hình dò. R02 tạo điểm được tự chọn và nguồn vá trên từng ảnh đích trước khi gọi `limit(Sync)`; giữ quyết định tay của ảnh đích và ghi trong cùng giao dịch History. Luôn giữ tọa độ điểm và nguồn vá riêng cho mỗi ảnh. Khi chưa có đường dò tự động ở đích, giữ lớp blemish đích, áp các lớp còn lại và báo `blemish_unsupported` trong kết quả lô.
- `liquify`: `faceId` của M03 chỉ có nghĩa trong một ảnh, không cho biết hai ảnh có cùng một người. Ở v1 chỉ áp khi ảnh chủ có đúng một mặt mang `liquify_face` và ảnh đích có **đúng một** mặt hợp lệ. Ảnh đích không có mặt ⇒ `no_face`; từ hai mặt ⇒ `ambiguous_face`.

**Ghi nhớ lựa chọn:** `settings.batch.copy_groups_last` lưu tập nhóm gần nhất; "Dán" dùng bản chụp trong bộ nhớ (mất khi đóng app). Tự đồng bộ dùng tập nhóm gần nhất trừ `crop`, `crop_aspect`, `masks`, `retouch`, `liquify`.
