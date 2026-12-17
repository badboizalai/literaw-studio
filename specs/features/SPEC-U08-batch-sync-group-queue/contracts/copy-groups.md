# Nhóm chép / dán / đồng bộ — SPEC-U08 (DEC-105, đề xuất)

Nguồn phân lớp lá: bảng `amount-rules.md` của SPEC-L01 (mỗi lá `DevelopParams` thuộc đúng 1 nhóm preset). U08 dùng lại 9 nhóm preset và thêm 3 nhóm chỉ dành cho chép/đồng bộ. Giá trị dán là **tuyệt đối** (không nội suy Amount). Test T-U08-01 fail nếu một lá chưa thuộc nhóm nào hoặc thuộc 2 nhóm.

| Nhóm (`CopyGroup`) | Nội dung | Mặc định | Ghi chú |
|---|---|---|---|
| `tone` | exposure, contrast, highlights/shadows/whites/blacks, tone curve | ✔ | như L01 |
| `color` | vibrance/saturation, HSL 8 band, color grading | ✔ | như L01 |
| `look` | profile, LUT (`lut_id`), `look.*`, skin_protect | ✔ | LUT tham chiếu id, không sao chép tệp |
| `detail` | sharpen, NR | ✔ | |
| `effects` | grain, vignette, glow, halation, rays, leak | ✔ | seed grain giữ theo ảnh đích (DEC-093: seed từ hash ảnh) |
| `wb` | temperature, tint, chế độ WB | ✔ | **khác preset** (L01 mặc định không chọn): đồng bộ buổi chụp thường cần WB (guide 10) — Q-U08-01 |
| `optics` | lens profile bật/tắt, distortion/vignette/CA thủ công | ✔ | `lens.profile_id` không chép (lớp `never`): ảnh đích tự dò profile của nó |
| `crop_aspect` | tỉ lệ crop | ✘ | như L01 |
| `crop` *(mới)* | `geometry.crop.{x,y,w,h,angle}`, `rotate`, `flip_*`, `perspective` | ✘ | toạ độ chuẩn hoá; ảnh khác hướng (dọc/ngang) → bỏ qua + báo `orientation_mismatch` |
| `masks` *(mới)* | mask tuyến tính, tròn, range, mask AI (subject/sky/person/bộ phận mặt) kèm điều chỉnh cục bộ | ✘ | mask AI được **tính lại** trên ảnh đích (M01/M05); mask cọ **không** chép ở 1.0 |
| `retouch` *(mới)* | tham số retouch không theo pixel: mịn da, khuyết điểm tự động, tông da, mắt/răng/môi (R01–R04 recipe) | ✘ | áp cho mọi mặt hợp lệ của ảnh đích; qua `GuardrailEngine::limit(source='sync')` |
| `liquify` *(mới)* | lớp `liquify_face` (9 slider mặt) | ✘ | cần xác nhận (REQ-U08-08, REQ-R05-11); gắn theo ghép `faceId`; `liquify_manual` (cọ) không chép |

**Không bao giờ chép:** `heal.ops[]` (heal/clone/remove theo pixel), mask cọ, `liquify_manual`, `demosaic.method`, `lens.profile_id`, metadata (sao/cờ/nhãn — dùng thao tác thư viện U02), snapshot, history.

**Ghi nhớ lựa chọn:** `settings.batch.copy_groups_last` lưu tập nhóm gần nhất; "Dán" dùng bản chụp trong bộ nhớ (mất khi đóng app). Tự đồng bộ dùng tập nhóm gần nhất trừ `crop`, `masks`, `liquify`.
