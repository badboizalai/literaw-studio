# Toán màu mắt/răng/môi — SPEC-R04

| Mục | Nội dung |
|---|---|
| Mục đích | Định nghĩa duy nhất cho thống kê vùng, phép biến đổi Oklab, soft-clip, gamut mapping, **trần cứng** (đo Lab D50) và `FeatureMetrics` của R04 |
| Chủ sở hữu | SPEC-R04; dùng chung định nghĩa của `SPEC-R01/contracts/skin-common.md` (Oklab/CIELAB, `NG_σ`, `smoothstep`, MAD, giao thức Monk) |
| Trạng thái | Approved v0.2. Trần cứng §5 chỉ đổi qua CHG. |

## 1. Ký hiệu
- Oklab `(L, a, b)`, `C = √(a² + b²)`, `h = atan2(b, a)`; đo trong CIELAB D50: `L*, a*, b*, C*ab, h_ab`.
- Với màu trung tính ở nhánh căn bậc ba của CIELAB (`Y/Y_n > 216/24389`), `L* ≈ 116·L − 16` giải thích các hằng ứng viên Oklab: L* 92 ↔ L = 0,931; ΔL* 12 ↔ ΔL = 0,103; ΔL* 10 ↔ 0,086; ΔL* 8 ↔ 0,069. Kiểm trần thực trong Lab D50 theo MT-1 của P04 (`literaw_color::measure::Mt0::mt1`) sau trộn và gamut map (DEC-073, CHG-0090).
- `SC(x; k, c) = x` nếu x ≤ k; ngược lại `k + (c − k)·tanh((x − k)/(c − k))` — soft-clip liên tục C¹, luôn < c.
- `IOD` = khoảng cách tâm hai mống mắt của mặt (px ở mức render ℓ, `IOD(ℓ) = IOD(L0)/2^ℓ`).
- Thống kê vùng X trên mask α (pixel α ≥ 0,5): `x̃ = median`, `σ̂_x = 1,4826·MAD`, `p_k` = phân vị k (histogram 4096 bin, tất định).

## 2. Thống kê (tính một lần — DEC-045)
- ROI mắt = bbox(`eye_l` ∪ `eye_r`) giãn 0,3·IOD; ROI miệng = bbox(viền `lips_outer` từ polygon M03 với `lip_upper`/`lip_lower`) giãn 0,2·IOD; resample về cạnh dài ≤ 512 px.
- Lưu cache: `{L̃, ã, b̃, C̃, σ̂_a, σ̂_d, p97_L}` cho lòng trắng, mống mắt, răng, môi; plane V (độ "đường" mạch) f16; khóa = (khóa A04 mask, `face_id`, khóa ảnh đầu vào ngay trước R04 ở mức chuẩn dùng chung cho phiên, `impl_version`) — không gồm tham số slider.

## 3. Phép biến đổi
### 3.1 Lòng trắng (`brighten` b, s = b/100) — REQ-R04-03
1. Catchlight hoặc phản chiếu kính từ ngưỡng p97 mắt giữ nguyên bit ở toàn lớp mắt. Với vùng có p97 bằng mức nền phẳng, chỉ bảo vệ pixel cao hơn p97. Mặt nạ bảo vệ và trọng số catchlight dùng thống kê đầu vào gốc của ROI.
2. `L1 = L·2^(0,2·s)` (≈ +0,6 EV: L Oklab ∝ Y^(1/3)).
3. `L2 = max(L, min(SC(L1; 0,900; 0,931), L + 0,103·s))` với s > 0. Slider 0 bỏ qua toàn phép.
4. `C_fl = max(0,006; 0,35·C̃)`; nếu C > C_fl: `C2 = C_fl + (C − C_fl)·(1 − 0,5·s)`; h giữ nguyên.
5. Trộn ứng viên với đầu vào bằng `w = α_sclera × opacity` trên pixel chưa được bảo vệ. Nếu C ≤ C_fl thì C2 = C.
- Vì sao không tham chiếu da: lòng trắng ở người da sẫm thường sáng hơn da nhiều; trần theo da sẽ vô hiệu tính năng với Monk 8–10 (bất công). Trần chỉ theo chính lòng trắng + tuyệt đối.
### 3.2 Mống mắt (cùng s) — REQ-R04-04
1. ρ = khoảng cách tới tâm mống mắt / bán kính (`iris_*` của M03); `w = α_iris·smoothstep(0,30; 0,45; ρ)` trên pixel không được bảo vệ. Đĩa đồng tử ρ ≤ 0,30 giữ nguyên bit trong cả lớp mắt.
2. `L2 = max(L, min(SC(L·2^(0,12·s·λ); 0,85; 0,931), L + 0,069·s))`; a, b Oklab giữ nguyên. Nếu ứng viên ra ngoài gamut, giảm ΔL theo §5 để giữ a, b.
3. λ ∈ [0, 1]. LUT histogram 101 giá trị (chia đôi 10 bước) đề xuất λ. Kiểm tra lớp hoàn chỉnh theo §5 với `contrast_out ≥ contrast_in − 0,15·max(0, contrast_in)`, contrast là chênh trung vị L* lòng trắng–mống mắt.
### 3.3 Khử mạch đỏ (`vessel` v) — REQ-R04-05
- `V` = max qua σ ∈ {0,012; 0,025}·IOD của độ "đường" Frangi trên kênh a (trị riêng Hessian sắp theo |λ1| ≤ |λ2|, đường sáng trên a có λ2 < 0; `V = exp(−R_B²/2β²)·(1 − exp(−S²/2c²))`, β = 0,5, c = 0,5·max S), chuẩn hóa [0,1] theo p99 của ROI (p99 = 0 thì V = 0). Nếu Frangi trượt ngân sách, đánh giá đường V = 1 theo plan §6 trước khi chọn đường phát hành dùng chung preview/export.
- `w_v = α_sclera·smoothstep(1,0; 2,5; (a − ã)/σ̂_a)·(0,4 + 0,6·V)`.
- `a' = a − 0,8·v'·w_v·(a − ã)`, `b' = b − 0,8·v'·w_v·(b − b̃)`, `L' = L + 0,6·v'·w_v·max(0, L̄_loc − L)`, `L̄_loc = NG_{0,05·IOD}(L; α_sclera)`.
- Trên pixel lòng trắng được bảo vệ, Δ = 0; σ̂_a = 0 thì dùng sàn dương của histogram. Hệ số 0,8 ⇒ ≥ 20 % độ đỏ dư Oklab còn lại ("để lại chút" — catalog §11).
### 3.4 Làm nét mắt (`detail` d) — REQ-R04-06
- Dải: `eye_l/r` trừ pixel bảo vệ, giãn bất đối xứng (0,15·IOD lên trên, 0,05·IOD hướng khác), feather 0,03·IOD.
- `L1 = L + 0,8·(d/100)·(L − G_{0,008·IOD}(L))`; kẹp `[min₅ₓ₅(L) − 0,005; max₅ₓ₅(L) + 0,005]`; a, b không đổi. Đặt trọng số về 0 trên pixel được bảo vệ sau khi giãn.
- Tiêu chí đo mức tăng năng lượng (CHG-0094): tổng bình phương Laplacian 4 lân cận của `L` trên vùng mi (`sau/trước − 1`, ở `detail = 100`, `IOD 80–800 px`) đạt ≥ +40 % với mi phân giải rõ (`mi ≥ 2 px`, độ mờ quang học `σ ≤ 0,5 px`) và ≥ +10 % với mi mảnh hơn hoặc mờ hơn (`mi 1 px` hoặc `0,5 < σ ≤ 1 px`); bỏ cận trên 80 %, halo chặn bởi overshoot ≤ 0,005 L và ngoài dải mắt không đổi; `TC-GOLD-EYE-001` kiểm tra trực quan chống làm nét quá tay ở `IOD 400–800 px`.
### 3.5 Răng (`amount` t, s = t/100) — REQ-R04-08
- Bỏ qua nếu `mouth_inner` thiếu/rỗng, `area(teeth) < 0,05·area(mouth_inner)` hoặc `low_confidence` (REQ-M04-11).
- `w_t = α_teeth_eroded·(1 − smoothstep(ã + 2σ̂_a; ã + 4σ̂_a; a))`, erode 0,01·IOD.
- `L2 = max(L, min(SC(L·2^(0,17·s); 0,88; 0,931), L + 0,086·s))` với s > 0. Slider 0 bỏ qua toàn phép.
- `b_fl = max(0,006; 0,35·b̃)`; nếu `b̃ > 0,006` và b > b_fl: `b2 = b_fl + (b − b_fl)·(1 − 0,6·s)`; nếu a > 0: `a2 = a·(1 − 0,3·s)`.
- Nhân (phơi sáng) giữ bóng đổ tự nhiên ở khóe miệng (răng trong tối vẫn tối hơn).
### 3.6 Môi (`saturation` σ, `hue` η, `gloss` g) — REQ-R04-10
- `w_lip = α_lip·[pixel ∈ lips_outer ⊕ 0,01·IOD]`.
- `C2 = C·(1 + 0,4·σ/100)`, `h2 = h + 20°·η/100`; `H = smoothstep(0; 2σ̂_d; L − NG_{0,1·IOD}(L; α_lip))`; `L2 = L + 0,08·(g/100)·H·(1 − L)`; `C3 = C2·(1 − 0,5·(g/100)·H)`.
### 3.7 Gamut — REQ-R04-11
- Sau mỗi lớp: nếu `oklab_to_rgb(L', a', b')` có kênh < 0 (working Rec.2020 tuyến tính) → tìm nhị phân 12 bước hệ số k ∈ [0,1] trên chroma (L', h' cố định) cho tới khi mọi kênh ≥ 0. Kênh > 1 hợp lệ trong working scene-referred. Pixel không đổi bỏ qua cả gamut map; ứng viên mống mắt giữ a, b, và ứng viên đã giảm chroma còn vi phạm điều kiện đều giảm Δ theo §5 (Constitution 4.3).

## 4. Thứ tự & kết hợp
`eye_enhance` (lòng trắng → mống mắt → mạch → detail; mạch tính trên đầu vào lớp, cộng Δ) → `teeth_whiten` → `lip_color`; tất cả sau `skin_tone`, trước R05 (DEC-074). `opacity / 100` nhân vào w; mọi thành phần của một lớp có slider 0 bỏ qua riêng. Identity: pixel có `w·|Δ| = 0` giữ bit gốc.

## 5. Bảng trần cứng
Đo CIELAB D50 trên pixel α ≥ 0,5 sau khi trộn theo mask, opacity và gamut map. Đầu vào đã vi phạm thì đầu ra không được làm tăng độ vi phạm; giữ nguyên pixel bảo vệ và vùng ngoài mask. Ví dụ vùng có P95 L* 94 ở đầu vào không được vượt 94. Đo trên cùng tập pixel trước/sau.
Các công thức §3 tạo ứng viên. Nếu ứng viên vi phạm bảng, giảm Δ của lớp về phía đầu vào và kiểm lại kết quả, chọn identity khi không có bước hợp lệ. Kiểm contrast và các số đo vùng trên ROI chung trước khi phân tile. Preview và export dùng cùng quy tắc; TC-GOLD-FEAT-001 kiểm cả vùng qua biên tile và các ảnh đầu vào đã vượt trần.
| Vùng | Chỉ số | Trần | Cơ chế bảo đảm | Nguồn |
|---|---|---|---|---|
| Lòng trắng | L*₉₅ sau | ≤ 92 | SC c = 0,931 + kiểm L* đầu ra | 05_RETOUCH §7 "eye white cap" |
| Lòng trắng | ΔL* trung bình | ≤ +12 | min(…, L + 0,103·s) | 05_RETOUCH §4 |
| Lòng trắng | C*ab trung bình sau | ≥ max(2; 0,35·C*ab trước) | sàn C_fl + kiểm Lab | chống "trắng xám/zombie" |
| Lòng trắng | Độ đỏ dư còn lại | ≥ 20 % | hệ số 0,8 | catalog §11 |
| Mống mắt | ΔL* trung bình | ≤ +8 | SC + λ + kiểm Lab | chống "mắt đèn pin" |
| Mống mắt (brighten riêng) | Δa, Δb Oklab | ≤ 1e-6 | chỉ sửa L | Concept §4.1 trục D |
| Mống mắt | tương phản sclera–iris | ≥ trước − 0,15 × max(0, trước) | λ + kiểm lớp hoàn chỉnh | chống "mắt đèn pin" |
| Răng | L*₉₅ sau | ≤ 92 | SC c = 0,931 + kiểm L* đầu ra | BR-013 |
| Răng | ΔL* trung bình | ≤ +10 | min(…, L + 0,086·s) | 05_RETOUCH §4 (≤ +8 Oklab·100) |
| Răng | b* trung bình sau | ≥ max(3; 0,35·b* trước) khi b* trước > 3 | sàn b_fl + kiểm Lab | catalog "giữ chút ngà", chống "răng xanh" |
| Răng | h_ab trung bình | ∈ [60°; 105°] khi C*ab ≥ 3 | kiểm hue Lab đầu ra | red-flag 04_GOLDEN |
| Môi | rò ngoài viền | ≤ 1 % diện tích môi | `lips_outer ⊕ 0,01·IOD` | FR-101 |
| Môi | chroma / hue | ×[0,6; 1,4] / ±20° | miền slider | FR-101 |

## 6. `FeatureMetrics` (mỗi mặt, cho R06) — REQ-R04-14
| Trường | Định nghĩa | Dùng bởi |
|---|---|---|
| `sclera_l_star` [trước, sau] | trung bình L* lòng trắng | R06 G-12 (vàng khi L* trung bình sau > 90) |
| `sclera_dl_star`, `sclera_c_ratio` | ΔL* trung bình; C*ab sau/trước | báo cáo |
| `redness_reduction` | 1 − (độ đỏ dư Oklab sau / trước) trên `w_v > 0,5` | báo cáo, bias |
| `iris_dl_star`, `iris_contrast_ratio` | ΔL* mống mắt; tương phản sau/trước nếu trước > 0 | G-12 |
| `teeth_l_star` [trước, sau], `teeth_l95` | L* trung bình; L*₉₅ sau (trần 92) | G-12 dùng trung bình sau > 90 (FR-100) |
| `teeth_b_star` [trước, sau], `yellow_reduction` | b*; 1 − b*sau/b*trước | báo cáo, bias |
| `teeth_vs_sclera_dl` | L*răng − L*lòng trắng (sau), None nếu thiếu một vùng | báo cáo tham khảo |
| `lip_dh`, `lip_c_ratio` | Δh_ab, C*ab sau/trước | báo cáo |
| `cap_hits` | `sclera_l_max`, `sclera_c_floor`, `iris_contrast`, `teeth_l_max`, `teeth_b_floor`, `gamut` khi cơ chế kích hoạt trên > 5 % pixel vùng | kiểm chứng, R06 |
- Số đo vùng vắng hoặc tỉ lệ không xác định dùng null. Tính ở crop mặt thang chuẩn (W_f = 384 px như TRS), debounce 150 ms, độc lập zoom.

## 7. IPC và sidecar
- Mở rộng các lệnh của R01 theo F04, sinh binding bằng gen-contracts. R01 sở hữu đăng ký command; R04 thêm kiểu lớp và trường cho các lệnh này. M03 đã cung cấp `require_faces`; lệnh retouch R01 là phụ thuộc triển khai T-R01-10.
- `ret_layer_upsert` nhận `layer.type` là `eye_enhance`, `teeth_whiten` hoặc `lip_color`. `layer.faceRef` bắt buộc trên wire, dùng id M03 hiện tại 16 chữ số hex và `bboxNorm` chuẩn hóa. Ghi `face_ref` cùng cấp với `type` và `params`, theo `FaceRef` P13. Lớp R04 phân giải mask từ A04 theo mặt, lưu tham số và tham chiếu mặt. Layer id mới theo P02. Lớp cũ không ghép được mặt hoặc không có mask thì giữ dữ liệu và trả identity.
- `ret_apply_auto` dùng `level:"light"/"natural"/"studio"`, `faceIds?`, `contextId?` theo R01. Thay lớp tự động theo cặp type/mặt, giữ lớp tay, dùng `GuardrailEngine::limit` với nguồn `auto` và ghi chung một patch/History với các lớp R01…R03. Mức 0 dùng `ret_layer_delete` với id lớp tự động được chọn. Không tạo lớp môi từ lệnh tự động.
- Kết quả apply/upsert giữ phong bì R01, có thể thêm `featureNotices?: [{faceId, type, reason}]` cho `teeth_not_visible`, `ai_low_confidence`, `face_profile`, `face_too_small`. `skipped` của R01 giữ ngữ nghĩa cả mặt. Cấp None hoặc plane thiếu sau phân tích dùng `ai_low_confidence` khi không có lý do cụ thể hơn. Thông báo R04 là info theo lớp; IPC giữ mã lỗi và sự kiện hiện có. Khi mọi lớp đều bị bỏ qua, giữ nguyên phiên bản và History.
- `ret_get_metrics` giữ `trs` và `faces`, thêm `features: FeatureMetrics[]` của đúng phiên bản. Trả mảng rỗng trong lúc tính. Tên trường thống kê trên wire là camelCase (`faceId`, `teethLStar`, `scleraLStar`, `irisContrastRatio`, `teethVsScleraDl`). Các enum `CapHit`/`FeatureSkip` serialize snake_case. R06 đọc kiểu Rust trực tiếp.
- Dùng `E_INVALID_ARG` với JSON Pointer (ví dụ `/layer/params/brighten` hoặc `/layer/faceRef`) cho sai kiểu/biên hoặc mặt không hợp lệ khi upsert. Dùng `E_NOT_FOUND`, `E_INVALID_STATE`, `E_NO_FACE`, `E_MODEL_REQUIRED` theo `require_faces` và R01. Các mã dùng key `common.error.*` đã có (DEC-011/154). Lỗi không đổi tham số, History hay phiên bản.

## 8. Dữ liệu tổng hợp (tất định từ seed, không ảnh người)
- **SYN-EYE**: hai elip mắt; lòng trắng L* {60, 75, 88}, C*ab {4, 8, 12}, nhiễu hồng nhẹ; mạch đỏ = đường cong Bézier rộng 0,01·IOD, Δa* = 8; mống mắt nâu/xanh/rất tối; catchlight đĩa L* 98; mask golden.
- **SYN-TEETH**: khoang miệng, 6–8 "răng" bo tròn L* {70, 80, 88}, b* {8, 15, 25} + một bộ b* = −1; lợi a* cao; mask golden.
- **SYN-LIP**: hai polygon môi, màu đỏ/hồng/nâu, highlight dải ngang.
- Thư mục `crates/literaw-testkit/tests/fixtures/syn_features/`.
