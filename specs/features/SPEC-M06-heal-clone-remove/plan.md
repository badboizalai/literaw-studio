---
id: PLAN-M06
spec: SPEC-M06
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-M06 (Heal / Clone / Xóa vật thể)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Tính cục bộ; vá chỉ trong cache máy; không log toạ độ (REQ-M06-20) |
| 2 Không phá hủy | ✔ | Thao tác = tham số trong `heal.ops[]`; vá là cache tái tạo được |
| 3 Hiệu năng | ✔ | Preview ở level hiện tại, L0 nền; chuỗi khóa cache theo ROI giao; export ghép vá cache |
| 4.2 Tham chiếu | ✔ | CPU f64 (Poisson) / f32 tất định (PatchMatch) + golden; GPU parity |
| 7.3 Hoàn tác/trước-sau | ✔ | 1 entry/thao tác; `\` trước/sau |
| 8 License | ⚠ | **BLOCKER**: LaMa/MI-GAN YELLOW do dataset Places2/FFHQ → `dev_only`; engine cổ điển là đường phát hành |
| 9 Clean-room | ✔ | Chỉ từ bài báo: Pérez/Gangnet/Blake 2003 (Poisson), Wexler/Shechtman/Irani 2007 (hoàn thiện đa tỉ lệ EM), Barnes/Shechtman/Finkelstein/Goldman 2009 (PatchMatch), Suvorov et al. 2022 (LaMa — chỉ dùng như model, không chép mã huấn luyện vào sản phẩm); không đọc mã GPL (vd. G'MIC, GIMP Resynthesizer) |
| 12 Ổn định | ✔ | AI hạ cấp sang cổ điển; hủy ≤ 200 ms; lỗi tham số nguyên tử |

## 2. Thiết kế
### 2.1 Vị trí mã
- `literaw-retouch::heal` — `HealEngine` (API thuần, REQ-M06-18), `source_pick.rs`, `clone.rs`, `poisson.rs` (multigrid CPU f64), `inpaint_classic/{pyramid,nnf,vote}.rs`, `inpaint_ai.rs` (ROI, `NeutralTransform`, gọi `InferenceService` M02), `noise_match.rs`, `visualize.rs`.
- `literaw-gpu::shaders::heal/{clone,poisson_rb}.wgsl` — clone + smoother đỏ-đen (preview/L0 GPU).
- `literaw-pipeline::nodes::n04r_heal` — node N04R (CHG-006) đọc `heal.ops[]`, ghép vá cache theo tile.
- `literaw-retouch::heal::cache` — `HealPatchCache` (RAM LRU 256 MB) + cầu nối `AiResultCache` (đĩa, chỉ vá `ai`).
- `src-tauri/commands/heal.rs`, `ui/src/lib/retouch/heal/*` (công cụ H/C/R, handle nguồn/đích, Visualize Spots).

```mermaid
flowchart LR
  N04[N04 demosaic] --> NR[NR cổ điển DEC-054] --> N04R[N04R heal/clone/remove] --> N05[N05 WB] --> D[... N14 local ... N15 retouch ...]
  OPS[(sidecar heal.ops)] --> N04R
  C[(HealPatchCache RAM)] <--> N04R
  AIC[(AiResultCache đĩa)] <--> N04R
```

### 2.2 Luồng một thao tác
1. UI gửi `heal_add` (toạ độ view) → core ánh xạ view→O (`GeomMap`), kiểm tra REQ-M06-16, nếu thiếu nguồn → `pick_source` (level preview, tất định) → ghi sidecar + History.
2. Tính ngay ở level preview (≤ 40 ms Tier B spot heal) → hiển thị.
3. Job nền: tính vá L0 trên ROI (ROI_heal = bbox(α>0,01) ∪ bbox nguồn, giãn 2 px; ROI_remove theo REQ-M06-06/07) → `HealPatchCache[key_k]` → thay preview (`settled`).
4. Export: N04R mỗi tile lấy vá giao tile từ cache (miss → tính ROI đủ, không theo halo tile) → kết quả độc lập kích thước tile.

### 2.3 Thuật toán
- **Chọn nguồn:** 120 ứng viên lưới + 32 ngẫu nhiên; chi phí trên vành 0,25r tính bằng tổng tích lũy (integral image) trên ảnh Oklab level preview (dùng ma trận chuyển cố định từ camera qua as-shot WB — không phụ thuộc slider); loại theo REQ-M06-03; tie-break chỉ số.
- **Poisson:** lưới ROI; V-cycle: 2 lượt GS đỏ-đen trước/sau, hạ tới cạnh ≤ 8, giải trực tiếp mức thô; điều kiện Dirichlet trên ∂Ω; f64 CPU; GPU f32 chỉ dùng preview/L0 khi parity ≤ 1e-3.
- **Remove cổ điển:** pyramid Gauss 2×; khởi tạo mức thô bằng nội suy khuếch tán (Laplace) trong lỗ; NNF patch 7×7 khoảng cách SSD Oklab + 0,5·gradient; lan truyền quét xuôi/ngược xen kẽ, tìm ngẫu nhiên bán kính giảm ½; xử lý song song theo **khối cố định 64×64 với lịch Jacobi** (đọc NNF vòng trước) để kết quả không phụ thuộc số luồng; bỏ phiếu có trọng số; nâng NNF lên mức mịn ×2.
- **Remove AI:** `NeutralTransform{m_cam_to_srgb, k_expo}` lưu trong khóa cache; tiền xử lý → tensor NCHW f32 `[1,3,S,S]` + mask `[1,1,S,S]`; hậu xử lý ngược; tinh chi tiết khi S > 1024; Poisson ghép; khớp nhiễu.

### 2.4 Cache & khóa
- `upstream_key(N00..NR)` = khóa P02 của đầu ra NR (thay đổi khi RAW/NR/lens profile đổi — không khi slider ≥ N05).
- Chuỗi phụ thuộc: tính một lần O(n·k) với chỉ mục R-tree ROI; 1 000 thao tác × giao trung bình ≤ 8.
- Vá `ai`: `AiResultCache` key = `(inpaint_ctx_hash, model@version)`; `inpaint_ctx_hash = blake3(upstream_key ‖ geom(op) ‖ ROI ‖ T_n ‖ key các thao tác trước có giao)`; không chứa provider (DEC-033).

### 2.5 Thay đổi cần duyệt (không sửa trong spec này)
- CHG-006 (P02): NodeId `N04R` (regex `^(N\d{2}[DNR]?|A\d{2})$`; dirty theo op: `heal.ops[k]` đổi → chỉ vùng op k và op chồng lấn phía sau; halo = bán kính vùng nguồn tối đa, P11), node kind `Mixed`; tách heal/clone khỏi `retouch.layers` (N15).
- CHG-006 (P13, REQ-P13-36/-38): section gốc `heal{ops[]}` (≤ 1000 op, 1 entry History/op), migrate v2→v3 thêm `heal` rỗng; ngân sách payload (nét remove dùng `lrs1`, chung ngân sách 2 MiB của M01).
- CHG 05_API_CONTRACTS: `ret_heal_spot`/`ret_blemish_apply.engine` → `heal_*`, `engine: auto|classic|ai`.
- CHG FR-075 nếu Legal từ chối dataset: "Inpaint bằng LaMa" → "inpaint (cổ điển; AI khi có model sạch)".

## 3. Contracts
- `contracts/heal.schema.json` (section `heal`), `contracts/heal_types.rs` (kiểu + `HealEngine`), `contracts/ipc-heal.md` (command/event/lỗi), `contracts/models.lock.m06.json` (entry inpaint `dev_only`). Kiểu TS sinh bằng `gen-contracts` (T-F04-04); entry lock hợp nhất vào `models/models.lock.json` duy nhất (DEC-001).

## 4. Chiến lược kiểm thử
- Unit (Rust, proptest): chọn nguồn, clone, Poisson (lời giải giải tích, hội tụ), NNF (tất định, số luồng), khớp nhiễu (σ), `NeutralTransform` khả nghịch.
- Golden: bộ kết cấu tổng hợp có ground truth (lỗ đục từ ảnh sạch), 30 ảnh preview vs export, tile parity 61MP.
- Integration: cache/invalidations (đếm span), gate/hạ cấp, mạng = 0, IPC/History.
- Perf: Criterion + benchmark harness P11 trên máy Tier A/B/C (BLK-007).
- Đánh giá người: protocol AC-M06-16 (mù, ngẫu nhiên thứ tự engine), ảnh từ BLK-002.

## 5. Rollout
1. Engine cổ điển (heal/clone/remove classic) sau feature flag `retouch.heal` tới khi T-M06-14 đạt golden; bật mặc định ở Beta.
2. Engine AI chỉ ở build dev (`dev_only`) cho tới khi Legal duyệt (Q2) hoặc có Track B; khi bật: `engine:auto` chọn AI cho vùng > 64×64 px, nhãn "Xóa AI" chỉ hiện khi `heal_engine_status.ai = available`.
3. Migration sidecar: tài liệu cũ không có `heal` ≡ rỗng; nếu tài liệu cũ có heal trong `retouch.layers` (chưa phát hành) → không migration (chưa có dữ liệu người dùng).

## 6. Rủi ro & spike
### 6.1 Spike
| ID | Câu hỏi | Kết quả cần | Hạn |
|---|---|---|---|
| S-M06-1 | LaMa ONNX (DFT opset 17) chạy trên DirectML? MI-GAN? (Q4) | bảng op hỗ trợ, latency ROI 512² | trước T-M06-10 |
| S-M06-2 | Poisson tuyến tính vs log trên vùng tối (Q6) | golden 20 ca, chọn | trước T-M06-03 |
| S-M06-3 | Remove cổ điển 1 000² CPU ≤ 8 s với lịch Jacobi khối cố định | số đo, ảnh hưởng chất lượng vs Gauss-Seidel | trước T-M06-05 |

### 6.2 Rủi ro triển khai
| Rủi ro | Giảm thiểu |
|---|---|
| Legal không duyệt Places2 | Engine cổ điển là mặc định; Track B (Q3) cho v1.1 |
| PatchMatch có FTO | trait `PatchMatchInpainter`, phương án exemplar ưu tiên (Criminisi 2004) |
| Vá lớn chậm trên CPU | kết quả tạm + tiến trình + hủy; giới hạn 25 % ảnh |
| Lệch preview/export | vá luôn tính ở L0 khi settled; preview chỉ là thu nhỏ vá L0 |
