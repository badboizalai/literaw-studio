# Hợp đồng dùng chung retouch da — SPEC-R01 (dùng bởi R01, R02, R03, R06)

| Mục | Nội dung |
|---|---|
| Mục đích | Một nơi duy nhất định nghĩa: đơn vị theo mặt, không gian màu, Gaussian chuẩn hóa có mặt nạ, dải tần P/T/M/C, xử lý ROI/tile, **TRS** và số đo cho guardrail, thứ tự lớp da trong N15, giao thức công bằng Monk |
| Chủ sở hữu | SPEC-R01 (R02/R03 dẫn chiếu, không định nghĩa lại) |
| Trạng thái | Approved — quyết định ở SPEC-R01 §9 và CHG-0072 |

## 1. Không gian màu
- Đầu vào N15: float theo primaries **Rec.2020 D65 tuyến tính** (DEC-019). N15 nhận N14 + A04 trong graph P02, sau DRT/đường cong/look. Giữ miền giá trị float của đầu vào, không gắn OETF hay clip RGB trong R01.
- **Phép biến đổi** (làm mịn, D&B, đều màu, tông da): **Oklab** (Ottosson 2020) qua XYZ D65 — `literaw_color::oklab::OklabWork::{from_work,to_work}` (SPEC-P04), tương ứng `oklab_from_rec2020`/`rec2020_from_oklab` trong WGSL dùng chung. L Oklab của trắng khuếch tán (Y = 1) = 1,0. Ký hiệu `(L, a, b)`; hue Oklab `h_ok = atan2(b, a)`, chroma `C_ok = √(a² + b²)`.
- **Đánh giá / ngưỡng / guardrail**: CIELAB D50 (Bradford) như `protect_weight` của SPEC-P08 (DEC-037/058, MT-1 của P04): `L*, a*, b*, C*ab, h_ab`, ΔE00 (Sharma 2005, DEC-073). Để đo đổi màu riêng của D&B (FR-094), tính ΔE00 giữa Lab D50 trước/sau với cùng L* đầu vào, rồi lấy trung bình trọng số mask. Báo cáo riêng |ΔH*ab|, |ΔC*ab| và độ lệch góc |Δh_ab| (độ).
- Ghi pixel: chỉ đổi kênh cần đổi rồi `OklabWork::to_work`; pixel có trọng số × Δ = 0 giữ nguyên bit đầu vào (identity tuyệt đối).

## 2. Đơn vị theo mặt
- `W_f` = `Face.face_w_px` của mặt f (SPEC-M03 REQ-M03-07: khoảng cách hai gò má) quy về pixel của mức render ℓ: `W_f(ℓ) = W_f(L0) / 2^ℓ` (theo tỉ lệ thực của tầng pyramid P11).
- Mặt nghiêng: `W_f ← max(face_w, 0,75·face_h)` khi |yaw| > 30° (face_w co theo phối cảnh).
- Pixel thuộc mặt nào: dùng chỉ số trong `MaskSet.face_owner` của M04 (255 = không thuộc mặt); lấy mẫu gần nhất cho chỉ số, dùng A04 lọc alpha. Mask cọ không gắn mặt dùng `W = 0,2·cạnh ngắn ảnh` quy về mức render (cờ `scale_fallback`). Mịn da thân/cổ hoãn sau v1.
- Mọi σ, bán kính, ngưỡng diện tích trong R01–R03 viết dạng `k·W_f`.

## 3. Gaussian chuẩn hóa có mặt nạ và dải tần
- Giá đỡ da của mặt f: `s_f = smoothstep(0,3; 0,7; α_face_skin) · [owner = f]`. Với mask cọ, thay alpha bằng mask cọ và giữ giới hạn owner nếu đã chọn mặt. Thiếu giá đỡ thì bỏ qua ΔL ở vùng đó.
- `NG_σ(X; s) = (G_σ ∗ (s·X)) / max(G_σ ∗ s, 1e-4)` (normalized convolution — Knutsson & Westin 1993). Pixel ngoài giá đỡ không đóng góp ⇒ không quầng từ tóc/mắt/môi/nền.
- Hiện thực G_σ trên CPU theo [CHG-0079](../../../changes/CHG-0079-r01-gaussian-accuracy/proposal.md): B0 dùng Gaussian separable hữu hạn bán kính ⌈3σ_P⌉ ở mọi σ. Với dải thô, σ_px ≤ 4 dùng cùng phép tích chập hữu hạn; σ_px > 4 dùng Van Vliet–Young–Verbeek (1998) bậc 4, chọn q sao cho phương sai đáp ứng bằng σ². Ngoài ảnh, cả tử số và mẫu số được mở rộng bằng 0.
- Với H là đáp ứng xung của bộ lọc dải thô đệ quy và G là Gaussian rời rạc chuẩn hóa cùng σ, đặt E(X) = ΣX². Cả `|E(H)/E(G) − 1|` lẫn `E(H − G)/E(G)` đều ≤ 1 % ở mọi σ sử dụng. T-R01-08 chốt thuật toán GPU, đo cả hai chỉ số trên nhiều pha xung và kiểm parity với CPU.
- Dải (R01 REQ-R01-02): `σ_P = 0,006·W_f`, `σ_T = 0,016·W_f·fs_radius` (fs_radius = 1 ngoài chế độ B), `σ_C = 0,08·W_f`.
  - `B0 = NG_σP(L)`, `B1 = NG_σT(L)`, `B2 = NG_σC(L)`.
  - `P = L − B0` (vi kết cấu, lỗ chân lông) · `T = B0 − B1` (loang mịn, mụn nhỏ) · `M = B1 − B2` (loang vừa, mảng) · `C = B2` (khối/ánh sáng). `P + T + M + C = L`.
- Thống kê bền: `σ̂_X = 1,4826·median(|X − median(X)|)` trên pixel `s_f ≥ 0,5`, tính ở ROI giảm mẫu (§4). Trung bình có trọng số `mean_α(X) = Σα·X / Σα`; không tính nếu giá đỡ rỗng.
- `smoothstep(e0, e1, x) = t²(3 − 2t)`, `t = clamp((x − e0)/(e1 − e0), 0, 1)`.

## 4. ROI mặt, tile, cache
- ROI mặt = bbox của `s_f > 0` giãn `3·σ_C`, cắt theo ảnh.
- **Dải thô** tính một lần từ đầu vào trước lớp ở ROI chuẩn (cạnh dài ≤ 1024 px), dùng chung preview/export (DEC-045). Tính B1, B2, R, H_s và các σ̂ trên ROI này; lưu 4 plane f16 và thống kê f32. B0 tạm dùng để tính thống kê và H_s ở ROI chuẩn. Chọn tầng đầu vào theo cỡ ROI chuẩn, độc lập zoom. Chuỗi lớp dùng khóa đầu vào trước lớp, kể cả các lớp trước nó.
- Khóa gồm định danh ROI chuẩn, định danh mặt hoặc mask cọ, khóa dữ liệu A04/mask cọ, khóa ảnh đầu vào, `impl_version`, `fs_radius` hiệu lực, `dnb_scale`, `dnb_burn`, `dnb_contour`. Đổi `amount`/`texture`/`dnb`/`fs_low`/`fs_high` ở cùng lớp chỉ ghép lại; đổi trường tham gia khóa chuẩn bị lại dải thô. Khóa output N15 vẫn bao phủ toàn bộ tham số có hiệu lực.
- **Dải mịn** B0/P/T tính theo tile ở mức đích, halo tối thiểu ⌈3·σ_P⌉ px; B1/B2/R/H_s lấy mẫu song tuyến từ cùng ROI chuẩn. Dùng cùng quy tắc lấy mẫu và biên ảnh khi chạy full-frame.
- Lấy alpha qua `MaskRefine::mask_at(&set, MaskClass::FaceSkin, Some(&face_id), region, cancel)` (A04); `region: RenderRegion` chứa level và ROI. Chuyển R8 → [0,1]. `Capability::Reduced` là đường v1; Basic chỉ dùng khi đạt gate M04. Nhãn lưu P13 của Reduced/Basic là `lite`, theo `mask-format.md` của M04.

## 5. TRS và số đo cho guardrail (R06)
- **TRS** (Texture Retention Score) mỗi mặt: `TRS = E(P_out) / E(P_in)`, `E(X) = Σ α_c·|X| / Σ α_c`.
  - ROI má `α_c = α_face_skin · m_cheek`, `m_cheek` = hai đa giác má dựng từ landmark (`skin_sample_patches` má trái/phải của SPEC-M03 `landmark-regions.md`, giãn 2× quanh tâm, cắt bởi `face_oval`).
  - Thang đo chuẩn: crop mặt resample sao cho `W_f = 384 px`, lấy từ tầng pyramid nhỏ nhất có `W_f ≥ 384`; W_f gốc < 384 → thang gốc, `trs_reliable = false`. Dải P ở thang đo: σ_P = 0,006·384 ≈ 2,3 px. Nếu ROI má rỗng hoặc E(P_in) ≤ 1e-6, đặt `trs_reliable = false`, giá trị TRS hữu hạn mặc định 1,00 và loại khỏi gate. Báo số mẫu bị loại; vẫn phải đủ mẫu hợp lệ mỗi nhóm. Tỉ số phụ thiếu mẫu hoặc mẫu số bằng 0 dùng mốc trung tính (1 cho tỉ số out/in, 0 cho độ giảm).
  - `P_in`: đầu vào N15 (trước mọi lớp da); `P_out`: sau mọi lớp da (R01–R03, trước R04/R05). TRS do đó đo **cả chồng lớp da**.
  - Ngưỡng (Concept §4.2): TRS_min(level) = 1,00 / 0,75 / 0,55 / 0,40; G-01 khi `TRS < 0,9·TRS_min(level hiệu lực)`; G-02 khi `TRS < 0,15` (DEC-071/088). So mức tăng trung bình +0,10 chỉ ở level 1–3.
- **Số đo phụ** (`SkinMetrics`, mỗi mặt; IPC chuyển sang camelCase):
  | Trường | Định nghĩa | Dùng bởi |
  |---|---|---|
  | `trs`, `trs_reliable` | như trên | R06 G-01/G-02 |
  | `entropy_ratio` | entropy Shannon histogram 64 bin của P (kẹp ±4σ̂_P_in) out/in | R06 plastic score |
  | `chroma_var_ratio` | phương sai (a, b) dải M (cùng σ) out/in | R06 plastic score |
  | `uneven_reduction` | 1 − std(T+M)_out / std(T+M)_in | báo cáo, FR-080 |
  | `mean_dl` | `mean_α(L_out − L_in)` (Oklab) | R06 G-05, kiểm REQ-R01-21 |
  | `mean_dlab` | ΔL*, Δh_ab, ΔC*ab trung bình da (Lab D50) | R06 G-05/G-06, BR-013 |
  | `face_neck_de` | ΔE00 trung bình `face_skin` vs `neck` của M04, trước/sau; vắng plane thì null | R06 G-05 |
  | `smoothing_pct`, `level_effective`, `mode` | tham số hiệu lực (level hiệu lực = level nhỏ nhất có trần ≥ amount; amount thủ công > 50 dùng level 3) | R06 G-07, G-10 |
  | `blemish_healed`, `heal_area_pct`, `wrinkle_factor`, `dark_circle_dl` | do R02 điền | R06, báo cáo |
  | `tone_preset`, `tone_amount` | do R03 điền | R06 G-05/G-06 |
- Tính ở thang đo chuẩn, độc lập zoom; cập nhật sau mỗi `ret_layer_upsert` (debounce 150 ms) và trong `ret_get_metrics`.

## 6. Thứ tự chuẩn các lớp da trong N15 (DEC-074)
`blemish` (R02) → `wrinkle` (R02) → `dark_circle` (R02) → `skin_redness` (R03) → `skin_even` (R03) → `skin_smooth` (R01) → `dnb_manual` (R01) → `skin_tone` (R03) → [R04 mắt/răng/môi] → [R05 liquify, luôn cuối].
- Theo 05_RETOUCH §1: heal → đều màu/quầng/đỏ → mịn/D&B → mắt/răng → liquify. `skin_tone` (biến đổi màu theo điểm) đặt sau mịn để TRS/thống kê R01 không phụ thuộc preset.
- Heal/Clone/Remove (M06) nằm ở N04R với `/heal/ops` (CHG-006, DEC-063/160).
- Ghi và render theo thứ tự cố định, giữ thứ tự tương đối trong cùng loại lớp. `ret_apply_auto` chỉ tạo/cập nhật phần R01 trong chuỗi ở giai đoạn này; sắp xếp lại lớp hoãn sau v1.

## 7. Giao thức công bằng Monk (R01–R03)
- Bộ eval: ảnh có release, nhãn Monk 1–10 bởi 2 người độc lập (07_TEST_DATA §4), gộp **4 nhóm** 1–3, 4–5, 6–7, 8–10; n ≥ 30 mặt có số đo hợp lệ/nhóm. BAP của Concept ưu tiên Monk 3–8; bổ sung mẫu có release cho cả hai đầu thang. Thiếu → báo "không đủ dữ liệu", gate chưa đạt.
- Chỉ số: mỗi spec khai báo chỉ số hiệu quả (TRS, uneven_reduction, recall/precision, ΔE giảm, Δh…). **Gate phát hành:** chênh lệch lớn nhất giữa hai nhóm ≤ 5 điểm % (với tỉ số) hoặc ≤ 0,05 (với TRS); **mục tiêu thiết kế** ≤ 3 điểm % / ≤ 0,03 (DEC-031). Báo cáo CI95 bootstrap (2000 mẫu).
- BAP (Concept §4.3) bắt buộc báo cáo điểm theo nhóm Monk; không nhóm nào thấp hơn trung bình > 0,5.
- Monk **không** được suy luận từ ảnh người dùng trong sản phẩm; mọi thích ứng theo tông da chỉ dựa trên đại lượng đo màu của chính mặt đó (σ̂, mean L…), không phân loại.

## 8. Hook cho SPEC-R06
- R0x **không** hiển thị cảnh báo; R06 đọc `SkinMetrics` + Context Profile và quyết định G-01, G-02, G-05, G-06, G-07, G-10.
- Hành động R06 dùng đường cập nhật lớp nội bộ chung với `ret_layer_upsert` (một bước lịch sử): "Khôi phục kết cấu {pct}" (R01 REQ-R01-12), "Về mức tự nhiên" = áp lại mặc định level của Context Profile (R01 REQ-R01-08; R02/R03 tương ứng).
- Trait Rust: `SkinMetricsProvider::metrics(face_id) -> Result<SkinMetrics, SkinError>` (`skin_types.rs`).
