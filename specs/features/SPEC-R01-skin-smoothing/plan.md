---
id: PLAN-R01
spec: SPEC-R01
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-R01 (Làm mịn da)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Thuật toán cổ điển cục bộ; không log toạ độ/thống kê màu da (REQ-R01-25) |
| 2 Không phá hủy | ✔ | Lớp tham số trong `retouch.layers[]`; mask AI chỉ tham chiếu |
| 3 Hiệu năng | ✔ | Dải thô cache theo ROI mặt (≤ 1024 px); slider cường độ chỉ ghép lại; tile + halo |
| 4 Chính xác | ✔ | Oklab từ working Rec.2020 D65 tuyến tính; CPU f32/f64 tham chiếu; identity tuyệt đối khi Δ = 0; golden |
| 5–6 i18n/Tooltip | ✔ | Key `retouch.skin.*` 4 trường; tooltip ≤ 80 ký tự; sửa nội dung `smooth_strong` (Q7) |
| 7.1 Rào chắn | ✔ | Mặc định dưới G-01 (REQ-R01-09); trung hòa sáng trung bình (không làm trắng ẩn) |
| 7.3 Trước/sau | ✔ | `enabled`, `opacity`, giữ `\` so sánh, hoàn tác từng bước |
| 7.4 Đa dạng da | ✔ | Ngưỡng tương đối (σ̂ theo mặt), kẹp tương đối với B1; gate Monk (REQ-R01-22) |
| 8 License | ✔ | v1 dùng mask M04 Reduced/Basic theo license gate; backend/model làm mịn AI hoãn |
| 9 Clean-room | ✔ | Gaussian/normalized convolution/IIR từ bài báo; quy trình PS từ bài hướng dẫn công khai; plugin bên thứ ba chỉ quan sát kết quả |
| 10 Test-first | ✔ | Property/golden viết trước mỗi task |
| 11 A11y | ✔ | Slider bàn phím, aria-label |
| 12 Ổn định | ✔ | Không mặt/mask kém → bỏ qua có lý do, không panic |

## 2. Thiết kế
### 2.1 Vị trí
- `literaw-retouch::skin::{bands,smooth,dnb,manual,metrics,defaults}` — CPU tham chiếu (f32 pixel, f64 tích lũy). Tái dùng `literaw_color::oklab::OklabWork`.
- `crates/literaw-gpu/shaders/retouch/` và `literaw_gpu::nodes::retouch_skin` — compute shader, tái dùng `shaders/color/oklab.wgsl`, đối chiếu CPU.
- `literaw-core::nodes::retouch` (N15) nhận N14 + A04: thực thi lớp da theo DEC-074, lấy alpha qua `analysis::mask_refine::MaskRefine::mask_at`, phân giải mask cọ từ `DevelopParams.masks`. Core gọi `mask::stroke` M01 để chuyển nét tay thành dab/footprint cho `literaw-retouch`. Giữ chiều phụ thuộc core → retouch/gpu, không gọi ngược core từ thuật toán.
- `crates/literaw-app/src/ipc/retouch_skin.rs` — lệnh retouch R01, dùng `retouch_faces` và History P13; UI `ui/src/lib/panels/retouch/SkinPanel.svelte` dùng `FacePicker` và so sánh theo U04.

```mermaid
flowchart LR
  IN[N15 input linear Rec.2020] --> OK[Oklab L,a,b]
  A04[A04 mask_at face_skin, face_owner] --> S[giá đỡ s_f]
  OK --> ROI[ROI mặt ↓ ≤1024]
  S --> ROI
  ROI --> COARSE[B1, B2, R, H_s, σ̂_T σ̂_M σ̂_D<br/>cache ROI chuẩn]
  OK --> FINE[tile + halo: B0, P, T]
  COARSE --> MIX[Ghép A/B/C, hệ số dải P áp một lần]
  FINE --> MIX
  MIX --> OUT[oklab→rgb chỉ khi α·ΔL≠0]
  OUT --> MET[TRS + SkinMetrics<br/>crop W_f=384]
  MET --> R06[R06 guardrails]
```

### 2.2 Luồng & luồng thực thi
- Thêm lớp: (1) chuẩn bị dải thô trên ROI chuẩn ở nền (GPU nếu có, CPU dự phòng); preview đang chờ dùng ảnh chưa áp lớp, export chờ đúng dữ liệu; (2) ở mức đích, tính B0/P/T rồi lấy mẫu song tuyến B1/B2/R/H_s và ghép theo REQ-R01-04..07; (3) cập nhật số đo debounce 150 ms trên crop 384, theo phiên bản tham số.
- Đổi `amount`, `texture`, `dnb`, `fs_low`, `fs_high` chỉ cập nhật uniforms khi đầu vào của lớp ổn định. Đổi các trường hình dạng hay đầu vào thượng nguồn thì chuẩn bị dải thô lại theo khóa ở `skin-common.md` §4. Hủy/bỏ kết quả nền lỗi thời khi khóa đổi.
- Preview/export dùng cùng dải thô (DEC-045); dải mịn theo tile P11 với halo của pass hữu hạn B0 và halo cần thiết của A04. Hiển thị grayscale từ nhánh viewer, export chỉ đọc nhánh ảnh chỉnh.

### 2.3 Chi tiết thuật toán
1. **Thang mặt:** `W_f` từ `Face.face_w_px` (M03); |yaw| > 30° → `max(face_w_px, 0,75·face_h_px)`; kiểm ngưỡng 64 px trước hiệu chỉnh phối cảnh. Với mask cọ không mặt, dùng 0,2·cạnh ngắn ảnh.
2. **NG Gaussian:** `num = G∗(s·L)`, `den = G∗s`, `B = num/max(den, 1e-4)`; pixel `den < 1e-3` (xa da) → không dùng (α ≈ 0 ở đó). Hai kernel dùng chung pass (vec2). B0 hữu hạn ở mọi σ; dải thô CPU dùng Gaussian hữu hạn ở σ_px ≤ 4, Van Vliet–Young–Verbeek (1998) bậc 4 với q khớp phương sai ở σ_px > 4 (CHG-0079).
3. **Thống kê bền:** MAD qua histogram 4096 bin trên ROI giảm mẫu (xác định, không phụ thuộc thứ tự luồng).
4. **Chế độ A/B:** cổng ngoại lai bảo vệ biên độ lớn (T ≥ 6σ̂_T, M ≥ 5σ̂_M theo trị tuyệt đối) — mụn/đốm lớn hay cấu trúc thật (viền bóng mũi) không bị làm phẳng; R02 xử lý mụn.
5. **Chế độ C:** khác công thức Soft Light của 05_RETOUCH §2.3 (`1 − |2L−1|`): trọng số tông `w_t` phẳng ở vùng giữa, chỉ giảm ở gần đen/trắng — để hiệu lực **như nhau** cho da sáng và da ngăm (công thức gốc giảm 60 % hiệu lực ở L = 0,8). Trung hòa theo mặt trước khi nhân cường độ. Tính H_s trên ROI chuẩn và kẹp ở mức đích sau khi nhân `dnb`, với trần tuyệt đối và trần theo B1 của REQ-R01-06.
6. **Kết hợp:** ΔL các thành phần tính từ cùng đầu vào; `g_P` áp một lần; `opacity` nhân α.
7. **D&B tay:** adapter core tạo `Stroke` M01 trong khung O theo `skin_types.rs`, giải mã `lrs1`, dùng tọa độ và dab M01. Dồn dấu và clip theo REQ-R01-18, mỗi nét commit qua History P13. Mask da thiếu và `skin_only = true` cho kết quả identity.
8. **Identity:** pixel `α·|ΔL| == 0` bỏ qua chuyển đổi (bit-identical).
9. **TRS:** crop theo bbox mặt ở tầng có W_f ≥ 384 → resample Lanczos2 tới W_f = 384 → tính P_in, P_out (σ_P = 2,3 px), ROI má; đọc N15 trước lớp da đầu tiên và sau lớp da cuối, trước R04/R05 (nhánh đo, không ảnh hưởng render).

### 2.4 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| Guided filter (05_RETOUCH §2.1) cho base | Loại: DEC-040/RISK-018 (FTO); Gaussian chuẩn hóa có mặt nạ đủ chống quầng nhờ mask M04 |
| Bilateral/surface blur | Loại: chậm ở σ lớn, phụ thuộc ngưỡng màu → kém công bằng giữa tông da |
| Domain transform | Hoãn sau v1, cần đánh giá FTO nếu xét lại |
| Làm việc trên Lab L* | Loại cho phép biến đổi: Oklab rẻ hơn trên GPU, đồng nhất R01–R03 (DEC-073); Lab D50 chỉ để đo |
| Mô hình AI ở 1.0 | Hoãn (FR-082 Could, thiếu model license sạch) |

## 3. Contracts
- `contracts/skin-common.md` (dùng chung R01–R03, R06) · `contracts/skin_types.rs` · `contracts/skin_smooth.schema.json` (oneOf chi tiết bổ sung envelope P02/P13) · `contracts/ipc-retouch-skin.md`.
- WGSL: `SkinSmoothUniforms` 64 B (bytemuck, kiểm `size_of` + offset bằng naga reflect).
- i18n keys: spec §6.2.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | identity (mask 0, amount 0, disabled); a,b không đổi; phân rã tổng = L; NG không rò từ ngoài da; đơn điệu TRS theo amount/texture; suy giảm dải A/B; C trung hòa trung bình, kẹp; TRS tính đúng trên SYN | TC-UNIT-RET-001, TC-UNIT-RET-002, TC-UNIT-SKIN-001…007, TC-UNIT-DB-001 |
| Golden | G3 30 chân dung (mask golden cố định — cache), level 0–3, từng chế độ; D&B tay; ngưỡng golden "Skin smooth / retouch" | TC-GOLD-SKIN-001…004, TC-GOLD-DB-001, TC-GOLD-DB-002 |
| Integration | `ret_apply_auto` + Context Profile; SkinMetrics → R06 mock; khôi phục kết cấu; low_confidence/mặt nhỏ/không mặt; tile vs full; đọc lớp AI/legacy; riêng tư | TC-INT-SKIN-001…007 |
| E2E | BAP (người), UI vi/en, bàn phím, lớp quan sát, D&B tay hoàn tác | TC-E2E-SKIN-001, TC-E2E-SKIN-002, TC-E2E-DB-001, TC-E2E-DB-002 |
| Perf | kéo slider, lần đầu, render đủ, số đo, batch | TC-PERF-SKIN-001…004 |
| Bias | Monk 4 nhóm: TRS, uneven_reduction, ΔL̄, Δh | TC-GOLD-SKIN-004 |
- Dữ liệu tổng hợp **SYN-SKIN** (`crates/literaw-testkit/tests/fixtures/syn_skin/`): nhiễu hồng theo dải biết trước (P/T/M), đốm Gauss (mụn giả), gradient khối, mask hình elip — sinh tất định từ seed, không cần ảnh người.
- Ảnh người: chỉ bộ có release (07_TEST_DATA); không commit vào repo công khai.

## 5. Rollout và tương thích lưu trữ
- Mở R01 khi mask M04 đạt gate và đường kiểm chứng R01 đạt; chạy Reduced ở v1, Basic nếu đạt gate M04. Bật mặc định theo level chỉ sau khi đạt gate tương ứng (TRS/Monk/BAP). Hoãn backend/model/cờ AI mịn da, mịn thân/cổ, FR-095, Contrast Curve và sắp xếp lại lớp.
- P02 params/2 giữ envelope sinh từ `DevelopParams`, ánh xạ `/retouch/layers` → N15. P13 sidecar/3 giữ `retouch` ngang cấp `params`. R01 validate hai payload ở biên `ret_*` và decode cho render, điền default các trường tùy chọn trước khi chuyển sang struct Rust; schema chi tiết dẫn chiếu hai envelope đã có. Các lớp tương lai và trường lạ vẫn được P13 giữ theo REQ-P13-04.
- Dùng migration P13 đã merge; fixture v1/v3 giữ tên `algo` ở lớp, `smooth`/`tex_keep` trong params và `mask.ref`. Adapter đọc R01 nhận bí danh sau migration: ưu tiên `mode`/`amount`/`texture` chuẩn nếu có; thiếu thì ánh xạ `algo: light/natural → highpass, studio → freqsep` và `smooth → amount, tex_keep → texture`. Nếu chỉ có bí danh số, mặc định mode High-pass; trong lớp legacy, thiếu phần trăm làm mịn/giữ kết cấu/D&B lần lượt dùng 0/100/0 để tránh tự thêm hiệu ứng. Dùng số nguyên P13 đã chuẩn hóa (0,45 → 45 khi P13 migrate); không nhân lại ở R01. Với mode/kiểu không đọc được, lớp identity và giữ dữ liệu. Đọc qua adapter giữ nguyên tài liệu; khi người dùng sửa lớp, ghi tên chuẩn, giữ trường mở rộng P13. Test fixture v1→v3 và undo/snapshot.
- `mode:"ai"` đã lưu dùng render fallback `freqsep`, báo info cục bộ và giữ tham số lưu. Bài test v1 kiểm đường fallback, không cần backend giả.
- Giữ hằng số v1 theo Q12. Nếu BAP/golden đòi đổi, mở CHG, tăng `impl_version` N15 để cache cũ tự miss và xin Imaging duyệt golden riêng.

## 6. Rủi ro và kiểm chứng
- T-R01-02 đo cả sai khác năng lượng đáp ứng xung và năng lượng phần dư (mỗi chỉ số ≤ 1 %) của IIR CPU trên dải σ_px > 4, gồm σ_C = 200 px (61MP, W_f = 2500 px), và kiểm xử lý biên. T-R01-08 chốt đường GPU với hai ngưỡng trên qua nhiều pha xung, xác nhận chi phí Tier C và parity.
- Rủi ro mask: viền `face_skin` sai → giá đỡ chỉ loại được vùng đã nằm ngoài mask. Kiểm leakage/viền qua golden từ mask M04.
- Hằng số đã chốt làm tham chiếu; mức đạt BAP và hiệu năng còn phải đo. TRS có thể tính cả nhiễu ISO cao.
- BLK-002: thiếu ảnh có release ở bất kỳ nhóm Monk nào thì ghi “không đủ dữ liệu”; gate chưa đạt.
