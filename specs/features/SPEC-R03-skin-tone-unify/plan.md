---
id: PLAN-R03
spec: SPEC-R03
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-R03 (Đều màu da, khử đỏ, tông da)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Thống kê màu da chỉ cục bộ, không log (REQ-R03-23) |
| 2 Không phá hủy | ✔ | 3 lớp tham số trong `retouch.layers[]`; preset lưu bằng id |
| 3 Hiệu năng | ✔ | Thống kê một lần/ROI ≤ 1024 px; per-pixel O(1) + NG đã cache |
| 4 Chính xác | ✔ | CPU f32 tham chiếu; Oklab cho phép, Lab D50 cho đo; tile = full |
| 7.1 Rào chắn | ✔ | Mặc định `keep`; trần Δh/C*/ΔL*; mặt + cổ cùng biến đổi; hook G-05/G-06 |
| 7.2 Trung thực | ✔ | Preset mô tả là lựa chọn thẩm mỹ; BAP rút gọn trước phát hành |
| 7.4 Đa dạng da | ✔ | Biến đổi tương đối; preset không làm sáng (`honey`); gate Monk |
| 8 License | ✔ | Không model mới; không LUT/preset bên thứ ba |
| 9 Clean-room | ✔ | Công thức tự đặt từ Oklab (Ottosson), normalized convolution (Knutsson & Westin), nghiên cứu màu da ưa thích công khai |
| 10 Test-first | ✔ | SYN-TONE + test công thức trước code |
| 11 A11y | ✔ | Radio group bàn phím, mô tả văn bản |
| 12 Ổn định | ✔ | Thiếu `body_skin` → `face_only` + info; mặt low_confidence → bỏ qua |

## 2. Thiết kế
### 2.1 Vị trí
- `literaw-retouch::tone::{stats, even, redness, preset, caps}` (CPU tham chiếu); `literaw-gpu::kernels::tone::{even.wgsl, redness.wgsl, tone.wgsl}` (1 pass gộp 3 lớp khi cùng mặt).
- Dùng `literaw-color::skin::protect_weight` (SPEC-P08) và `literaw-color::skin_shift` (SPEC-P07) — không sao chép.
- Bảng preset trong `literaw-retouch::tone::preset::TABLE` có `impl_version`.
### 2.2 Luồng
1. Nhận đầu vào N15 sau R02 (`blemish`→`wrinkle`→`dark_circle`), trước `skin_smooth` (thứ tự `skin-common.md` §6: `skin_redness` → `skin_even` → `skin_smooth` → `dnb_manual` → `skin_tone`).
2. Thống kê `SkinColorStats` theo mặt trên ROI giảm mẫu (cache theo `mask_hash`, `face_id`, hash đầu vào N15 thô — DEC-033); NG dải thô của a, b ở σ 0,02/0,05/0,08·W_f dùng chung preview/export (DEC-045).
3. `skin_redness`, `skin_even` chỉ đổi (a, b) (+ L trong `body_match`); `skin_tone` đổi LCh sau mịn da để không phá tham chiếu D&B.
4. Trần: dự đoán ΔL* trung bình tuyến tính theo A trên ROI → `effective_amount`; kẹp Δh/κ theo pixel.
5. Cập nhật `SkinMetrics` (`skin_shift` P07) → R06.
### 2.3 Quyết định thiết kế
| Vấn đề | Lựa chọn | Lý do |
|---|---|---|
| Preset bằng HSL toàn cục (FR-088) | LCh tương đối trên mask da × `protect_weight` | Không đổi màu nền; tương đối giữ bản sắc tông da (Q2) |
| ΔL tuyệt đối | ΔL tỉ lệ theo L (`L·(1+A·ΔL/70)`) | Cùng % thay đổi cho mọi Monk; tránh da tối bị "xám" |
| Đều màu cả L | Chỉ chroma | L thuộc R01 (khối mặt); tránh "mặt phẳng" (Q4) |
| Guided filter | Không — normalized Gaussian | DEC-040 / RISK-018 |
| Khử đỏ triệt để | ≤ 90 % a*-dư + `keep_flush` | Giữ sắc sống, ửng hồng tự nhiên (09_BEAUTY §2.4) |
| Áp preset chỉ mặt | Mặc định `all_skin` | Tránh "mặt trắng cổ đen" (G-05) |

## 3. Contracts
- `contracts/tone-presets.md`, `contracts/skin_tone_types.rs`, `contracts/skin_tone.schema.json`; `SkinMetrics`, ROI, thứ tự lớp, giao thức Monk: SPEC-R01 `contracts/skin-common.md`; IPC: SPEC-R01 `contracts/ipc-retouch-skin.md` (`skinTone` mở rộng — Q6).
- i18n keys: spec §6.2.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | bit-identical khi tắt; công thức LCh; trần; even L không đổi; redness a' ≥ a_b | TC-UNIT-SKIN-070…075 |
| Golden | even G3/SYN-TONE; body_match; redness; trần preset; dải DEC-037; Monk | TC-GOLD-SKIN-070…075 |
| Integration | ret_apply_auto + ngữ cảnh; SkinMetrics; tile/preview; Basic/low_confidence; riêng tư | TC-INT-SKIN-070…074 |
| E2E | BAP rút gọn; i18n/a11y/nội dung | TC-E2E-SKIN-070, TC-E2E-SKIN-071 |
| Perf | slider, thống kê, render | TC-PERF-SKIN-070 |
- SYN-TONE: nền SYN-SKIN (R01) + trường loang a/b biết trước (σ 0,01–0,03·W_f), mảng đỏ, mạch mảnh, lệch vùng, mặt–cổ lệch ΔE 7; sinh tất định cho 4 nhóm Monk (L* 75/62/48/32).

## 5. Rollout
- Cờ `retouch_tone_v1`; preset nào trượt BAP rút gọn thì ẩn bằng `tone_presets_enabled` (REQ-R03-17).
- Sidecar: lớp mới `skin_even`, `skin_redness`, `skin_tone` (cùng CHG cho P13 như R01 Q4).
- Đổi bảng preset → tăng `impl_version`, ghi chú phát hành.

## 6. Rủi ro & spike
- **Spike 1 ngày (T-R03-03):** đo ΔL*, Δh, C* của 5 preset trên 30 mặt G3 + SYN-TONE 4 nhóm Monk trước khi chốt bảng (Q1, Q8).
- `neck` chưa có (M04 Q10) → `body_skin` ∩ dải dưới hàm.
- Ánh sáng màu mạnh → thống kê lệch; R03 tương đối, không chỉnh WB.
- Nhạy cảm đạo đức → mặc định `keep`, nội dung qua Content (Q3).
