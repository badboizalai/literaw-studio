# Hợp đồng — Bảng luật rào chắn thẩm mỹ (SPEC-R06)

> Chuẩn cho `GuardrailEngine`. Context Profile do L04 cung cấp và R06 phân giải theo `context-defaults.md`; chỉ dữ liệu hệ thống ghi đè được các ngưỡng đánh dấu ⚙ trong v1. Số đo đầu vào theo `SPEC-R01/contracts/skin-common.md` §5, `SPEC-R04/contracts/feature-color-math.md` §6, `SPEC-R05/contracts/liquify-models.md` §4. Tất cả phần trăm là đơn vị % (0–100), góc là độ.

## 1. Ký hiệu
- `ctx` = `ResolvedContext`; `ctx.level`, `ctx.smoothing`, `ctx.face`, `ctx.eye`, `ctx.max_dL`, `ctx.grain`, `ctx.rules` (bật/tắt), `ctx.id` (`none` nếu không chọn). Ký hiệu rút gọn ánh xạ vào `ResolvedContext` trong `guardrail_types.rs`. Mã luật trên dây và trong dữ liệu là `G01`…`G13`; suffix i18n tương ứng là `g01`…`g13`.
- TRS_min(L) = [1,00; 0,75; 0,55; 0,40][L], L ∈ 0..3 (DEC-071; L_ref ≥ 1 nên G-01 dùng 0,675 / 0,495 / 0,36). L_ref = max(1, ctx.level) nếu `ctx.id ≠ none`, ngược lại max(1, `level_effective`).
- `eye_max` = max(|eye_pct.L|, |eye_pct.R|).
- `part_ratio(p)` = abs(số đo) / ngưỡng vàng (jaw 4, nose 5, mouth 5, face T_f). Với G-04, `{part}` là thành phần thỏa điều kiện có tỉ số cao nhất so với ngưỡng của mức phát ra (đồng hạng: jaw > nose > mouth > face). Dùng nguyên `disp_max_pct` từ R05 theo DEC-080, không quy đổi theo chiều rộng mặt.

## 2. Luật
| Luật | Phạm vi | Mức | Điều kiện bật (khi chưa bật) | Biên trễ (tắt khi) | Ghi chú |
|---|---|---|---|---|---|
| G-01 | mặt | yellow | (`trs_reliable` ∧ TRS < 0,9·TRS_min(L_ref)) ∨ `smoothing_pct` > T_s ⚙; T_s = min(70; 1,3·ctx.smoothing) nếu ctx.id ≠ none và ctx.smoothing > 0, ngược lại 70 | (TRS thiếu/không tin cậy hoặc TRS ≥ ngưỡng + 0,02) ∧ (smoothing thiếu hoặc ≤ T_s − 0,3) | bị G-02 thay thế |
| G-02 | mặt | red | `trs_reliable` ∧ TRS < 0,15 | TRS thiếu/không tin cậy hoặc ≥ 0,17 | |
| G-03 | mặt | yellow / red | yellow: eye_max > T_y = min(10; ctx.eye) ⚙ (ctx.eye = 0 ⇒ 0,5; `none` ⇒ 5); red: eye_max > 12 (DEC-083) | giảm 0,3 % | `{x}` = eye_max 1 chữ số |
| G-04 | mặt | yellow / red | red: abs(jaw_pct) > 8 ∨ abs(nose_width_pct) > 10 ∨ abs(mouth_pct) > 10 ∨ disp_max_pct > 6; yellow: disp_max_pct > T_f (ctx.face; 0 ⇒ 0,5; `none` ⇒ trần level 0/2/4/5) ∨ abs(jaw_pct) > 4 ∨ abs(nose_width_pct) > 5 ∨ abs(mouth_pct) > 5 | giảm 0,3 % | `{part}` |
| G-05 | mặt | yellow | `mean_dlab[0]` (Lab D50) > T_L = ctx.max_dL ⚙ (8; corporate 4) ∨ (face_neck_de.after > 4 ∧ after − before > 0,5) | ΔL* ≤ T_L − 0,5 ∧ (thiếu số đo mặt–cổ ∨ after ≤ 3,5 ∨ tăng ≤ 0,3) | chỉ đại lượng tương đối |
| G-06 | mặt | yellow | `skin_line_dev_deg` > 12 ⚙ ∧ chroma ≥ 0,02 ∧ `tone_preset` ∈ {keep, null} ∧ ctx.rules.G06 | ≤ 11 | §5 |
| G-07 | ảnh | yellow | ctx.id = corporate ∧ ∃ mặt (level_effective ≥ 2 ∨ (liquify.active ∧ (disp_max_pct > 0,5 ∨ eye_max > 0,5))) | điều kiện sai | |
| G-08 | ảnh (+ mặt) | yellow | Σ line_bend_count > 0 ∨ image_line_bend_count > 0 | = 0 | hành động `protect_lines` |
| G-09 | ảnh | info | ctx.id ∈ {beauty_ad, fashion} ∧ ∃ mặt (eye_max > 5 ∨ abs(jaw_pct) > 4 ∨ abs(nose_width_pct) > 5 ∨ abs(mouth_pct) > 5 ∨ disp_max_pct > 3) | điều kiện sai | 1 lần/ảnh |
| G-10 | sự kiện batch | info | kết quả sync U08 với `qualifying_images` ≥ 10 ⚙ | — (chỉ trong kết quả thao tác) | |
| G-11 | ảnh | info | ctx.id = corporate ∧ grain_amount > 10 ⚙ | ≤ 9 | |
| G-12 | mặt | yellow | `teeth_l_star[1]` > 90 ∨ `sclera_l_star[1]` > 90 ∨ `iris_contrast_ratio` < 0,9 | L* ≤ 89,5 và tỉ số ≥ 0,91 với mọi số đo hiện có | FR-100, DEC-079 |
| G-13 | mặt | yellow | `id_drift` > [—, 0,015, 0,025, 0,035][L_ref] ∨ `asym_pct` > 2 ∨ `Limited::Identity` ∈ `limited` | `id_drift` ≤ trần − 0,002 và `asym_pct` ≤ 1,7, không còn `Limited::Identity` | DEC-081, Concept Q-13 |

Ưu tiên khi nhiều luật cùng mặt: giữ tất cả (trừ G-02 thay G-01); sắp xếp `red > yellow > info`, rồi mã luật, rồi `face_id` (chuỗi hex 16 ký tự, cấp ảnh trước cấp mặt). Đánh giá độc lập từng điều kiện có số đo; thiếu toàn bộ số đo liên quan thì bỏ luật và dọn trạng thái trễ. G-09 chỉ hiện một lần trong EditSession (đánh dấu đã hiện khi UI cho hiển thị); G-10 chỉ phát một lần khi kết thúc lô. `qualifying_images` đếm ảnh đích graduation có thay đổi retouch thành công và level hiệu lực cuối ≥ 2 sau kẹp, kể cả lớp tay được giữ; không lấy level cao nhất của cả lô.

## 3. Thời gian
- Số đo debounce 150 ms (R01 §8). Trong lúc kéo: `evaluate` vẫn chạy theo số đo mới; UI cập nhật meter và giữ tập cảnh báo đang hiển thị. Sau khi thả 150 ms, dùng kết quả trễ §2 mới nhất từ `dev://guard-changed`. Nếu lần kéo mới bắt đầu, hoãn tiếp.
- Toast: tối đa 1 mỗi lần thả, mức cao nhất; còn lại gộp.

## 4. Hành động
| Action | Áp cho | Hiệu ứng (một bước lịch sử, có xem trước) |
|---|---|---|
| `natural` | G-01, G-02, G-03, G-04, G-05, G-07, G-12, G-13 | `limit(source=natural)` trên tham số hiện tại của mặt: R01–R03 = `defaults_for(ctx)` (giữ mask/brush), R04 = mặc định level ngữ cảnh, R05 = `scale_to_caps(ctx caps)`; G-07 dùng level 1 |
| `restore_texture` | G-01, G-02 | R01 `skin_smooth.params.texture` += 15 (kẹp 100); lặp lại được (REQ-R01-12) |
| `reduce_to_limit` | G-03, G-04, G-05, G-12, G-13 | chỉ tham số liên quan: G-03/G-04/G-13 → `scale_to_caps` với trần tương ứng do R05 hỗ trợ; G-05 → giảm `skin_tone.params.amount` tới ΔL* ≤ T_L − 0,5; G-12 → giảm `teeth_whiten.params.amount` hoặc `eye_enhance.params.brighten` theo điều kiện kích hoạt (L* ≤ 90, tỉ số ≥ 0,9). Với G-05/G-12 thử trên số đo tương ứng (tối đa 8 bước tìm nhị phân). Ẩn hành động nếu không có lớp liên quan hoặc không tìm được thay đổi đưa số đo về ngưỡng |
| `protect_lines` | G-08 | bật `liquify_face.params.protect_lines` trên các lớp R05 liên quan nếu đang tắt; nếu vẫn cong, giữ cảnh báo |
| `why` | mọi luật | mở `guide_anchor` |
| `dismiss` | cảnh báo của phiên ảnh | giữ (rule, face_id?, severity) trong EditSession; hiện lại nếu severity tăng |
| `apply_full` | thông báo limit | áp `requested` của báo cáo còn hiệu lực cho ảnh đích như nguồn `manual`; vẫn giữ trần cứng, xác nhận và giới hạn hợp lệ của tác vụ gốc |

## 5. `skin_line_dev_deg`
1. Ảnh preview hiển thị (ảnh quan sát sRGB 8/16-bit được quản lý màu qua P04 từ preview P11, độc lập profile màn hình, sau pipeline) giảm về cạnh dài 512.
2. Pixel trong `face_skin` (M04, ≥ 0,5) trừ vùng clip (Y' > 0,97 hoặc < 0,03).
3. Trung bình R'G'B' → Y'CbCr BT.709: Cb = (B' − Y')/1,8556, Cr = (R' − Y')/1,5748.
4. chroma = √(Cb² + Cr²); nếu < 0,02 → `null` (bỏ qua).
5. θ = atan2(Cr, Cb) theo độ trong [0, 360); dev = min(|θ − 123|, 360 − |θ − 123|).
Bất biến: không phụ thuộc độ sáng da (chỉ góc); kiểm thử công bằng tại REQ-R06-25.

## 6. Panel và `plastic`
- `plastic` = clamp(0,5(1 − TRS) + 0,25(1 − entropy_ratio) + 0,25(1 − chroma_var_ratio); 0; 1); TRS không tin cậy ⇒ dùng 2 thành phần sau, chuẩn hoá lại.
- Thanh (tỉ số r, nhãn: r < 0,8 "Tự nhiên", 0,8 ≤ r ≤ 1 "Ranh giới", r > 1 "Quá tay"):
  - Da: max(TRS ngưỡng G-01 / TRS, smoothing / T_s).
  - Hình dạng: max(eye_max / T_y, disp_max_pct / T_f, part_ratio).
  - Màu: max(mean_dl / T_L, face_neck_de.after / 4, dev / 12).
  - Mắt–răng: max(teeth_L / 90, sclera_L / 90) (bỏ thành phần thiếu).

  - Với mọi thanh, bỏ thành phần thiếu/không tin cậy; thanh không có số đo hiển thị trạng thái thiếu dữ liệu. Chia TRS = 0 dùng giá trị hiển thị hữu hạn ở vùng quá tay.

## 7. Nguồn `limit`
| Nguồn | Gọi bởi | Giới hạn |
|---|---|---|
| `auto` | 1-click (`ret_apply_auto`) | trần level ngữ cảnh R01–R04 (`AUTO_CAP` R04), R05 không tự áp |
| `preset` | SPEC-L01 | như `auto`, trên kết quả `retouch_recipe` sau Amount của L01; preset v1 không chứa layer liquify |
| `sync` | SPEC-U08 | trần R01–R04 theo ảnh đích; R05 `scale_to_caps` chỉ sau xác nhận và kiểm điều kiện một mặt của U08 |
| `natural` | hành động `natural` | về mặc định ngữ cảnh (không chỉ kẹp) |
| `manual` | slider, brush, `apply_full` | không giới hạn (chỉ trần tuyệt đối trong R04/R05) |
