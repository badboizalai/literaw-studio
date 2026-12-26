# Quy tắc dò & phân loại khuyết điểm — SPEC-R02

| Mục | Nội dung |
|---|---|
| Mục đích | Tham số chính xác cho bộ dò heuristic, kind, freckle field, khớp precision/recall, giao thức gán nhãn |
| Trạng thái | Approved (CHG-0077). Hệ số là baseline `[ƯỚC LƯỢNG]`, hiệu chỉnh trên split 60 % trước khi đóng băng `impl_version` (spec Q9) |
| Dùng chung | Đơn vị `W_f`, dải P/T, `σ̂` (MAD), Oklab/CIELAB D50: SPEC-R01 `contracts/skin-common.md` |

## 1. Miền dò
`Ω_f = {face_skin ≥ 0,5} ∖ dilate(protect, 0,01·W_f) ∖ under_eye_l ∖ under_eye_r ∖ {hair ≥ 0,3}` (mask M04, mặt f theo `face_owner`). Reduced không có plane `hair`: bỏ vế đó. Ảnh dò là đầu vào N15 trước mọi lớp da, nên điểm đã áp vẫn được tìm lại. Tính ở mức pyramid có `W_f ∈ [512, 1024]` px (hoặc L0 nếu nhỏ hơn) — dò độc lập độ phân giải; tọa độ trả về chuẩn hóa theo khung O (M03/P10).

## 2. Ứng viên
- Kênh: `L` Oklab (tìm **cực tiểu** — tối), `a*` CIELAB D50 (tìm **cực đại** — đỏ). Hai kênh được lọc trên ảnh đã trừ `B2` (bỏ khối, R01) để ánh sáng không tạo ứng viên giả.
- Thang: σ_k = {0,003; 0,005; 0,008; 0,012; 0,018}·W_f; LoG chuẩn hóa `σ²·∇²G_σ`; cực trị 3×3×3; r = √2·σ_k.
- Tương phản: `Δ = mean(đĩa r) − mean(vành [1,5r; 2,5r])` (theo kênh); `σ̂_loc` = 1,4826·MAD(P + T) trong vành (theo L) hoặc MAD(a* − NG(a*)) (theo a*); `c = |Δ|/σ̂_loc`.
- Lọc: `c ≥ τ = 3,2 − 0,02·sens` · `0,004 ≤ r/W_f ≤ 0,03` · độ tròn `λ_min/λ_max ≥ 0,35` · `|đĩa ∩ Ω| ≥ 0,9·|đĩa|`. Gộp trùng (khoảng cách tâm < max(r_i, r_j)) giữ c lớn nhất; số ứng viên tối đa 400/mặt (theo c giảm dần).
- Vị trí ứng viên là tâm pixel cực trị ở mức dò, không nội suy dưới pixel. Kết quả LoG của GPU chỉ dùng để tìm cực trị; `c`, độ tròn, `kind` và `score` đo trên CPU để hai đường cho cùng danh sách.
- Thứ tự: `faceId` tăng dần, rồi `c` giảm dần, hòa thì y rồi x tăng dần. `id` = 12 ký tự hex đầu của blake3(faceId ‖ round(x·1e6) ‖ round(y·1e6) ‖ kind). ID ổn định với cùng đầu vào, không hứa ổn định khi đầu vào đổi.
- Dò lại khi đã có điểm lưu: ứng viên cùng mặt có tâm cách điểm lưu < max(r_i, r_j) được coi là chính điểm đó, dùng `id`, vị trí và lựa chọn đã lưu. Điểm lưu không khớp ứng viên nào vẫn giữ nguyên trong lớp.

## 3. Kind (đo trong đĩa so vành, CIELAB D50)
| Kind | Điều kiện | Hệ số score | Tự chọn được? |
|---|---|---|---|
| `acne` | Δa* ≥ +2,5 và ΔL* ≤ +1 | 1,0 | Có (level ≥ 1) |
| `dark_spot` | ΔL* ≤ −3, \|Δa*\| < 2,5, Δb* ≥ −1 | 0,9 | Có (level ≥ 2) |
| `mole` | ΔL* ≤ −8, độ tròn ≥ 0,7, gradient biên ≥ 2× trung vị, r ≥ 0,006·W_f | 0,0 (không tự chọn) | Không |
| `scar` | độ tròn < 0,5, hoặc ΔL* > +3 với năng lượng P đĩa/vành ∉ [0,6; 1,6] | 0,0 | Không |
| `freckle_field` | thuộc cụm §4 | 0,0 | Không (mặc định giữ) |
- Ưu tiên khi trùng điều kiện: `mole` > `scar` > `acne` > `dark_spot`.
- `score = sigmoid(1,5·(c − τ))·hệ số`; `selected = score ≥ 0,5 ∧ ¬keep_default ∧ kind ∈ tập level`.

## 4. Freckle field (tàn nhang, râu lún phún, lỗ chân lông to đều)
- Xét ứng viên tối r ≤ 0,008·W_f. Một điểm thuộc cụm nếu trong bán kính 0,05·W_f có > 8 ứng viên như vậy **và** độ lệch chuẩn (ΔL*, Δa*) của chúng < (2,0; 1,5).
- Cụm → tất cả điểm trong đó `kind = freckle_field`, `keep_default = keepFreckles` (mặc định true).
- Vùng nam giới có râu (dưới mũi, cằm, má dưới ở mặt nam — **không** suy luận giới tính): luật mật độ trên tự bao phủ; không có luật theo giới.

### 4.1 Nguồn patch và ghép
- Nguồn chọn theo REQ-R02-10 khi áp và lưu vào `spots[].src`; render, export và mở lại dùng nguồn đã lưu, không chọn lại. Đổi Develop không đổi nguồn.
- Mỗi vá tính từ đầu vào của lớp, không từ kết quả vá trước. Hai đĩa đích chồng nhau ghép theo thứ tự `id`, nên kết quả không phụ thuộc thứ tự bấm.

## 5. Khớp precision/recall
- Ground truth: tâm + bán kính + kind (gán bởi 2 người, bất đồng → người thứ ba).
- Khớp nếu khoảng cách tâm ≤ max(r_gt, 0,005·W_f); ghép tham lam theo score giảm dần, một-một.
- Recall/precision tính trên kind tự chọn được (`acne`, `dark_spot`); riêng "nốt ruồi bị tự chọn" = #mole_gt bị `selected` / #mole_gt.
- Báo cáo theo nhóm Monk (skin-common.md §7), theo ngữ cảnh ánh sáng (studio/ngoài trời/đèn vàng).

## 6. Nếp nhăn (lớp `wrinkle`) — hoãn sau v1
- Frangi trên B0 (Oklab L đã bỏ P) với σ_w ∈ {0,004; 0,007; 0,012}·W_f, chỉ rãnh **tối** (λ2 > 0), `β = 0,5`, `c = 0,5·max‖H‖` theo mặt; `W = max_σ V_σ`, nhân trọng số vùng.
- Vùng (từ landmark M03): trán (trên mày tới chân tóc ∩ face_skin) 1,0; đuôi mắt (vành ngoài khóe mắt bán kính 0,12·W_f) 1,0; dưới mắt (dải dưới `under_eye`) 0,8; rãnh mũi–má (dải từ cánh mũi tới khóe miệng, rộng 0,05·W_f) 0,5; còn lại 0,3.
- Áp: `R_w = NG_{0,02·W_f}(B0; s_f·(1 − W))`, `ΔL = r_w·W·max(0, R_w − B0)` — chỉ nâng rãnh tối về mức da xung quanh, không làm sáng hơn.

## 7. Quầng thâm (lớp `dark_circle`)
- Tham chiếu má cùng bên: trung vị (B1, a, b) trên patch má của `skin_sample_patches` (M03) — nếu patch bị che/low confidence → dùng bên kia; cả hai → không áp (lý do `no_reference`). Patch đủ tin cậy khi `face_skin` không `low_confidence` và ≥ 50 % diện tích patch có `face_skin ≥ 0,5` thuộc đúng mặt.
- `d_L = max(0, L_ref − B1)`; `ΔL = min(amt·0,8·d_L·α_ue; 0,10)` với `amt = amount/100`. Do `amt·0,8·α_ue < 1`, `B1 + ΔL ≤ L_ref` ở pixel có `B1 < L_ref`; pixel sáng hơn giữ nguyên.
- Màu: `(a, b)_low ← (a, b)_low + amt·0,6·α_ue·((a_ref, b_ref) − (a, b)_low)` với `(a,b)_low = NG_{0,016·W_f}`; phần cao tần của a, b giữ nguyên.

## 8. Giao thức gán nhãn (bộ giữ kín ≥ 100 ảnh)
- Ảnh có release (07_TEST_DATA), Monk 1–10 ghi bởi 2 người; công cụ tự host (CVAT/Label Studio — qua license gate); hướng dẫn gán kèm ảnh tổng hợp; không gán nhãn y khoa.
- Chia theo người, không theo ảnh: 60 % hiệu chỉnh tham số heuristic, 40 % kiểm thử giữ kín. Riêng phần giữ kín phải đạt ≥ 100 ảnh và ≥ 30 mặt có số đo hợp lệ mỗi nhóm Monk, tức tổng bộ ≥ 250 ảnh. Không dùng để huấn luyện ở v1.
