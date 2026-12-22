# Lớp canvas, overlay và phép đổi tọa độ — SPEC-U04

## 1. Thứ tự lớp (REQ-U04-17)
| # | Lớp | Nguồn | Bộ vẽ |
|---|---|---|---|
| 1 | image (after/before, chia đôi/cạnh nhau) | `FrameSource` (F02/P11) | WebGL2 texture RGBA8 sRGB, không chỉnh màu |
| 2 | clipping | tính từ lớp 1 | fragment shader |
| 3 | mask | `literaw://mask/...` R8 (M01) | WebGL2 texture R8 |
| 4 | tool | `CanvasTool.draw` | canvas 2D chồng lên |
| 5 | labels/divider | DOM | `Divider.svelte`, nhãn "Gốc"/"Đã chỉnh" |

## 2. Shader cảnh báo cháy/tối
- Highlight: `any(greaterThanEqual(c.rgb, vec3(1.0)))` (giá trị 8-bit = 255) → `mix(c, clipHighlight, 0.85)` nếu `mod(fx + fy, 8.0) < 3.0` (sọc chéo), ngược lại `c` tối 30 %.
- Shadow: `all(lessThanEqual(c.rgb, vec3(0.0)))` → `clipShadow` theo lưới chấm 4 px.
- Màu lấy từ token `--clip-highlight` (#FF3B30), `--clip-shadow` (#2F7BFF). Ngưỡng là định nghĩa chung với histogram U03 (DEC-099, Q-U04-06/Q-U03-08): khung hiển thị 8-bit, cháy sáng = ≥ 1 kênh = 255, mất tối = mọi kênh = 0.

## 3. Ghép mask
| Chế độ (M01) | Công thức |
|---|---|
| `red` | `out = mix(img, maskColor, 0.5·α)` (maskColor = `rgb(255,59,59)`) |
| `bw` | `out = vec3(α)` (xám = round(255·α)) |
| `color_on_bw` | `out = mix(vec3(luma(img)), img, α)` |
| `off` | không vẽ |
Ánh xạ: `uv_mask = (o_to_v)⁻¹ · uv_view` (ma trận 3×3 từ `geom_view_map`), sampler LINEAR, ngoài [0,1] → α = 0.

## 4. Đổi tọa độ
- CSS → V (pixel ảnh sau crop): `p = (css − t)/scale`; chuẩn hóa `u = p.x / imageW`.
- V → CSS: ngược lại. Test round-trip trên bảng điểm sinh bằng PRNG có seed (không thêm `fast-check` — chưa có trong `package.json`) ≤ 0,5 px ảnh ở DPR ∈ {1, 1.25, 1.5, 2}.
- Công cụ cần khung P (chưa crop): `CanvasToolHost` dùng `crop` từ `geom_view_map` để quy đổi.
