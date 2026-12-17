# Hợp đồng dùng chung retouch da — SPEC-R01 (dùng bởi R01, R02, R03, R06)

| Mục | Nội dung |
|---|---|
| Mục đích | Một nơi duy nhất định nghĩa: đơn vị theo mặt, không gian màu, Gaussian chuẩn hóa có mặt nạ, dải tần P/T/M/C, xử lý ROI/tile, **TRS** và số đo cho guardrail, thứ tự lớp da trong N15, giao thức công bằng Monk |
| Chủ sở hữu | SPEC-R01 (R02/R03 dẫn chiếu, không định nghĩa lại) |
| Trạng thái | Draft — các điểm lệch tài liệu nguồn ghi ở SPEC-R01 §9 (Q1, Q4) và DEC đề xuất R-1..R-5 |

## 1. Không gian màu
- Đầu vào N15: working **linear Rec.2020** (DEC-019), float, scene-referred (có thể > 1).
- **Phép biến đổi** (làm mịn, D&B, đều màu, tông da): **Oklab** (Ottosson 2020) qua XYZ D65 — `literaw_color::oklab` (SPEC-P04). L Oklab của trắng khuếch tán (Y = 1) = 1,0. Ký hiệu `(L, a, b)`; hue Oklab `h_ok = atan2(b, a)`, chroma `C_ok = √(a² + b²)`.
- **Đánh giá / ngưỡng / guardrail**: CIELAB D50 (Bradford) như `protect_weight` của SPEC-P08 (DEC-037/058, MT-1 của P04): `L*, a*, b*, C*ab, h_ab`, ΔE00 (Sharma 2005).
- Ghi pixel: chỉ đổi kênh cần đổi rồi `oklab_to_rgb`; pixel có trọng số × Δ = 0 giữ nguyên bit đầu vào (identity tuyệt đối).

## 2. Đơn vị theo mặt
- `W_f` = `face_w` của mặt f (SPEC-M03 REQ-M03-07: khoảng cách hai gò má) quy về pixel của mức render ℓ: `W_f(ℓ) = W_f(L0) / 2^ℓ` (theo tỉ lệ thực của tầng pyramid P11).
- Mặt nghiêng: `W_f ← max(face_w, 0,75·face_h)` khi |yaw| > 30° (face_w co theo phối cảnh).
- Pixel thuộc mặt nào: plane `face_owner` của M04 (255 = không thuộc mặt). Da thân (`body_skin`) dùng `W_body = max_f W_f` (hoặc `0,2·cạnh ngắn ảnh` khi không có mặt — cờ `scale_fallback`).
- Mọi σ, bán kính, ngưỡng diện tích trong R01–R03 viết dạng `k·W_f`.

## 3. Gaussian chuẩn hóa có mặt nạ và dải tần
- Giá đỡ da của mặt f: `s_f = smoothstep(0,3; 0,7; α_face_skin) · [owner = f]`.
- `NG_σ(X; s) = (G_σ ∗ (s·X)) / max(G_σ ∗ s, 1e-4)` (normalized convolution — Knutsson & Westin 1993). Pixel ngoài giá đỡ không đóng góp ⇒ không quầng từ tóc/mắt/môi/nền.
- Hiện thực G_σ: σ_px ≤ 4 → separable trực tiếp (bán kính ⌈3σ⌉); σ_px > 4 → lọc Gauss đệ quy bậc 3 (Young & van Vliet 1995) trên CPU, và trên GPU: tháp giảm mẫu tới mức có σ/2^k ∈ [1,5; 3] + Gauss separable + nâng mẫu song tuyến; sai số so Gauss chuẩn (năng lượng đáp ứng xung) ≤ 1 %.
- Dải (R01 REQ-R01-02): `σ_P = 0,006·W_f`, `σ_T = 0,016·W_f·fs_radius` (fs_radius = 1 ngoài chế độ B), `σ_C = 0,08·W_f`.
  - `B0 = NG_σP(L)`, `B1 = NG_σT(L)`, `B2 = NG_σC(L)`.
  - `P = L − B0` (vi kết cấu, lỗ chân lông) · `T = B0 − B1` (loang mịn, mụn nhỏ) · `M = B1 − B2` (loang vừa, mảng) · `C = B2` (khối/ánh sáng). `P + T + M + C = L`.
- Thống kê bền: `σ̂_X = 1,4826·median(|X − median(X)|)` trên pixel `s_f ≥ 0,5`, tính ở ROI giảm mẫu (§4). Trung bình có trọng số `mean_α(X) = Σα·X / Σα`.
- `smoothstep(e0, e1, x) = t²(3 − 2t)`, `t = clamp((x − e0)/(e1 − e0), 0, 1)`.

## 4. ROI mặt, tile, cache
- ROI mặt = bbox của `s_f > 0` giãn `3·σ_C`, cắt theo ảnh.
- **Dải thô** (B1, B2, R, các σ̂, mean_α, tham chiếu màu R03) tính **một lần** trên ROI ở độ phân giải giảm (cạnh dài ROI ≤ 1024 px), lưu f16; dùng chung cho preview và export (DEC-045). Khóa cache: (khóa A03/A04 của mask, `face_id`, khóa đầu vào N15 ở mức đó, `impl_version`) — **không** gồm `amount`/`texture`/`dnb` ⇒ kéo slider chỉ ghép lại.
- **Dải mịn** (B0, P, T) tính theo tile ở mức đích, halo `⌈3·σ_T⌉` px; B1/B2 lấy mẫu song tuyến từ bản thô.
- Lấy mask: `mask_at(class, face, level, roi)` (M04 `MaskRefine`, A04).

## 5. TRS và số đo cho guardrail (R06)
- **TRS** (Texture Retention Score) mỗi mặt: `TRS = E(P_out) / E(P_in)`, `E(X) = Σ α_c·|X| / Σ α_c`.
  - ROI má `α_c = α_face_skin · m_cheek`, `m_cheek` = hai đa giác má dựng từ landmark (`skin_sample_patches` má trái/phải của SPEC-M03 `landmark-regions.md`, giãn 2× quanh tâm, cắt bởi `face_oval`).
  - Thang đo chuẩn: crop mặt resample sao cho `W_f = 384 px`, lấy từ tầng pyramid nhỏ nhất có `W_f ≥ 384`; W_f gốc < 384 → thang gốc, `trs_reliable = false`. Dải P ở thang đo: σ_P = 0,006·384 ≈ 2,3 px.
  - `P_in`: đầu vào N15 (trước mọi lớp da); `P_out`: sau mọi lớp da (R01–R03, trước R04/R05). TRS do đó đo **cả chồng lớp da**.
  - Ngưỡng (Concept §4.2): TRS_min(level) = 1,00 / 0,75 / 0,55 / 0,40; G-01 khi `TRS < 0,9·TRS_min(level hiệu lực)`; G-02 khi `TRS < 0,15` (DEC đề xuất R-1).
- **Số đo phụ** (`SkinMetrics`, mỗi mặt):
  | Trường | Định nghĩa | Dùng bởi |
  |---|---|---|
  | `trs`, `trs_reliable` | như trên | R06 G-01/G-02 |
  | `entropy_ratio` | entropy Shannon histogram 64 bin của P (kẹp ±4σ̂_P_in) out/in | R06 plastic score |
  | `chroma_var_ratio` | phương sai (a, b) dải M (cùng σ) out/in | R06 plastic score |
  | `uneven_reduction` | 1 − std(T+M)_out / std(T+M)_in | báo cáo, FR-080 |
  | `mean_dl` | `mean_α(L_out − L_in)` (Oklab) | R06 G-05, kiểm REQ-R01-21 |
  | `mean_dlab` | ΔL*, Δh_ab, ΔC*ab trung bình da (Lab D50) | R06 G-05/G-06, BR-013 |
  | `face_neck_de` | ΔE00 trung bình `face_skin` vs `neck` (M04 Q10), trước/sau | R06 G-05 |
  | `smoothing_pct`, `level_effective`, `mode` | tham số hiệu lực (level hiệu lực = level nhỏ nhất có trần ≥ amount) | R06 G-07, G-10 |
  | `blemish_healed`, `heal_area_pct`, `wrinkle_factor`, `dark_circle_dl` | do R02 điền | R06, báo cáo |
  | `tone_preset`, `tone_amount` | do R03 điền | R06 G-05/G-06 |
- Tính ở thang đo chuẩn, độc lập zoom; cập nhật sau mỗi `ret_layer_upsert` (debounce 150 ms) và trong `ret_get_metrics`.

## 6. Thứ tự chuẩn các lớp da trong N15 (DEC đề xuất R-5)
`blemish` (R02) → `wrinkle` (R02) → `dark_circle` (R02) → `skin_redness` (R03) → `skin_even` (R03) → `skin_smooth` (R01) → `dnb_manual` (R01) → `skin_tone` (R03) → [R04 mắt/răng/môi] → [R05 liquify, luôn cuối].
- Theo 05_RETOUCH §1: heal → đều màu/quầng/đỏ → mịn/D&B → mắt/răng → liquify. `skin_tone` (biến đổi màu theo điểm) đặt sau mịn để TRS/thống kê R01 không phụ thuộc preset.
- Lớp `heal`/`clone` thủ công (M06) chèn theo thứ tự người dùng.
- `ret_apply_auto` luôn sinh theo thứ tự này; người dùng sắp xếp lại được (`ret_layer_reorder`) — khi đó số đo vẫn dùng `P_in` = đầu vào N15.

## 7. Giao thức công bằng Monk (R01–R03)
- Bộ eval: ảnh có release, nhãn Monk 1–10 bởi 2 người độc lập (07_TEST_DATA §4), gộp **4 nhóm** 1–3, 4–5, 6–7, 8–10; n ≥ 30 mặt/nhóm, thiếu → báo "không đủ dữ liệu" (không tính là đạt).
- Chỉ số: mỗi spec khai báo chỉ số hiệu quả (TRS, uneven_reduction, recall/precision, ΔE giảm, Δh…). **Gate phát hành:** chênh lệch lớn nhất giữa hai nhóm ≤ 5 điểm % (với tỉ số) hoặc ≤ 0,05 (với TRS); **mục tiêu thiết kế** ≤ 3 điểm % / ≤ 0,03 (DEC-031). Báo cáo CI95 bootstrap (2000 mẫu).
- BAP (Concept §4.3) bắt buộc báo cáo điểm theo nhóm Monk; không nhóm nào thấp hơn trung bình > 0,5.
- Monk **không** được suy luận từ ảnh người dùng trong sản phẩm; mọi thích ứng theo tông da chỉ dựa trên đại lượng đo màu của chính mặt đó (σ̂, mean L…), không phân loại.

## 8. Hook cho SPEC-R06
- R0x **không** hiển thị cảnh báo; R06 đọc `SkinMetrics` + Context Profile và quyết định G-01, G-02, G-05, G-06, G-07, G-10.
- Hành động R06 gọi lại R0x qua `ret_layer_upsert` (một bước lịch sử): "Khôi phục kết cấu {pct}" (R01 REQ-R01-12), "Về mức tự nhiên" = áp lại mặc định level của Context Profile (R01 REQ-R01-08; R02/R03 tương ứng).
- Trait Rust: `SkinMetricsProvider::metrics(face) -> SkinMetrics` (`skin_types.rs`).
