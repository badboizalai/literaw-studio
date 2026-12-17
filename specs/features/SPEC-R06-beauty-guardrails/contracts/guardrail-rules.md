# Hợp đồng — Bảng luật rào chắn thẩm mỹ (SPEC-R06)

> Chuẩn cho `GuardrailEngine`. Mọi ngưỡng ở đây là giá trị mặc định; Context Profile (SPEC-L04, phân giải theo `context-defaults.md`) có thể ghi đè các ô đánh dấu ⚙. Số đo đầu vào theo `SPEC-R01/contracts/skin-common.md` §5, `SPEC-R04/contracts/feature-color-math.md` §6, `SPEC-R05/contracts/liquify-models.md` §4. Tất cả phần trăm là đơn vị % (0–100), góc là độ.

## 1. Ký hiệu
- `ctx` = `ResolvedContext`; `ctx.level`, `ctx.smoothing`, `ctx.face`, `ctx.eye`, `ctx.body`, `ctx.max_dL`, `ctx.grain`, `ctx.rules` (bật/tắt), `ctx.id` (`none` nếu không chọn).
- TRS_min(L) = [1,00; 0,75; 0,55; 0,40][L], L ∈ 0..3 (DEC-071; L_ref ≥ 1 nên G-01 dùng 0,675 / 0,495 / 0,36). L_ref = max(1, ctx.level) nếu `ctx.id ≠ none`, ngược lại max(1, `level_effective`).
- `eye_max` = max(|eye_pct.L|, |eye_pct.R|).
- `part_ratio(p)` = |p_pct| / ngưỡng vàng của p (jaw 4, nose 5, mouth 5); bộ phận báo cáo `{part}` = argmax tỉ số (đồng hạng: jaw > nose > mouth > face).

## 2. Luật
| Luật | Phạm vi | Mức | Điều kiện bật (khi chưa bật) | Biên trễ (tắt khi) | Ghi chú |
|---|---|---|---|---|---|
| G-01 | mặt | yellow | (`trs_reliable` ∧ TRS < 0,9·TRS_min(L_ref)) ∨ `smoothing_pct` > T_s ⚙; T_s = min(70; 1,3·ctx.smoothing) nếu ctx.smoothing > 0, ngược lại 70 | TRS ≥ ngưỡng + 0,02 ∧ smoothing ≤ T_s − 0,3 | bị G-02 thay thế |
| G-02 | mặt | red | `trs_reliable` ∧ TRS < 0,15 | TRS ≥ 0,17 | |
| G-03 | mặt | yellow / red | yellow: eye_max > T_y = min(10; ctx.eye) ⚙ (ctx.eye = 0 ⇒ 0,5; `none` ⇒ 5); red: eye_max > 12 ⚙ | giảm 0,3 % | `{x}` = eye_max 1 chữ số |
| G-04 | mặt | yellow / red | red: |jaw| > 8 ∨ |nose_width| > 10 ∨ |mouth| > 10 ∨ disp_max_pct > 6; yellow: disp_max_pct > T_f (ctx.face; 0 ⇒ 0,5; `none` ⇒ trần level 0/2/4/5) ∨ |jaw| > 4 ∨ |nose_width| > 5 ∨ |mouth| > 5 | giảm 0,3 % | `{part}` |
| G-05 | mặt | yellow | mean_dl > T_L = ctx.max_dL ⚙ (8; corporate 4) ∨ (face_neck_de.after > 4 ∧ after − before > 0,5) | ΔL* ≤ T_L − 0,5 ∧ (after ≤ 3,5 ∨ tăng ≤ 0,3) | chỉ đại lượng tương đối |
| G-06 | mặt | yellow | `skin_line_dev_deg` > 12 ⚙ ∧ chroma ≥ 0,02 ∧ `tone_preset` ∈ {keep, null} ∧ ctx.rules.G06 | ≤ 11 | §5 |
| G-07 | ảnh | yellow | ctx.id = corporate ∧ ∃ mặt (level_effective ≥ 2 ∨ (liquify.active ∧ (disp_max_pct > 0,5 ∨ eye_max > 0,5))) | điều kiện sai | |
| G-08 | ảnh (+ mặt) | yellow | Σ line_bend_count > 0 ∨ image_line_bend_count > 0 | = 0 | hành động `protect_lines` |
| G-09 | ảnh | info | ctx.id ∈ {beauty_ad, fashion} ∧ ∃ mặt (eye_max > 5 ∨ |jaw| > 4 ∨ |nose_width| > 5 ∨ |mouth| > 5 ∨ disp_max_pct > 3) | điều kiện sai | 1 lần/ảnh |
| G-10 | sự kiện batch | info | ctx.id = graduation ∧ op ∈ {sync, preset_batch, auto_batch} ∧ n_images ≥ 10 ⚙ ∧ level_effective ≥ 2 | — (chỉ trong kết quả thao tác) | |
| G-11 | ảnh | info | ctx.id = corporate ∧ grain_amount > 10 ⚙ | ≤ 9 | |
| G-12 (cờ) | mặt | yellow / info | yellow: teeth.L_mean_after > 90 ∨ sclera.L_mean_after > 90 ∨ iris_contrast_ratio < 0,9; info: teeth_L − sclera_L > 3 | giảm 0,5 | FR-100 |
| G-13 (cờ) | mặt | yellow / red | yellow: id_drift > [—, 0,015, 0,025, 0,035][L_ref] ∨ asym_pct > 2 ∨ embed_sim < 0,90; red: `identity` ∈ limited | giảm 0,002 / 0,3 / +0,01 | |

Ưu tiên khi nhiều luật cùng mặt: giữ tất cả (trừ G-02 thay G-01); sắp xếp `red > yellow > info`, rồi mã luật, rồi `face_id`.

## 3. Thời gian
- Số đo debounce 150 ms (R01 §8). Trong lúc kéo (`ui.dragging = true`): `evaluate` vẫn chạy cho panel; tập cảnh báo hiển thị bị đóng băng; khi thả, áp trễ §2 và phát `dev://guard-changed`.
- Toast: tối đa 1 mỗi lần thả, mức cao nhất; còn lại gộp.

## 4. Hành động
| Action | Áp cho | Hiệu ứng (một bước lịch sử, có xem trước) |
|---|---|---|
| `natural` | G-01, G-02, G-03, G-04, G-05, G-07, G-12, G-13 | `limit(source=natural)` trên tham số hiện tại của mặt: R01–R03 = `defaults_for(ctx)` (giữ mask/brush), R04 = mặc định level ngữ cảnh, R05 = `scale_to_caps(ctx caps)`; G-07 dùng level 1 |
| `restore_texture` | G-01, G-02 | R01 `texture_keep` += 15 (kẹp 100); lặp lại được (REQ-R01-12) |
| `reduce_to_limit` | G-03, G-04, G-05, G-12, G-13 | chỉ tham số liên quan: G-03/04/13 → `scale_to_caps` với trần của luật; G-05 → giảm `tone_amount`/`brighten` tuyến tính tới ΔL* ≤ T_L − 0,5 (tìm nhị phân ≤ 8 vòng); G-12 → giảm `teeth.amount`/`eye.brighten` tới L* ≤ 90 |
| `protect_lines` | G-08 | bật `protect_lines` R05 cho mọi mặt; nếu vẫn cong → gợi ý `reduce_to_limit` |
| `why` | mọi luật | mở `guide_anchor` |
| `dismiss` | mọi luật | lưu (image, rule, face_ref, severity); hiện lại nếu severity tăng |
| `disable_for_context` | mọi luật trừ G-02 | ghi `ctx.rules.<rule> = false` vào ghi đè ngữ cảnh (L04); có xác nhận |
| `apply_full` | thông báo limit | áp `requested` của `LimitReport` như nguồn `manual` |

## 5. `skin_line_dev_deg`
1. Ảnh preview hiển thị (sRGB 8/16-bit, sau toàn pipeline) giảm về cạnh dài 512.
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
  - Mắt–răng: max(teeth_L / 90, sclera_L / 90) (luôn hiển thị kể cả khi G-12 tắt).

## 7. Nguồn `limit`
| Nguồn | Gọi bởi | Giới hạn |
|---|---|---|
| `auto` | 1-click (`ret_apply_auto`) | trần level ngữ cảnh R01–R04 (`AUTO_CAP` R04), R05 không tự áp |
| `preset` | SPEC-L01 | như `auto` + R05 `scale_to_caps(ctx.face, ctx.eye)` |
| `sync` | SPEC-U08 | như `preset`, theo ngữ cảnh của ảnh đích |
| `natural` | hành động `natural` | về mặc định ngữ cảnh (không chỉ kẹp) |
| `manual` | slider, brush, `apply_full` | không giới hạn (chỉ trần tuyệt đối trong R04/R05) |
