# SPEC-L05 — Nguồn độ sâu (DRAFT)

`D(x)` ∈ [0, 1], 0 = gần, 1 = xa, độ sâu **tương đối** (không đơn vị mét). Lưu trong bộ nhớ/`AiResultCache` ở analysis space khung O (cạnh dài ≤ 2048), không ghi sidecar (REQ-L05-20).

## 1. Nguồn `layers` (mặc định, không model mới)
| Thành phần | Nguồn | Ghi chú |
|---|---|---|
| α_s (chủ thể) | M05 `subject` (hoặc `person` khi ảnh có người) | license theo M05 (MediaPipe Selfie Segmenter / gợi ý cổ điển); hạ cấp theo REQ-M05-09 |
| g (nền gần–xa) | gradient `linear` M01 tham chiếu bởi `gradient_mask_id` | không có ⇒ g = 1 (nền phẳng xa) |
| `bg_near_depth` | tham số `bg_near` /100 | độ sâu tại đầu "gần" của gradient |
| nét "giữ nét" | `focus_strokes` (`lrs1`, DEC-062) | đặt D → D_f với trọng số α nét |
| nét "làm mờ" | `blur_strokes` (`lrs1`) | đặt D → 1 với trọng số α nét |

Công thức: `D_bg = bg_near_depth + (1 − bg_near_depth)·g`; `D0 = (1 − α_s)·D_bg`; `D1 = mix(D0, D_f, α_focus)`; `D = mix(D1, 1, α_blur)` (nét sau ghi đè nét trước theo thứ tự vẽ). Khi `focus_mode` = `subject`, D_f = 0 ⇒ chủ thể nét.

## 2. Điểm nét (`focus_mode` = `point`)
`D_f` = trung vị D trong cửa sổ vuông cạnh 0,01·cạnh dài quanh (`focus_x`, `focus_y`) (khung O chuẩn hóa, DEC-061).

## 3. Nguồn `ai_depth` (Optional — chỉ sau LicenseGate)
- Điều kiện: model có entry trong `models/models.lock.json` với `task: "depth"`, cả 3 license code/weights/dataset, verdict GREEN hoặc YELLOW có `approval{by,on,ref}` của Legal (M02, DEC-001). **Hiện không có model nào đạt** — ứng viên duy nhất trong ma trận license là Depth Anything V2 **Small** (weights Apache-2.0, dataset **?** ⇒ YELLOW); Base/Large/Giant CC-BY-NC-4.0 ⇒ không bao giờ phân phối (DEC-121 (đề xuất)).
- Chạy qua `InferenceService` (fp32, DEC-052; VRAM DEC-035), cache theo (hash ảnh, model@version) (DEC-033).
- Chuẩn hóa: đầu ra model giả định là độ sâu nghịch đảo tương đối `z⁻¹` (gần = lớn) → lấy phân vị p2/p98 trên ảnh, `D = 1 − clamp((z⁻¹ − p2)/(p98 − p2), 0, 1)`. Quy ước đầu ra cụ thể ghi trong entry lock (`postprocess: "inv_depth_minmax_p2p98"`).
- Tinh biên: trên vùng α_s ∈ (0,02; 0,98) dùng `D = mix(D_ai, D_ai_subject_median, α_s)` để viền bám mask M05.
- Brush `focus_strokes`/`blur_strokes` áp sau như §1.

## 4. Hạ cấp & trạng thái
| Tình huống | Hành vi |
|---|---|
| `ai_depth` chọn nhưng model vắng/không qua gate/bị thu hồi | render bằng `layers`, giữ `depth_source` trong sidecar, thông báo `effects.lens_blur.info_ai_depth_unavailable` (REQ-L05-05) |
| mask `subject` đang chạy nền | pass-through + `info_preparing_depth`; export chờ job (REQ-L05-15) |
| không có chủ thể + không gradient + không nét | `amount` vô hiệu, `info_no_subject` (REQ-L05-16) |

## 5. Khóa cache bản đồ độ sâu
`blake3(source ‖ model@version? ‖ hash(mask subject) ‖ gradient params ‖ hash(strokes) ‖ bg_near ‖ analysis_ctx_hash)`; đổi `amount`, shape, highlight không làm tính lại D.
