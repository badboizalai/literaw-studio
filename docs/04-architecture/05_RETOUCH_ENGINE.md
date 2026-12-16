# 05 — Retouch Engine

> **DEC-004 (2026-12-16):** BiSeNet/CelebAMask-HQ không được phân phối (dataset phi thương mại). Bản 1.0 dùng MediaPipe Selfie Multiclass (da/tóc) + polygon từ Face Landmarker (mắt/mày/môi/miệng) + guided filter. Mọi nhắc tới class BiSeNet bên dưới hiểu là class tương ứng của Track A. Xem `14-spec-driven/06_CONSISTENCY_DECISIONS.md`.


- **Mục đích:** Đặc tả thuật toán retouch chân dung (da, mắt, răng, liquify, thân) và guardrail chống "nhựa hóa" / biến dạng quá đà.
- **Phạm vi:** `literaw-retouch` (+ `literaw-ai`, `literaw-gpu`), node N15.
- **Chủ sở hữu:** AI/Retouch Engineer
- **Trạng thái:** Draft
- **Liên kết:** [04_AI_SUBSYSTEM](04_AI_SUBSYSTEM.md), [03_COLOR_SCIENCE](03_COLOR_SCIENCE.md), research `06-research/02_PHOTOSHOP_RETOUCH_WORKFLOW.md`, `03_CHINESE_TOOLS.md`

## 1. Kiến trúc & thứ tự ưu tiên
```mermaid
flowchart LR
  IMG["Ảnh (N14 output)"] --> FD["Face detect + landmarks (478)"]
  FD --> FP["Face parsing masks\nskin, eyes, brows, lips, teeth*, hair, neck"]
  FP --> L1["1. Blemish heal (spot)"]
  L1 --> L2["2. Tone evening (da đều màu, quầng thâm, đỏ)"]
  L2 --> L3["3. Skin smoothing / D&B / Freq-sep"]
  L3 --> L4["4. Eyes & teeth"]
  L4 --> L5["5. Liquify (mesh warp)"]
  L5 --> L6["6. Body reshape"]
  L6 --> OUT["N16 Effects"]
```
Retouch là **danh sách layer có thứ tự** trong sidecar (`retouch.layers[]`), mỗi layer: `type`, `params`, `mask` (AI-ref | brush | none), `opacity 0–100`, `enabled`. Mặc định thứ tự cố định theo hình trên (liquify luôn cuối để mask còn khớp pixel); layer tùy chỉnh (heal/clone, brush smooth) chèn theo thứ tự người dùng.
*Teeth: dùng landmark môi trong + vùng sáng–thấp-chroma trong khoang miệng (BiSeNet class `mouth` trừ `u_lip/l_lip`).

## 2. Làm mịn da
### 2.1 Thuật toán A — High-pass / Surface blur giữ kết cấu (mặc định "Tự nhiên")
```
base  = guided_filter(L, guide=L, r = 0.004·long_edge (≥4px), ε = e(strength))   # Y/L của Oklab
detail= L − base
detail' = detail · k_tex              # k_tex = 1 − smooth·0.7  (giữ ≥ 30% kết cấu)
L'    = base + detail'
L_out = lerp(L, L', mask_skin · opacity)
```
- Chạy **chỉ trên L**; a,b giữ nguyên (blur nhẹ chroma σ≈1.2% chỉ khi bật "đều màu").
- `ε` thích ứng theo ISO/độ nhiễu và kích thước mặt (face bbox) → cùng tham số cho kết quả tương đương mọi độ phân giải (tham số tính theo **tỉ lệ so với chiều rộng mặt**, không theo pixel).
- **Edge-protect:** mask da trừ viền mắt/mày/môi/tóc/lỗ mũi (erode 3–5 px · scale + feather) để không mờ lông mi, môi.
### 2.2 Thuật toán B — Frequency Separation (chế độ "Chuyên nghiệp")
- Tách `low = gaussian(σ = 0.012·face_w)`, `high = img − low` (linear 16f hoặc Lab).
- **Low:** làm sạch màu/ánh sáng: bilateral/guided mạnh + "đều màu" (kéo a,b về trung vị cục bộ theo mask da, giới hạn ±ΔE 4).
- **High:** giữ nguyên, có thể **giảm cục bộ** ở vùng mụn (sau heal) bằng patch từ vùng da sạch gần nhất.
- Hợp lại `out = low' + high'`. Cho phép người dùng vẽ brush lên layer low/high.
### 2.3 Thuật toán C — Neutral-gray Dodge & Burn tự động (中性灰)
Mô phỏng kỹ thuật PS (lớp xám 50% Soft Light + 2 lớp quan sát):
1. Tính **bản đồ khuyết điểm tông** `D = L_skin − smooth_L` trong đó `smooth_L = gaussian/bilateral(L, σ = 0.03·face_w)` trên mask da.
2. Xác định vùng lõm/lồi bất thường: `D < −τ` (tối cục bộ: quầng, lõm mụn) → **dodge**; `D > +τ` (sáng bất thường) → **burn**; `τ = 0.8·σ_D` (σ_D = độ lệch chuẩn D trong mask da).
3. Lớp D&B `G = clamp(−D·g, −0.12, +0.12)` (đơn vị L_Oklab), làm mượt σ=0.01·face_w, áp qua **Soft Light** tương đương: `L' = L + G·(1 − |2L−1|)` (hiệu ứng giảm ở vùng cháy/đen).
4. Tham số: `strength 0–100` (g), `scale: fine|medium|coarse` (σ), `preserve_contour 0–100` (giữ khối mặt: bỏ qua thay đổi có tần số thấp hơn `0.08·face_w`).
5. Chế độ "Khối mặt" (tạo khối): thêm D&B có hướng từ landmark (sống mũi, gò má, xương hàm) theo mô hình ánh sáng Rembrandt/butterfly đơn giản; tối đa ±6% L.
### 2.4 Chọn mức (UI 1-click → 3 level)
| Level | Thuật toán | smooth | tex_keep | D&B | Ghi chú |
|---|---|---|---|---|---|
| Nhẹ (Light) | A | 0.25 | 0.85 | – | Ảnh đường phố, creator |
| Vừa (Natural) | A + C | 0.45 | 0.65 | 0.3 | Mặc định chân dung |
| Studio (Viện ảnh) | B + C | 0.65 | 0.45 | 0.5 | Cưới/kỷ yếu: da mịn "kem" (奶油肌) nhưng còn lỗ chân lông mờ |
Preset theo khu vực: `cool_white`/`warm_white` (冷白皮/暖白皮) điều chỉnh a,b mục tiêu trong skin tone evening (hue shift ≤ 4°, C ±5%).

## 3. Phát hiện & xóa blemish
```mermaid
flowchart TD
  A["Skin mask (erode)"] --> B["Candidate: DoG blob (σ 1–6px·scale) trên L và kênh a*"]
  B --> C["Lọc: contrast cục bộ > 2.2σ_local, diện tích 4–600 px·s², độ tròn > 0.35"]
  C --> D["Loại trừ: nốt ruồi lớn (dark, đều, R>0.6 cm?) — người dùng bật 'giữ nốt ruồi'; lỗ chân lông đều; mắt/môi"]
  D --> E["Classifier nhỏ (int8) xác nhận (mụn/đốm/sẹo/vessel)"]
  E --> F["Hiển thị điểm đề xuất (UI chọn/bỏ)"]
  F --> G["Inpaint"]
```
- **Inpaint 2 tầng:** (1) blemish nhỏ (≤ 40px·s): **patch-based** — chọn patch nguồn trong vòng 2–6× bán kính, minimize SSD Lab + gradient, **Poisson/seamless clone** để hòa màu; (2) lớn/phức tạp: LaMa ROI 512² (04), blend biên bằng mask feather.
- "Giữ kết cấu": sau heal, thêm lại **noise/grain** khớp thống kê da lân cận (σ_noise cục bộ) để tránh vùng "phẳng".
- Heal/Clone thủ công: brush dùng cùng engine, nguồn chọn tay (Alt-click) hoặc auto.

## 4. Mắt & răng
| Chức năng | Thuật toán | Tham số / giới hạn |
|---|---|---|
| Sáng mắt (亮眼) | Mask lòng trắng + mống mắt (landmark vòng mắt + parsing); lòng trắng: tăng L cục bộ + giảm sat vàng/đỏ (mạch máu) với mục tiêu L ≤ 0.92, không về trắng thuần; mống mắt: dodge nhẹ + clarity cục bộ (micro-contrast). Catchlight giữ nguyên | `amount 0–100`, cap ΔL ≤ +12 (Oklab·100) |
| Giảm mạch đỏ mắt | Giảm chroma a* ở vùng lòng trắng ≈ trung vị da | cap ΔC ≤ −40% |
| Trắng răng (美牙) | Mask răng: vùng trong khoang miệng, `L > p40`, hue vàng. Trong Okhsl: giảm sat vàng (×0.35), tăng L (≤ +8) | cap sao cho răng ≤ L 0.93 và không lệch xanh; vùng viền nướu loại erode |
| Quầng thâm | Mask vùng dưới mắt (landmark) − mi; tăng L + chỉnh hue về hue da lân cận | `amount`, cap ΔL ≤ +10 |
| Môi (tùy v2) | tăng sat/đổi hue trong mask môi | |

## 5. Face-aware Liquify (mesh warp)
### 5.1 Landmark → vector dịch chuyển
- 478 landmark MediaPipe; dùng nhóm **control points** (ví dụ: viền hàm 17 điểm, cằm, mũi cánh/đỉnh, khóe mắt, đuôi mày…). Mỗi tham số slider ánh xạ sang tập (point_i → displacement d_i) được định nghĩa bằng **mô hình hình học theo tỉ lệ khuôn mặt** (đơn vị = `face_w` = khoảng cách 2 gò má), vd.:
  - `face_slim` (瘦脸): dịch các điểm viền hàm vào phía trục giữa: `d = −s·0.04·face_w · w(jaw_i)` (w tăng dần từ tai xuống cằm); tỉ lệ ≤ 4% face_w tại mức 100.
  - `chin`: dịch cằm dọc theo trục mặt; ± 3% face_h.
  - `eye_enlarge` (大眼): scale xuyên tâm quanh tâm mắt hệ số `1 + s·0.12`, phạm vi bán kính 1.6× kích thước mắt, falloff Gaussian.
  - `nose_wing` (鼻翼): thu hẹp cánh mũi ≤ 6% chiều rộng mũi; `nose_bridge`: ± 4%.
  - `v_face`, `forehead`, `hairline` (v1.1), `mouth_corner`.
### 5.2 Biến dạng (warp)
- **Moving Least Squares (MLS) affine/similarity deformation (Schaefer 2006)** cho vài chục control point → tính **displacement field** trên lưới thưa 64×64 (hoặc theo bbox mặt), nội suy bicubic lên full-res. Chọn **similarity** (bảo toàn tỉ lệ cục bộ, ít méo) làm mặc định.
- Thay thế: **Thin-Plate Spline** cho ≤ 24 điểm cần mượt (viền hàm). Cả hai cho field `u(x,y)`; hiện thực GPU: compute shader lấy mẫu ảnh nguồn tại `(x,y) + u` (bilinear/Lanczos2).
- **Neo cố định (anchor):** thêm control point cố định trên biên bbox mở rộng + các vùng không được đụng (mắt không bị méo khi chỉnh hàm: weight anchor cao ở lòng đen). Tránh uốn cong nền: hàm suy giảm `falloff(r)` smoothstep ngoài bán kính 1.5·face_w.
- Nền/đường thẳng: tùy chọn "Bảo toàn đường thẳng" — phát hiện đường thẳng mạnh gần mặt (Hough) và tăng anchor dọc đường (v1.1).
- **Liquify tay:** brush Push/Pinch/Bloat/Twirl/Reconstruct tạo field cộng dồn (mesh 1/8 res, cộng vector), lưu dạng grid delta nén trong sidecar.
- Đa mặt: mỗi mặt một field riêng, ưu tiên mặt chính.
### 5.3 Chất lượng
Sau warp: re-sharpen nhẹ 0.2 để bù nội suy; kiểm biên không bị "răng cưa". Warp áp **trước** sharpen đầu ra (N19). Field lưu độc lập độ phân giải (toạ độ chuẩn hóa).

## 6. Body reshape (v1.1/v2)
- Nguồn landmark thân: **MediaPipe Pose** (33 điểm; Apache-2.0) hoặc RTMPose; có thể dùng parsing người (human parsing).
- Tham số: `waist (瘦腰)`, `legs_long (长腿)`, `thigh/calf` (chân to/nhỏ), `arm_slim`, `shoulder`, `head_body_ratio`.
- Thuật toán: MLS với anchor dày hơn quanh các **đường thẳng nền** và quần áo họa tiết; chân dài = scale dọc từ hông xuống mắt cá, giữ chân/bàn chân (anchor), **cap ±6%**. Giới hạn nhẹ tay: UI mặc định ≤ 50% range.

## 7. Guardrails (chống "quá tay")
| Metric | Định nghĩa | Ngưỡng cảnh báo | Hành động |
|---|---|---|---|
| **Texture Retention Score (TRS)** | `E_high(out)/E_high(in)` trong mask da, với `E_high = mean(|L − gaussian_σ=0.006·face_w|)` | < 0.45 → "Da quá mịn" (vàng); < 0.30 → đỏ | UI hiển thị biểu đồ nhỏ + nút "Khôi phục kết cấu 15%"; export bình thường nhưng có cảnh báo |
| **Plastic score** | kết hợp TRS thấp + giảm entropy cục bộ + chroma-variance thấp trong da | > 0.7 | Đề xuất giảm strength |
| **Liquify displacement %** | per-region: `max |u| / face_w` (viền hàm, mắt, mũi, cằm) | mức **mềm** 3%, **cứng** 6% (mắt 10% bán kính) | Slider "kéo chậm" (resistance) sau ngưỡng mềm; chặn cứng tại ngưỡng cứng, mở khóa trong "Chuyên gia" |
| Symmetry drift | thay đổi bất đối xứng mặt (L/R displacement diff) | > 2% face_w | cảnh báo |
| Skin ΔE | ΔE00 trung bình da trước/sau (đều màu) | > 6 | cảnh báo "Màu da thay đổi nhiều" |
| Eye white cap | L trắng mắt ≤ 0.92 | – | clamp |
| Identity guard | so sánh embedding mặt (nhẹ) trước/sau | cosine < 0.9 → cảnh báo "mất nét đặc trưng" | **chỉ cục bộ**, không lưu embedding, không nhận dạng danh tính; **optional/v1.1** |
- Tất cả metric tính trên L2 preview, hiển thị realtime trong panel "Mức độ chỉnh sửa" (3 thanh xanh–vàng–đỏ). Preset mặc định **không bao giờ** vượt ngưỡng mềm.
- Giao diện có nút giữ để xem **Trước/Sau** và "Mức độ" tổng (Amount 0–100 nhân mọi layer retouch).

## 8. Kiểm thử retouch
| Test | Mô tả |
|---|---|
| Unit | MLS với displacement 0 = identity; tính khả nghịch gần đúng (forward/back ≤ 0.3 px) |
| Golden | 20 ảnh da A/B (Fitzpatrick II–V), cố định seed; so ΔE00 & SSIM với chuẩn |
| Metric | TRS trên tập da: Light ≥ 0.75, Natural ≥ 0.55, Studio ≥ 0.40 |
| Visual QA | Review bởi retoucher (checklist 12 mục: mất lỗ chân lông, viền mắt, vòng sáng quanh mặt, méo nền, đồ trang sức) |
| Perf | Smoothing ≤ 40 ms @ L2; liquify field ≤ 8 ms; blemish detect ≤ 400 ms (dGPU) |
| Robust | mặt nghiêng 45°, đeo kính, tóc phủ mặt, đa mặt, ảnh trẻ em; không crash khi không có mặt (feature ẩn) |
