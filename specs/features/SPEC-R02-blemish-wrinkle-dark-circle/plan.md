---
id: PLAN-R02
spec: SPEC-R02
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-R02 (Khuyết điểm, nếp nhăn, quầng thâm)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Dò/heal cục bộ; không log toạ độ; dữ liệu nhãn chỉ ảnh có release |
| 2 Không phá hủy | ✔ | Lớp tham số; chỉ điểm đã chọn/bỏ chọn tay lưu sidecar |
| 3 Hiệu năng | ✔ | Dò nền + hủy; heal theo đĩa, render lại vùng ảnh hưởng |
| 4 Chính xác | ✔ | CPU tham chiếu LoG/Frangi; tất định (id ổn định, chọn nguồn không ngẫu nhiên) |
| 7.1 Rào chắn | ✔ | Nốt ruồi/sẹo/tàn nhang không tự chọn; nếp nhăn mặc định giữ 70 %; quầng không sáng hơn má |
| 7.3 Trước/sau | ✔ | Bật/tắt từng điểm, `amount`, `enabled` |
| 7.4 Đa dạng da | ✔ | Ngưỡng tương đối vành; gate Monk recall/precision |
| 8 License | ⚠ | Bộ phân loại tự train (IMP-AI-010) cần dữ liệu release huấn luyện; LaMa qua gate M02 |
| 9 Clean-room | ✔ | LoG (Lindeberg), Frangi, MAD — bài báo; plugin bên thứ ba chỉ quan sát |
| 10 Test-first | ✔ | SYN-BLEM, SYN-WRINKLE tất định trước code |
| 11 A11y | ✔ | Duyệt điểm bằng bàn phím; overlay có hình dạng |
| 12 Ổn định | ✔ | Model vắng → heuristic; không mặt → `E_NO_FACE` |

## 2. Thiết kế
### 2.1 Vị trí
- `literaw-retouch::blemish::{detect, kinds, freckle, source, apply}`, `literaw-retouch::skin::{wrinkle, dark_circle}` (CPU tham chiếu).
- `literaw-gpu::kernels::blemish::{log_pyramid.wgsl, frangi.wgsl}`; lớp heal gọi `SkinHealPort` → engine M06 (đề xuất).
- `literaw-ai::blemish_cls` (ORT, int8) — tùy chọn, sau gate.
- Commands `ret_blemish_detect`, `ret_blemish_apply`, lớp qua `ret_layer_upsert`; UI `BlemishReview.svelte` (overlay + danh sách).

```mermaid
flowchart LR
  MS[M04 face_skin/protect/under_eye] --> OM[Miền Ω]
  IN[N15 input → Oklab L, Lab a*] --> LOG[LoG 5 thang × 2 kênh<br/>trên ảnh − B2]
  OM --> LOG
  LOG --> FIL[lọc c≥τ, r, độ tròn, Ω]
  FIL --> KIND[kind + freckle field]
  KIND --> CLS{bộ phân loại?}
  CLS -- có --> SC[score kết hợp]
  CLS -- không --> SC
  SC --> UI[đề xuất → duyệt]
  UI --> SRC[chọn nguồn patch]
  SRC --> HEAL[M06 heal_disk]
  HEAL --> TEX[khớp năng lượng P]
  TEX --> OUT[lớp blemish]
  IN --> WR[Frangi → wrinkle]
  IN --> DC[dark_circle theo má]
```

### 2.2 Luồng
- Dò ở mức pyramid có W_f ∈ [512, 1024] (một lần, cache theo khóa đầu vào N15 tại mức đó + mask + sens); kết quả đề xuất tính lại khi đầu vào N15 đổi **đáng kể** (chỉ đổi theo khóa; kéo slider develop → dò lại nền với debounce 500 ms, giữ `selected` theo id).
- Heal mỗi điểm: kết quả patch cache theo (id, khóa đầu vào, engine); export dùng cùng quyết định nguồn (tính ở mức dò, toạ độ chuẩn hóa) → preview ≈ export.
- wrinkle/dark_circle: point/area ops trên dải R01 (B0, B1) dùng chung cache `skin-common.md` §4.

### 2.3 Lựa chọn thiết kế
| Vấn đề | Quyết định | Lý do |
|---|---|---|
| Chọn ngưỡng màu tuyệt đối (vd. a* > 15) | Không — dùng chênh so vành, chuẩn hóa σ̂ | Công bằng tông da (Constitution 7.4) |
| Thêm nhiễu sau heal (05_RETOUCH §3) | Thay bằng khớp năng lượng P từ patch nguồn | Tất định, không seed; kết cấu thật thay vì nhiễu |
| Đường đi LaMa cho mụn nhỏ | Chỉ r > 0,02·W_f và khi model có | Chi phí 512² ROI; patch đủ cho đốm nhỏ |
| Bộ phân loại bắt buộc | Không — tùy chọn sau gate | Chưa có dữ liệu/model (IMP-AI-010); ship heuristic + duyệt tay |
| Nếp nhăn bằng inpaint | Không — nâng rãnh trên B0 | Giữ P, không mất kết cấu; có `keep` |

## 3. Contracts
- `contracts/blemish-rules.md`, `contracts/blemish_types.rs`, `contracts/blemish.schema.json`; dùng `SkinMetrics` và thứ tự lớp của SPEC-R01 `contracts/skin-common.md`; IPC theo SPEC-R01 `contracts/ipc-retouch-skin.md` + 05_API_CONTRACTS (`ret_blemish_detect` thêm `keepFreckles`, `faceIds`; kết quả thêm `classifier: 'used'|'unavailable'`).
- i18n keys: spec §6.2.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | dò SYN-BLEM (recall 100 %, 0 trong protect, tất định CPU=GPU); kind + bất biến phơi sáng; chọn nguồn; khớp năng lượng P; wrinkle độ sâu theo keep; dark_circle kẹp | TC-UNIT-BLM-001…004, TC-UNIT-SKIN-040, TC-UNIT-SKIN-041 |
| Golden | heal G3 (biên, TRS), mặc định level, wrinkle, dark_circle | TC-GOLD-BLM-001, TC-GOLD-BLM-002, TC-GOLD-SKIN-040, TC-GOLD-SKIN-041 |
| Nhãn | precision/recall bộ ≥ 100 ảnh; bias Monk | TC-GOLD-BLM-003, TC-GOLD-BLM-004 |
| Integration | phân loại có/vắng; id ổn định + sidecar; ret_apply_auto + ngữ cảnh; mặt che/nghiêng/nhỏ/không mặt; SkinMetrics; riêng tư | TC-INT-BLM-001…006 |
| E2E | duyệt điểm, bàn phím, NVDA | TC-E2E-BLM-001, TC-E2E-BLM-002 |
| Perf | dò, heal 50 điểm, bật/tắt, export | TC-PERF-BLM-001, TC-PERF-BLM-002 |
- SYN-BLEM / SYN-WRINKLE sinh tất định trên nền SYN-SKIN (R01); bộ nhãn giữ kín 40 % (blemish-rules §8).

## 5. Rollout
- Cờ `retouch_blemish_v1`; bộ phân loại sau cờ `retouch_blemish_cls` (tắt tới khi model qua gate + REQ-R02-16/17).
- Sidecar: kiểu lớp mới `blemish`, `wrinkle`, `dark_circle` (CHG-002/P13 cùng R01 Q4).
- Hệ số heuristic có `impl_version`; đổi hệ số → dò lại, id có thể đổi (giữ `selected` theo khớp vị trí ≤ 0,5r).

## 6. Rủi ro & spike
- **Spike 2 ngày (T-R02-02):** chạy heuristic trên 30 ảnh có nhãn sớm để ước lượng recall/precision trước khi cam kết ship floor (Q1).
- Phụ thuộc M06 chưa có REQ (Q2) → làm `SkinHealPort` với mock patch-copy + blend Gauss để không chặn.
- Râu/tàn nhang/da mụn dày (nhiều ứng viên) → giới hạn 400/mặt, freckle field.
- Dữ liệu nhãn nhạy cảm → lưu mã hóa cục bộ, không đưa vào repo công khai.
