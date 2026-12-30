---
id: PLAN-M06
spec: SPEC-M06
status: Approved
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-M06 (Heal / Clone / Xóa vật thể)

## 1. Kiểm tra hiến chương

| Điều | Thiết kế |
|---|---|
| 1, 2 | Tính tại máy, lưu tham số trong sidecar v3, tái tạo được vá, lưu nguyên tử qua P13. |
| 3, 4 | Preview theo level, vá L0 ở worker có hủy. CPU tham chiếu và golden, GPU có kiểm chứng parity. |
| 5, 6, 7, 11 | vi/en, tooltip và hướng dẫn, bàn phím, trước/sau và undo một chạm. |
| 8, 9 | Clean-room từ Pérez/Gangnet/Blake (2003), Wexler/Shechtman/Irani (2007), Barnes et al. (2009). AI hoãn theo BLK-012. Legal rà soát FTO đối với thuật toán v1 trước khi bật phát hành. |
| 10, 12 | Test trước theo tasks.md. Dùng IPC F04 và từ chối tham số sai trước commit. |

## 2. Thiết kế

### 2.1 Vị trí mã và luồng

- `literaw-retouch::heal` chứa API thuần dùng chung với R02: chọn nguồn, clone, Poisson CPU f64, exemplar cổ điển và khớp nhiễu. Crop ROI và điều phối nằm ở core; crate retouch giữ hướng phụ thuộc hiện hành.
- `crates/literaw-gpu/src/shaders/heal/` chứa clone và Poisson đỏ-đen f32. Gắn vào đường GPU của P11; fallback CPU và cùng ngưỡng parity.
- `literaw-core` tích hợp N04R trong executor Develop dùng chung (CHG-0085). Registry đã có `N04 → [pyramid] → N04N(L) → N04R(L) → N05` (RAW); nguồn RGB thay đoạn RAW bằng nạp RGB. R02 gọi thuật toán thuần ở N15 để áp lớp R02.
- `crates/literaw-app/src/ipc/heal.rs` và `EditSession` thu điểm, kiểm tra và commit qua luồng giống M01. `ui/src/lib/panels/retouch/` tích hợp điều khiển với canvas U04.

1. Đổi điểm V → S qua `GeomMap` phiên, rồi S → O chuẩn hóa cố định theo EXIF nguồn (lens và chỉnh tay trung tính). Nếu cần nguồn tự động, chọn ở level preview và lưu offset theo cạnh dài. Dùng ảnh và vùng bảo vệ hiện có lúc chọn. Không chọn lại khi mở sidecar.
2. Commit `HealOp` và History (P13); render tạm ở level hiện tại. Khi đặt nguồn và kéo handle, theo dõi generation để kết quả trước đó không ghi đè.
3. Worker tính vá L0 bằng N04R. Preview settled thu nhỏ vá L0 bằng box filter tuyến tính. Export ghép phần vá L0 giao tile; cache miss tính đủ ROI, kể cả vùng nguồn ngoài halo tile. Bản xem trước tạm không đi vào export.
4. Dùng `dev://heal-state` để thông báo trạng thái render theo phiên, tiến trình theo bước và hủy. Xử lý hủy và kết quả hết hiệu lực trong vòng đời EditSession. Dùng `dev_compare_set` với `base: 'pre_retouch'` cho Before trong Retouch.

### 2.2 Thuật toán

- **Chọn nguồn:** 120 ứng viên lưới và 32 ứng viên ChaCha8 trong [2r, 6r]. Chấm điểm vành 0,25r trong Oklab và gradient, dùng biến đổi màu cố định theo profile/as-shot nguồn cho RAW hoặc RGB nguồn cho ảnh RGB, theo P03–P05. Chuẩn hóa SSD theo số mẫu hợp lệ và dùng `λ_var = 1` với L Oklab. Loại nguồn ngoài ảnh/vùng cấm, hòa chọn chỉ số nhỏ nhất. Với R02, dùng ảnh đầu vào của lớp.
- **Clone/Poisson:** giải Dirichlet trên miền alpha với 2 lượt GS đỏ-đen trước/sau, hạ tới cạnh ≤ 8, giải trực tiếp mức thô, tối đa 20 V-cycle và phần dư tương đối ≤ 1e-4. RGB tuyến tính, kiểm chứng vùng tối và parity CPU/GPU.
- **Remove cổ điển:** pyramid Gauss 2×, khởi tạo Laplace mức thô, patch SSD Oklab + 0,5·gradient, lan truyền quét xen kẽ và thu bán kính tìm ngẫu nhiên theo ½. Khối 64×64 lịch Jacobi đọc NNF vòng trước, tích lũy phiếu theo thứ tự cố định rồi nâng mức. Giữ API thuần để thay thuật toán qua CHG nếu FTO yêu cầu. Khớp nhiễu theo REQ-M06-08 với seed từ id.

### 2.3 Cache, tile và lưu trữ

- Dùng `graph::registry::{heal_op_keys, heal_patch_key, heal_dirty_ops}` và `HEAL_IMPL_VERSION` từ P02. Khóa đầu vào N04N cùng mức + tham số canonical + khóa op giao trước đó; `model_ref` của helper để trống trong v1. Cache LRU 256 MB/phiên, vá RGBA16F L0. Vùng theo dõi gồm vùng đọc và vùng ghi, với lan truyền trực tiếp/bắc cầu; sửa hoặc di chuyển xét ROI cũ và mới. Overlay dùng bản đồ hiện hành cho V, còn phép đổi O → S của vá chỉ dùng orientation EXIF nguồn.
- Dùng vùng đích/nguồn theo op và `OpSourceRegion` của tile planner P11. `halo_px_at_l0` tĩnh của registry hiện bằng 0, footprint thay đổi theo op. Đo tile parity theo AC-M06-10.
- Dùng P02 `HealEnvelope.ops: Vec<Value>` và schema `/heal/*` của params v2. M06 kiểm tra các op kiểu `HealOp` trước khi ghi. P13 lưu `heal` ở gốc sidecar v3 và snapshot; migration v2→v3 đã có. Dạng thiếu `heal` đọc như rỗng. History dùng đường dẫn P13 và khóa gộp riêng mỗi cử chỉ.

## 3. Contracts

- `contracts/heal_types.rs` và `contracts/heal.schema.json` định nghĩa kiểu op dùng bên trong phong bì P02/P13. Limits toàn ảnh kiểm tra ở validator, kể cả trần 2 MiB chung với nét M01.
- `contracts/ipc-heal.md` định nghĩa DTO, command, sự kiện và lỗi F04. Dùng Tauri/specta và `gen-contracts`; cập nhật đăng ký command và ACL khi triển khai.
- `contracts/models.lock.m06.json` lưu hồ sơ ứng viên AI đã hoãn. Giữ các bản ghi YELLOW, `ship: false`, `dev_only: true`.

## 4. Chiến lược kiểm thử

- Unit/property: schema/serde, từ chối nguyên tử, nguồn hợp lệ, nghiệm Poisson giải tích (biến thiên độ sáng cộng), số luồng, khớp nhiễu.
- Golden: bộ kết cấu/lỗ tổng hợp, vùng tối, preview/export và tile parity 61 MP. QA và Imaging Lead chấm mù theo AC-M06-16 trước khi bật mặc định.
- Integration: chiếu đích qua P10, cache và invalidation, IPC/History/P13, trước/sau, hủy và generation cũ, mạng = 0. E2E bàn phím/vi/en theo AC-M06-15.
- Benchmark: Criterion Tier A/B/C (BLK-007) theo §5 của spec. Ghi số đo thật vào verification.md.

## 5. Rollout

1. Heal/Clone/Remove cổ điển giữ sau cờ tới khi Legal xác nhận FTO bằng văn bản, golden/đánh giá người và số đo theo §5 đạt. `auto` luôn phân giải thành `classic` trong v1.
2. Hoãn AI Remove, lựa chọn engine AI, Track B, ONNX/DirectML và Visualize Spots. Mọi đề xuất kích hoạt lại đi qua CHG.

## 6. Rủi ro

| Rủi ro | Xử lý |
|---|---|
| FTO Poisson/PatchMatch chưa có kết luận (Q5, DEC-067, RISK-018) | Chặn bật mặc định; phương án exemplar thay thế phải được Legal rà soát và duyệt qua CHG. |
| Lộ mẫu lặp, lệch ở vùng tối | Dùng ngưỡng AC-M06-06/16 và golden Poisson tuyến tính (Q6/Q7). |
| Vá lớn vượt CPU/RAM | Giữ trần 25 % bbox đích, 1 000 ops (Q9), tác vụ theo phiên có preview tạm/hủy và cache giới hạn. |
| Dữ liệu đặt chấm lệch sau khi đổi lens/crop | Lưu neo theo nguồn, chiếu qua GeomMap ở biên UI và kiểm thử vị trí, cache, tile. |
| Model YELLOW và DirectML DFT chưa kiểm | BLK-012 vẫn mở cho AI hoãn. Giữ `ship: false`; không có việc AI trên đường thực thi v1. |
