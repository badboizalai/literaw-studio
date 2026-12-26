---
id: PLAN-R02
spec: SPEC-R02
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-R02 (Khuyết điểm và quầng thâm)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Dò/heal cục bộ; không log tọa độ; bộ QA chỉ dùng ảnh có release |
| 2 Không phá hủy | ✔ | Lớp tham số; chỉ điểm đã áp hoặc bỏ chọn rõ ràng được lưu |
| 3 Hiệu năng | ✔ | Dò nền, hủy được; heal theo đĩa, render lại vùng ảnh hưởng |
| 4 Chính xác | ✔ | CPU là tham chiếu LoG; danh sách, ID và nguồn patch tất định |
| 5–6 i18n/Tooltip | ✔ | Key bốn trường vi/en, tooltip ngắn ≤ 80 ký tự (spec §6.2) |
| 7.1 Rào chắn | ✔ | Nốt ruồi/sẹo/tàn nhang không tự chọn; quầng không sáng hơn má |
| 7.3 Trước/sau | ✔ | Bật/tắt từng điểm, `amount`, `enabled`, một bước History |
| 7.4 Đa dạng da | ✔ | Ngưỡng tương đối với vành; gate Monk recall/precision |
| 8 License | ✔ | v1 không thêm model; classifier và LaMa hoãn |
| 9 Clean-room | ✔ | LoG (Lindeberg), MAD từ bài báo; plugin bên thứ ba chỉ quan sát |
| 10 Test-first | ✔ | SYN-BLEM tất định trước code |
| 11 A11y | ✔ | Duyệt điểm bằng bàn phím; overlay có hình dạng |
| 12 Ổn định | ✔ | Không mặt → `E_NO_FACE`; thiếu nguồn → bỏ điểm, giữ pixel |

## 2. Thiết kế
### 2.1 Vị trí
- `literaw-retouch::blemish::{params,defaults,detect,kinds,freckle,source,apply}` và `literaw-retouch::skin::dark_circle` — CPU tham chiếu, dùng dải `skin::bands` của R01.
- `crates/literaw-gpu/shaders/retouch/blemish_log.wgsl` và `literaw_gpu::nodes::retouch_blemish` — tháp LoG, đối chiếu CPU.
- `literaw-core::nodes::retouch::{blemish,dark_circle}` — hai lớp trong N15 (N14 + A04), thứ tự DEC-074, alpha qua `MaskRefine::mask_at`. Heal gọi `HealEngine::heal` của M06 với ROI, alpha đĩa và offset.
- `crates/literaw-app/src/ipc/retouch_blemish.rs` — `ret_blemish_detect`, `ret_blemish_apply`, phần R02 của `ret_apply_auto`. UI `ui/src/lib/panels/retouch/BlemishReview.svelte`.
- Chiều phụ thuộc giữ core → retouch/gpu. R02 không thêm node graph, path tham số P02 hay mã lỗi mới.

```mermaid
flowchart LR
  MS[A04 face_skin/protect/under_eye] --> OM[Miền Ω]
  IN[Đầu vào N15 → Oklab L, Lab a*] --> LOG[LoG 5 thang × 2 kênh<br/>trên ảnh − B2]
  OM --> LOG
  LOG --> FIL[lọc c ≥ τ, r, độ tròn, Ω]
  FIL --> KIND[kind + freckle field + score]
  KIND --> UI[đề xuất → duyệt]
  UI --> SRC[chọn và lưu nguồn patch]
  SRC --> HEAL[M06 HealEngine::heal]
  HEAL --> TEX[khớp năng lượng P]
  TEX --> OUT[lớp blemish]
  OUT --> DC[lớp dark_circle theo má]
```

### 2.2 Luồng
- **Dò:** một lần ở mức pyramid có W_f ∈ [512, 1024], cache phiên theo khóa đầu vào N15 trước lớp da + mask + `sensitivity` + `impl_version`. Đổi Develop làm kết quả dò cũ đi nhưng không tự dò lại; người dùng bấm dò lại.
- **Áp:** chọn nguồn bằng toàn bộ ứng viên của lần dò, lưu nguồn vào điểm, commit một bước History P13. Render, export và mở lại đọc nguồn đã lưu.
- **Render:** vá cache theo (id, tâm, r, nguồn, khóa đầu vào lớp, `impl_version`); đổi `amount` chỉ trộn lại. ROI của đĩa nguồn và đích lấy đủ dữ liệu trước khi cắt về tile, không giới hạn bởi halo tile.
- **dark_circle:** phép tính theo vùng trên B1 và (a, b) dải thấp, dùng cache dải thô `skin-common.md` §4.

### 2.3 Lựa chọn thiết kế
| Vấn đề | Quyết định | Lý do |
|---|---|---|
| Ngưỡng màu tuyệt đối (vd. a* > 15) | Không; dùng chênh so với vành, chuẩn hóa σ̂ | Công bằng tông da (Hiến chương 7.4) |
| Thêm nhiễu sau heal (05_RETOUCH §3) | Thay bằng khớp năng lượng P từ patch nguồn | Tất định, kết cấu thật |
| Chọn lại nguồn mỗi lần render | Không; lưu `src` theo điểm | Ứng viên thô không được lưu, chọn lại sau khi mở ảnh sẽ cho pixel khác |
| Cổng heal riêng của R02 | Bỏ; dùng trait `HealEngine` của M06 | Một engine, một bộ test |
| Classifier, LaMa, nếp nhăn | Hoãn sau v1 | Chưa có model license sạch (DEC-064) và FR-085 là Could |

## 3. Contracts
- `contracts/blemish-rules.md` · `contracts/blemish_types.rs` · `contracts/blemish.schema.json` (chi tiết bổ sung phong bì P02/P13) · `contracts/ipc-blemish.md`.
- Dùng của R01: `skin-common.md` (đơn vị, dải, `SkinMetrics`, thứ tự lớp, giao thức Monk) và `ipc-retouch-skin.md`. Dùng của M06: `heal_types.rs`.
- i18n keys: spec §6.2.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | dò SYN-BLEM (recall 100 %, 0 trong protect, CPU = GPU); kind và bất biến phơi sáng; chọn nguồn; năng lượng P; schema; dark_circle kẹp | TC-UNIT-BLM-001…005, TC-UNIT-SKIN-041 |
| Golden | heal G3 (biên, TRS), mặc định level, dark_circle | TC-GOLD-BLM-001, TC-GOLD-BLM-002, TC-GOLD-SKIN-041 |
| Nhãn | precision/recall bộ giữ kín; bias Monk | TC-GOLD-BLM-003, TC-GOLD-BLM-004 |
| Integration | ID và sidecar; `ret_apply_auto` + ngữ cảnh; mặt che/nghiêng/nhỏ/không mặt; SkinMetrics; riêng tư | TC-INT-BLM-002…006 |
| E2E | duyệt điểm, bàn phím, NVDA | TC-E2E-BLM-001, TC-E2E-BLM-002 |
| Perf | dò, heal 50 điểm, bật/tắt, export | TC-PERF-BLM-001, TC-PERF-BLM-002 |
- Hoãn cùng phạm vi hậu v1: TC-INT-BLM-001, TC-UNIT-SKIN-040, TC-GOLD-SKIN-040.
- SYN-BLEM sinh tất định trên nền SYN-SKIN (R01) trong `crates/literaw-testkit/tests/fixtures/syn_blem/`. Ảnh người chỉ dùng bộ có release, không commit vào repo.

## 5. Rollout
- Luồng dò/heal mở khi T-M06-08 xong, FTO DEC-040/067 cho engine heal được xác nhận và bộ giữ kín đạt REQ-R02-16. Gate Monk (REQ-R02-17) quyết định riêng việc chọn sẵn và quầng thâm tự động.
- Sidecar v3 đã liệt kê `blemish`, `wrinkle`, `dark_circle`: không bump schema, không migration mới. Lớp `wrinkle` có sẵn trong tệp là identity và được giữ nguyên.
- Đổi hệ số heuristic tăng `impl_version`; điểm đã lưu giữ vị trí, bán kính, kind và nguồn.

## 6. Rủi ro và kiểm chứng
- **Spike trong T-R02-02:** chạy heuristic trên ảnh có nhãn sớm để biết sớm khả năng đạt floor DEC-075. Trượt floor thì báo cáo và dừng luồng tự động, không hạ ngưỡng.
- SPEC-M06 còn Draft: nếu chữ ký `HealEngine` đổi khi duyệt M06, T-R02-04 cập nhật theo. Test thuật toán dùng engine giả trong test, không đưa vào sản phẩm.
- Râu, tàn nhang, da mụn dày: giới hạn 400 ứng viên/mặt và luật freckle field.
- BLK-002: thiếu ảnh có release ở nhóm Monk nào thì ghi "không đủ dữ liệu"; gate chưa đạt.
- Dữ liệu nhãn da nhạy cảm: lưu mã hóa cục bộ, repo chỉ giữ metadata và hash.
