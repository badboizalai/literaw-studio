---
id: CHG-0028
title: Duyệt SPEC-M01-mask-engine (đóng câu hỏi mở Q1..Q12, đồng bộ hợp đồng với code đã merge, Draft→Approved)
spec: SPEC-M01-mask-engine
status: Approved
owner: Tech Lead
---
# CHG-0028 — Duyệt SPEC-M01-mask-engine (Gate S1/S2)

> Thực hiện theo ủy quyền duyệt của chủ dự án (tiền lệ `8dd2b61` / `CHG-0001`, `CHG-0022`). Toàn bộ câu hỏi mở `Q1`…`Q12` trong `specs/features/SPEC-M01-mask-engine/spec.md` được đóng, đối chiếu với mã đã merge (`crates/literaw-core/src/params/mod.rs` — `mask_envelope`, `masks: Vec<Value>`; `tools/i18n-check`; `tools/gen-contracts`; `locales/vi.json`) và các spec `Approved` (`SPEC-P02`, `SPEC-F04`, `SPEC-P13`, `SPEC-U01`), sau đó chuyển `SPEC-M01` sang `Approved` (`spec.md` v0.2, `plan.md` v0.2, `tasks.md` `Active`). Không sửa spec `Approved` nào, không sửa `specs/README.md` hay `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md` (để đợt đồng bộ sau).

## 1. Quyết định đóng câu hỏi mở

| Câu hỏi | Quyết định | Căn cứ & tác động |
|---|---|---|
| **Q1** (kết hợp trong mask; `mask_envelope` P02) | Kết hợp **trong** mask: 1 thành phần gốc + ≤ 15 thành phần, mỗi mask một `adjust`. **Không sửa** `mask_envelope` của P02: `mask.schema.json` là phép tinh chỉnh tương thích (`additionalProperties: true` của phong bì), không thêm giá trị `type`. | Đã chốt bởi `DEC-061` (không cần DEC mới). P02 Approved ⇒ không CHG vào P02. Ghi chú 02_IMAGE_PIPELINE N14 để T-M01-16/đợt sync. |
| **Q2** (khung toạ độ) | Giữ **khung O** (sau khử méo, trước phối cảnh/crop). | `DEC-061`; thống nhất analysis space M04; P10 §8 coi dịch khi đổi profile là đúng ý. |
| **Q3** (range trên ảnh nào) | `luminance`/`color` tính trên **đầu vào N14** (đề xuất của spec/plan). | Khớp cái người dùng thấy; guide trung tính chỉ cho Auto Mask/`refine.smooth`. |
| **Q4** (raster cọ) | Vector rasterize theo level/tile, **R16Unorm** (đề xuất plan §3). | Tránh banding flow thấp; ghi chú 02_IMAGE_PIPELINE ("atlas R8 1/2 res") để đợt sync. |
| **Q5** (ngân sách nét, Gộp nét) | Cảnh báo 1,5 MiB / trần 2 MiB; Gộp nét → raster R8 zstd ≤ 2 048, hoàn tác được. Raster gộp lưu ở trường `raster` **của thành phần `brush`** (không `type: raster`), nét sau gộp tích lũy lên `A₀ = raster`. | `DEC-062`; giữ enum `type` của `mask_envelope` P02 (Q1). |
| **Q6** (bộ lọc giữ biên, FTO) | `refine.smooth` mặc định **joint bilateral** sau trait `EdgeAwareSmoother`; **không** guided filter; Auto Mask không dùng bộ lọc giữ biên (trọng số màu + hệ số gradient, REQ-M01-09). | `DEC-067`/RISK-018, nhất quán `DEC-072`. Legal vẫn rà joint bilateral trước Beta; thay hiện thực sau cùng trait nếu cần. |
| **Q7** (áp lực bút) | Spike 0,5 ngày ở T-M01-12; không có áp lực ⇒ `pressure = 1`. | Phương án thận trọng: công thức REQ-M01-08 không đổi. |
| **Q8** (`add`) | `a + b − ab` (đại số xác suất). | Đã chốt bởi `DEC-061`. |
| **Q9** (điều chỉnh nặng cục bộ) | Hàm thuần CPU/WGSL của P05/P07/P09 áp theo α; dehaze dùng airlight toàn cục 1/8 (`DEC-045`); ở `interactive` chỉ 4 mask đầu áp đủ điều chỉnh nặng, áp đủ ở `settled`/export. | Chất lượng `interactive`/`settled` đã merge (T-P02-13); con số 4 đo lại ở T-M01-15. |
| **Q10** (ranh giới overlay) | M01 sở hữu dữ liệu α R8 (`literaw://mask/…`), chế độ, nút/phím `O`; **U04 ghép** lên canvas. | Đã chốt bởi `DEC-100`; T-M01-13 bỏ shader ghép overlay. |
| **Q11** (đo 60 FPS) | Thời gian **khung hiển thị** khi vẽ (TC-PERF-MASK-001, p95 ≤ 18 ms). | Đề xuất của spec. |
| **Q12** (phím `O`/`C`) | Không xung đột: `shortcuts.default.json` (U01) — `KeyC` chỉ ở `library`, Clone ở `retouch`; `O`, `K`, `M`, `[`/`]`, `Ctrl+I` chưa dùng. | M01 đăng ký `O` ở phạm vi `edit` và `retouch`. |

## 2. Đồng bộ với mã đã merge & spec Approved

- **Event AI sẵn sàng:** `ai://mask-ready` → `job://done` với `kind = "ai.mask"` (`DEC-068`, `DEC-030`) trong spec (REQ-M01-13, AC-M01-10), `ipc-mask.md`, T-M01-07.
- **Event mới `dev://mask-state`:** F04 Approved ⇒ đăng ký vào `events.md` bằng CHG cộng thêm ở T-M01-10 (không sửa F04 ở đây).
- **i18n:** `tools/i18n-check` chỉ cho `<module>.<tool>.<leaf>` trong module `edit` ⇒ `edit.mask.adjust.*` → **`edit.mask_adjust.*`**, `edit.mask.status.*` → **`common.mask.{stroke_budget_warn, ai_pending, ai_unavailable}`** (chuỗi thường). Key hiện có `edit.mask.*` trong `locales/vi.json` khớp §6; `common.history.mask_*` khớp P13 §6 và fixture sidecar đã merge.
- **Schema/kiểu (`contracts/mask.schema.json`, `mask_types.rs`):** bỏ nhánh `type: raster`, thêm `raster` tùy chọn vào `brush` (`strokes` mặc định rỗng); tiêu đề "thay `mask_envelope`" → "tinh chỉnh tương thích". Bỏ `deny_unknown_fields` trên `Mask`/`Component` (serde không hỗ trợ cùng `flatten`; trường lạ phải giữ — REQ-M01-01/REQ-P13-04; tài liệu vẫn lưu `masks: Vec<Value>` như P02). Doc `EdgeAwareSmoother` theo Q6.
- **Cache:** "hạng mask" → nhóm ưu tiên evict "mask atlas (A04/N14)" của `NodeCache` (REQ-P02-13).
- **Bố cục crate (tasks.md/plan.md):** không có crate `literaw-pipeline`; CPU tham chiếu/node → `crates/literaw-core/src/{mask,nodes}/`; shader → `crates/literaw-gpu/shaders/{mask,local}/` + `src/nodes/`; IPC → `crates/literaw-app/src/ipc/`; golden → `literaw-testkit::golden` (T-P02-12), không có `literaw-golden`/`testdata/`. Schema sinh bằng `gen-contracts` vào `specs/features/SPEC-M01-mask-engine/contracts/mask.schema.json` (như P02).
- **Mã lỗi/protocol:** `E_INVALID_ARG`, `E_NOT_FOUND`, `E_SIDECAR_NEWER`, `E_SIDECAR_LOCKED` có trong F04 `error-codes.json`; `literaw://mask/{sessionId}/{maskId}?v=` có trong F04 `binary-frames.md` §4.
- **tasks.md:** mọi task có Depends (id tồn tại: T-P02-01/02/10, T-P05-16, T-P10-08, T-P13-10, T-F04-04, T-M04-08/09), Files, Routing, Test trước, `Trạng thái: Todo`.

## 3. Còn mở / rủi ro (không chặn Approved)

- Joint bilateral (Q6) vẫn cần Legal rà trong RISK-018 trước Beta.
- Ghi chú 02_IMAGE_PIPELINE N14 (Q1, Q4) và đăng ký `dev://mask-state` vào F04 để đợt sync/CHG sau.
- T-M01-06 phụ thuộc T-M04-08 (WGSL guided filter của M04, cũng trong RISK-018) để có guide trung tính; nếu M04 đổi hướng FTO, xem lại phụ thuộc.
