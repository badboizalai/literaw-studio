---
id: CHG-0092
title: Duyệt SPEC-L03-effects (đóng câu hỏi mở, Draft→Approved)
spec: SPEC-L03-effects
status: Approved
owner: Tech Lead
---
# CHG-0092 — Duyệt SPEC-L03-effects tại Gate S1/S2

Chủ dự án ủy quyền duyệt theo tiền lệ CHG-0001 (`8dd2b61`). [Spec](../../features/SPEC-L03-effects/spec.md) và [plan](../../features/SPEC-L03-effects/plan.md) lên v0.2 `Approved`. [Tasks](../../features/SPEC-L03-effects/tasks.md) dùng `Active` theo enum của speclint, từng task giữ `Todo`. [Verification](../../features/SPEC-L03-effects/verification.md) giữ `Draft` chờ bằng chứng.

## 1. Quyết định cho v1

| Mục | Quyết định và căn cứ |
|---|---|
| Phạm vi | Giữ grain, post-crop exposure vignette với highlights, glow/bloom gồm Orton và halation (FR-110…113, Concept Clarity §6 Must). Hoãn FR-114/115 (rays, leak thủ tục và texture ngoài; SRS xếp mức C, Concept Clarity §6 xếp Should; SRS/RTM còn ghi release v1, đợt đồng bộ sau cập nhật), vignette paint, seed/reseed UI, chỉnh ngưỡng halation và grain màu. Guide/panel v1 chỉ hướng dẫn bốn hiệu ứng. Soft focus và lens blur thuộc spec riêng. |
| Q1 — Hằng số | Giữ hằng math của Draft làm baseline v1: biên độ grain 0,10, c theo kích thước V, falloff vignette, gain glow/halation 0,6/1,5 và tint halation. T-L03-12 đối chiếu golden và phim quét CC0. Đổi hằng sau duyệt cần CHG và tăng `impl_version`. |
| Q2 — Vị trí | Giữ N16 trước N17 (DEC-093, DEC-046). Khung V tại L0 trước resize neo hạt và vignette theo crop. Truyền footprint đích vào N16, kiểm σ/phổ qua resample N17. Hoãn mọi đề xuất node sau N17. |
| Q3 — Thứ tự | V1 áp glow → halation → vignette → grain. Giữ hai vị trí rays rồi leak giữa halation/vignette trong DEC-093 cho hậu v1. Duyệt hình ảnh của thứ tự v1 ở T-L03-12. |
| Q4 — Grain màu | Hoãn. FR-110 cần grain đơn sắc theo độ sáng; look CCD không tạo yêu cầu đường màu riêng v1. |
| Q5 — Seed | Giữ `effects.grain.seed` nội bộ u32 (0 tự sinh), lấy phần 32 bit thấp của `FastHash` P01 theo thứ tự hex và XOR hằng DEC-093. Virtual copy giữ seed đã lưu hoặc hash nguồn; preset không mang seed sang ảnh khác. |
| Q6 — Texture ngoài | Hoãn nhập/nhúng texture, IPC và luồng xác nhận license. Khi xét hậu v1, Legal duyệt yêu cầu xác nhận quyền phân phối trước khi cho phép nhúng asset người dùng. Bảng generator lưu làm thiết kế tham khảo sau v1. |
| Q7 — Halation | Cố định mức 80 đề xuất trong thang Ψ. FR-113 yêu cầu vùng vượt ngưỡng; golden đèn đêm kiểm lựa chọn này. Hoãn field/control riêng. |

## 2. Đồng bộ hợp đồng

- **P02/P13/L01.** Giữ tên `Effects`, `Grain`, `EffVignette`, `Glow`, `Halation` và các lá nguyên i16 hiện có. CHG riêng của T-L03-01 bổ sung đúng ba path: `/effects/grain/seed` (u32, 0, discrete/never), `/effects/vignette/highlights` (i16, 0–100, 0, lerp) và `/effects/glow/mode` (`bloom/orton`, mặc định bloom, discrete). Đây là delta có default tương thích, nên giữ params 2/sidecar 3, dùng sparse/default và giữ trường lạ/snapshot. Sidecar cũ với amount khác 0 giữ giá trị và sẽ được N16 áp khi triển khai. L02 dùng nhánh xấp xỉ cho style và có thể dùng highlights sau CHG.
- **Graph/P10/P11.** N16 nằm giữa N15/N17 trong executor chung; dùng `GeomMap::source_to_view` từ S đến V. Giữ path chính N17 cho hình học. CHG P02 ghi dirty N16 có điều kiện khi geometry/distortion đổi kết quả, dùng prep toàn cục N16 nhận N15 L3 và key upstream thật, halo cục bộ bằng 0. Không tạo ID node hoặc executor thứ hai.
- **Màu và AC.** Giữ đầu vào P03/P04/P05 là scene-referred linear Rec.2020 sau các bước upstream. Dùng Ψ P06 cho ngưỡng/độ sáng và Π cùng residual cho Orton. Neutral N16 trả thẳng, chẩn đoán số không hữu hạn chỉ khi hoạt động. σ grain trung tính ở amount 50 là 0,05 theo công thức (A = 0,10 × 50/100, g(0,5) = 1). Ghi đúng hỗ trợ halation theo trục của kernel separable ở L3. Giữ các ngưỡng parity, preview/export và performance của v1.
- **IPC/i18n.** Tái dùng param catalog, get/set/reset, JSON Pointer `path`, `E_INVALID_ARG` / `common.error.invalid_arg` của F04. Không thêm `nan` hoặc `leak_missing` vào `DevDegraded`. Giữ key amount hiện có, bổ sung tool-leaf vi/en theo P02/F05 và đặt nhãn giá trị mode ở `common.effects.glow_mode`. Dùng anchor guide hiện hành.
- **Công việc.** Ghim đường dẫn vào `literaw-core`, `literaw-gpu`, `literaw-testkit` và `ui/src/lib/develop`. T-L03-09/10 hoãn, tách khỏi phụ thuộc v1. Các task v1 có test trước, gồm đường APP preview và job export dùng chung.

## 3. Điều kiện còn lại trước phát hành

- CHG P02/L01 phải qua duyệt riêng. N16 trên main đang chuyền thẳng; cần đường CPU/GPU chạy thật, dirty đúng theo hình học và field L3 thực sự lấy từ N15.
- Cần bằng chứng σ/phổ grain sau N17, chất lượng glow/halation ở bán kính nhỏ, Orton HDR và golden thẩm mỹ. Cần số đo Windows/GPU và slider theo tier trước khi bật `fx-light`.
- Cập nhật chỉ mục và bảng quyết định trong đợt đồng bộ sau.
