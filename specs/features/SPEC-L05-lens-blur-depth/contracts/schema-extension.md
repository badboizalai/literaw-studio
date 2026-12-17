# CHG đề xuất cho SPEC-P02 / SPEC-P13 — section `lens_blur.*` và node N15B (SPEC-L05)

Status: Draft — **đề xuất**, không sửa spec P02/P13 tại đây (tạo `specs/changes/CHG-nnnn-lens-blur-node` khi duyệt). Liên quan DEC-122 (đề xuất), DEC-124 (đề xuất), DEC-063 (mẫu ID node).

## 1. Trường mới (DevelopParams)
| Path | Kiểu | Khoảng | Mặc định (neutral) | `x-literaw.amount` | Lớp preset (L01) | Key i18n |
|---|---|---|---|---|---|---|
| `/lens_blur/amount` | f32 | 0..100 | 0 | lerp | yes | `effects.lens_blur.amount` |
| `/lens_blur/focus_mode` | enum | subject, point | subject | discrete | yes (chỉ `subject`) | `effects.lens_blur.focus_mode` |
| `/lens_blur/focus_x`, `/focus_y` | f32 | 0..1 | 0,5 | none | never | `effects.lens_blur.focus_point` |
| `/lens_blur/focal_range` | f32 | 0..100 | 10 | lerp | yes | `effects.lens_blur.focal_range` |
| `/lens_blur/depth_source` | enum | layers, ai_depth | layers | discrete | never | `effects.lens_blur.depth_source` |
| `/lens_blur/bg_near` | f32 | 0..100 | 50 | none | never | `effects.lens_blur.bg_gradient` |
| `/lens_blur/gradient_mask_id` | string? | id mask M01 | null | none | never | `effects.lens_blur.bg_gradient` |
| `/lens_blur/focus_strokes` | string? | `lrs1` base64url | null | none | never | `effects.lens_blur.focus_brush` |
| `/lens_blur/blur_strokes` | string? | `lrs1` base64url | null | none | never | `effects.lens_blur.blur_brush` |
| `/lens_blur/shape` | enum | circle, blades | circle | discrete | yes | `effects.lens_blur.shape` |
| `/lens_blur/blades` | u8 | 5..9 | 6 | discrete | yes | `effects.lens_blur.blades` |
| `/lens_blur/blade_rotation` | f32 | 0..360 | 0 | lerp_polar | yes | `effects.lens_blur.blade_rotation` |
| `/lens_blur/highlight_boost` | f32 | 0..100 | 0 | lerp | yes | `effects.lens_blur.highlight_boost` |
| `/lens_blur/highlight_threshold` | f32 | 0..100 | 70 | lerp | yes | `effects.lens_blur.highlight_threshold` |
| `/lens_blur/feather_px` | f32 | 0..8 | 2 | lerp | yes | `effects.lens_blur.feather` |

Nét brush dùng chung trần dung lượng DEC-062 (cảnh báo 1,5 MiB, trần 2 MiB/ảnh — tính gộp với M01).

## 2. Node
| Node | Tên | Path | Cache | Halo | Spec | Ghi chú |
|---|---|---|---|---|---|---|
| N15B | Lens blur | `lens_blur.*` | high | ⌈r_max⌉ + 2 + feather | L05 | sau N15, trước N16; input phụ: bản đồ độ sâu (A05/M05 + M01 + model tùy chọn) |

- Thứ tự topo: … → N14 → N15 → **N15B** → N16 → N17 → N18.
- Mẫu ID node: `^(N\d{2}[DNRB]?|A\d{2})$` (mở rộng DEC-063).
- Path → node: tiền tố `/lens_blur` → N15B; `amount` = 0 ⇒ node bị bỏ khỏi đồ thị (bit-identical).
- Dirty: đổi `/lens_blur/*` không làm dirty N00–N15 hay A0x; đổi mask M01 được `gradient_mask_id` tham chiếu → dirty khóa bản đồ độ sâu.

## 3. Sidecar (P13)
- Section `lens_blur` tùy chọn; vắng = mặc định. Phiên bản không hiểu section (1.0) → giữ nguyên khi ghi lại (unknown-preserve), không áp, báo cần phiên bản mới hơn.
- Không lưu bản đồ độ sâu, mask hay tensor (REQ-L05-20).

## 4. Preset (L01)
Chỉ các trường "yes" ở §1; trường gắn ảnh (điểm nét, gradient, nét, nguồn độ sâu) không bao giờ vào preset.
