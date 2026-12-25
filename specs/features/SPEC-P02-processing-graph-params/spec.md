---
id: SPEC-P02
title: Processing graph, parameter model (versioned, serde+schemars), node cache & invalidation, cancellation
status: Approved
version: 0.5
owner: Tech Lead (A/R) · Imaging Lead (C) · Frontend Lead (C)
refs:
  fr: [FR-031, FR-032, FR-150, FR-151, FR-178, FR-119]
  us: [US-023, US-103, US-100, US-106, US-039]
  nfr: [NFR-004, NFR-005, NFR-016, NFR-017, NFR-018, NFR-019]
  adr: [ADR-001, ADR-005, ADR-007]
---
# SPEC-P02 — Processing graph, parameter model, node cache, invalidation, cancellation

> Thuật ngữ: Concept Clarity §2 (Develop, **Tham số** — "Preset = tập tham số", Preview vs Export, Non-destructive). Hiến chương Điều 1.1, 3.x (ngân sách), 6.1 (tooltip 4 trường), 12.1. Kiến trúc: `02_IMAGE_PIPELINE` §2–5 (N00–N20, shader fusion, pyramid, node cache), `01_ARCHITECTURE_OVERVIEW` §5 (luồng/thread), `06_DATA_MODEL_FORMATS` §1 (params trong sidecar). IPC: SPEC-F04 (`dev_set_params` JsonMergePatch, `paramsVersion`, event phiên).

## 1. Bối cảnh & mục tiêu
Mọi slider, preset, mask, retouch, undo đều là **thay đổi tham số** trên một đồ thị xử lý cố định. Để đạt "kéo slider ≤ 33 ms" (NFR-004) trên máy tầm trung và "quay lại bước History ≤ 100 ms" (FR-151), hệ thống cần:
1. **Mô hình tham số duy nhất** `DevelopParams` — Rust là nguồn (serde + schemars) → JSON Schema 2020-12 + TS + danh mục slider/tooltip (CLAUDE.md, 03_REPO_LAYOUT).
2. **Đồ thị node tĩnh** N00–N20 (+ N04N, N04R, N10D, nút phụ A01–A04) + `PathToNodeMap` sinh từ metadata schema → biết chính xác node nào bẩn khi một path đổi.
3. **Node cache** content-addressed (key blake3) → đổi slider chỉ tính lại từ node bẩn; undo/redo trúng cache.
4. **RenderScheduler** latest-wins + hủy hợp tác + 2 mức chất lượng (interactive/settled).
P02 là **khung**; thuật toán từng node thuộc P03–P10, M01, R0x; GPU executor thuộc F02/P11.

## 2. Phạm vi
- Trong phạm vi:
  - `DevelopParams` (sections: `wb, profile, exposure, tone, curve, presence, hsl, vibrance, saturation, grading, look, denoise, sharpen, lens, geometry, effects, demosaic, ai`, khung `masks`, `retouch`, `heal`) với default, neutral, range, step, unit, node, i18n key, tier, quy tắc Amount (`x-literaw`).
  - `PARAMS_SCHEMA_VERSION` + xuất `params.schema.json` (2020-12) và kiểm CI "bản sinh == bản commit".
  - Biểu diễn **sparse** (bỏ giá trị = default), canonical serialization, `params_hash`.
  - `ParamStore`: áp JsonMergePatch (RFC 7396), validate, diff → `ParamChange` (changed paths, before/after) cho P13 History.
  - `EditSession` + `paramsVersion` (bộ đếm revision) + command `dev_get_params`, `dev_set_params`, `dev_reset_params`; event `dev://params-changed`, `dev://render-state`, `dev://degraded` (SPEC-F04).
  - `NodeRegistry` (N00–N20 trừ N03 bỏ trống, cộng N04N, N04R, N10D và nút phụ A01–A04 phân tích AI/mask: id, kind, cache class, halo, impl_version, sections), `PipelineGraph` (DAG, phát hiện vòng), `PathToNodeMap`, dirty propagation.
  - `NodeCache` (LRU theo bytes, ngân sách, ưu tiên, content-addressed), cache key.
  - `RenderScheduler`: generation, latest-wins, `CancellationToken`, chất lượng `interactive`/`settled` (settle 120 ms), chọn level pyramid (giao diện với P11), degrade khi thiếu bộ nhớ.
  - `CpuReferenceExecutor` (khung + node mock) phục vụ test xác định và golden của các spec node.
  - Quy tắc dirty/cache/key riêng cho nút phụ A01–A04 (cache mask AI theo hash ảnh + model@version — DEC-033) và hợp đồng cổng `AiCachePort` (CHG-001); vị trí giai đoạn H (highlight) trong N04 (CHG-003); vị trí N04N/N04R/N10D, TCA ở N17 (CHG-005, CHG-006); kiểu Amount `x-literaw.amount` và `look.skin_protect_scope` (CHG-007).
- **Ngoài phạm vi (Out of scope):**
  - Thuật toán node (demosaic P03, AI mask M03/M04, heal M06, màu P04, tone P05–P07, LUT P08, detail P09, optics/geometry P10, mask M01, retouch R0x, effects L0x).
  - GPU executor, shader fusion, preview pyramid/tile/VRAM chi tiết (F02, P11); export settings N18–N20 (P12 — không thuộc `DevelopParams`).
  - History/undo/snapshot/autosave/sidecar (P13 — P02 chỉ phát `ParamChange`).
  - Preset Amount scaling engine (L0x/IMP-IO-008) — P02 chỉ cung cấp metadata `x-literaw.amount`.
  - Đồ thị do người dùng tự nối (không có node editor).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-P02-01 | Ubiquitous | `DevelopParams` SHALL được định nghĩa bằng Rust (`literaw-core::params`) với `serde` + `schemars`; JSON Schema 2020-12 (`params.schema.json`), kiểu TS và danh mục slider SHALL được **sinh** từ đó; CI SHALL fail nếu bản sinh khác bản commit. | CLAUDE.md, 03_REPO_LAYOUT, IMP-FND-007 |
| REQ-P02-02 | Ubiquitous | Mỗi tham số lá SHALL khai báo trong schema: `type`, `default`, `minimum/maximum` (số) hoặc `enum`, và `x-literaw` gồm `node`, `neutral`, `step`, `unit`, `i18n` (tool-leaf 4 trường), `tier` (`oneclick\|basic\|advanced`), `amount` (một trong các kiểu của REQ-P02-42). | Constitution 6.1, FR-031, FR-119, CHG-007 |
| REQ-P02-03 | Ubiquitous | Schema SHALL mang `PARAMS_SCHEMA_VERSION` (u32, bắt đầu 1; hiện hành **2** — bump đồng bộ `$id` `…/params/2.json` khi thêm section `ai`/`heal`, CHG-001/-002/-006) trong `$id` (`…/params/<v>.json`); thay đổi phá vỡ SHALL tăng version và cung cấp migration (thực thi trong chuỗi migration sidecar của P13). | 06_DATA_MODEL §1.3, NFR-066, CHG-002 |
| REQ-P02-04 | Ubiquitous | Biểu diễn lưu trữ SHALL là **sparse**: trường bằng default theo loại nguồn (RAW/RGB) bị bỏ; nạp SHALL điền default; `serialize(deserialize(x))` SHALL ổn định (idempotent). | 06_DATA_MODEL §1.2 |
| REQ-P02-05 | Ubiquitous | `params_hash(section)` SHALL tính trên canonical form (key sắp xếp, `-0.0→0.0`, số thực f32 làm tròn tới `step/1000`, NaN/Inf bị từ chối khi validate) bằng blake3; cùng giá trị ngữ nghĩa SHALL cho cùng hash. | TC-UNIT-PIPE-007 |
| REQ-P02-06 | Event | WHEN nhận `dev_set_params{sessionId, patch, label?, coalesceKey?}`, `EditSession` SHALL áp JsonMergePatch (RFC 7396; `null` = về default) lên params, validate toàn bộ, và nếu hợp lệ: tăng `paramsVersion` đúng 1, phát `ParamChange` cho History (P13), phát `dev://params-changed{sessionId, version, source}`, yêu cầu render. | 05_API_CONTRACTS, REQ-F04-07 |
| REQ-P02-07 | Unwanted | IF patch có path không tồn tại, sai kiểu, ngoài khoảng, NaN/Inf, hoặc vượt giới hạn cấu trúc (curve > 16 điểm, masks > 32) THEN `EditSession` SHALL từ chối **toàn bộ** patch (nguyên tử), không đổi `paramsVersion`, trả `E_INVALID_ARG{path, expected, min, max}`. | FR-032, TC-INT-IPC-003 |
| REQ-P02-08 | Event | WHEN `dev_reset_params{scope:'all'\|'section', path?}`, hệ thống SHALL đặt các path tương ứng về default (FR-031/FR-155) như một patch thường (có History, có `paramsVersion`). | FR-031, FR-155 |
| REQ-P02-09 | Ubiquitous | `NodeRegistry` SHALL khai báo tĩnh N00–N20 (02_IMAGE_PIPELINE §3; mã N03 bỏ trống — REQ-P02-38), cộng N04N, N04R, N10D và nút phụ A01–A05 (REQ-P02-23) với `impl_version`, `cache_class` (`none\|normal\|high`), `halo(scale)`, section tham số; `PipelineGraph` SHALL là DAG, kiểm vòng lúc khởi tạo (Err(Cycle)) gồm cả cạnh A*. | 02_PIPELINE §2–3, TC-UNIT-PIPE-006, CHG-001, CHG-005 |
| REQ-P02-10 | Ubiquitous | `PathToNodeMap` SHALL được sinh từ `x-literaw.node` của schema (không viết tay) và ánh xạ mọi path lá tới đúng 1 node; test SHALL fail nếu có path chưa ánh xạ. `/exposure/hl_reconstruct` → **N04** (mọi path khác của `exposure.*` → N07); `/lens/ca*` → N17; `/denoise/*` → N04N; `/heal/*` → N04R. | 02_PIPELINE §5, CHG-003, CHG-005, CHG-006 |
| REQ-P02-11 | Event | WHEN một patch đổi tập path P, hệ thống SHALL đánh dấu bẩn node `n(p)` với mọi p ∈ P và lan truyền tới mọi node hạ nguồn; node thượng nguồn SHALL giữ cache hợp lệ. Node A01–A03 chỉ bị dirty bởi path thuộc sections của chúng (REQ-P02-25); dirty A02 lan tới A03, A04, N14, N15; dirty N14/N15 SHALL không lan ngược tới A*. `exposure.hl_reconstruct` đổi → dirty N04 trở xuống (REQ-P02-36). `heal.ops[k]` đổi → chỉ vùng của op k và các op chồng lấn phía sau (REQ-P02-40). | TC-UNIT-PIPE-001, -002, TC-INT-PIPE-013, CHG-001, CHG-003, CHG-006 |
| REQ-P02-12 | Ubiquitous | Cache key của output node SHALL = blake3(`node_id` ‖ `impl_version` ‖ `params_hash(sections của node, hỗ trợ section con — REQ-P02-34)` ‖ key input ‖ `roi` ‖ `level` ‖ `quality` ‖ `ctx`), trong đó `ctx` = {source `fast_hash`, decoder version, working space id, adapter class (gpu/cpu)}; hai trạng thái params giống nhau SHALL cho cùng key (undo/redo trúng cache). N-node giữ nguyên `ctx`; N04 nối thêm key ext (REQ-P02-35); A01–A03 dùng key REQ-P02-26 (không có `working space id`, `adapter class`); `A04` kế thừa key A03 + `(class, face_idx, level, roi)`. | 02_PIPELINE §5, FR-151, CHG-001, CHG-003 |
| REQ-P02-13 | Ubiquitous | `NodeCache` SHALL giới hạn theo bytes: GPU = `min(0.45·VRAM, 1,5 GB)` (iGPU/bộ nhớ chia sẻ: `min(0.25·RAM_khả_dụng, 1 GB)`), CPU = 512 MB; evict LRU có trọng số ưu tiên (base N04–N06 > N08 > mask atlas (A04/N14) > khác; level lớn trước); entry `A02/A03` RAM-side đứng sau mask atlas và vẫn có bản trên đĩa. | 02_PIPELINE §5, NFR-016/017/018, TC-UNIT-PIPE-003, CHG-001 |
| REQ-P02-14 | Event | WHEN có yêu cầu render mới cho session trong khi generation cũ đang chạy, `RenderScheduler` SHALL hủy generation cũ (CancellationToken) và chạy generation mới (latest-wins); số render bắt đầu SHALL ≤ số patch và frame cuối SHALL luôn phản ánh patch cuối. | TC-INT-IPC-006, REQ-F04-18 |
| REQ-P02-15 | Ubiquitous | Node executor SHALL kiểm token hủy ở biên mỗi pass/tile; độ trễ hủy SHALL ≤ 1 pass (≤ 16 ms ở level interactive) và job export/batch hủy ≤ 200 ms. | TC-INT-IPC-007, IMP-PIPE-005 |
| REQ-P02-16 | State | WHILE người dùng đang kéo (patch đến < 120 ms trước), scheduler SHALL render chất lượng `interactive` (level pyramid +1, demosaic nhanh); WHEN không có patch mới trong 120 ms, scheduler SHALL render `settled` (level theo zoom, thuật toán đầy đủ) và phát `dev://render-state` tương ứng. | 02_PIPELINE §4, FR-178 |
| REQ-P02-17 | Unwanted | IF cấp phát cache/texture thất bại (OOM, VRAM) THEN scheduler SHALL evict và thử lại 1 lần, rồi giảm level/tile; nếu vẫn lỗi SHALL chuyển CPU executor cho generation đó, phát `dev://degraded{reason}` và không crash. | TC-INT-PIPE-015, Constitution 12.1 |
| REQ-P02-18 | Ubiquitous | Với cùng `RawImage`, params, adapter và phiên bản, kết quả render của mọi node **không AI** (N00–N20, N04N, N04R, N10D) SHALL bit-identical giữa 2 lần chạy (thứ tự rayon/tile không ảnh hưởng); A02/A03 chịu DEC-033 (IoU ≥ 0,98 giữa provider, tất định trong cùng provider/phiên bản). | TC-INT-PIPE-012, DEC-033, CHG-001 |
| REQ-P02-19 | Ubiquitous | Mỗi lần chạy node SHALL tạo span `node{id, level, cache=hit\|miss, ms}` (SPEC-F06) để đếm dispatch. | TC-INT-PIPE-013, REQ-F06-16 |
| REQ-P02-20 | Ubiquitous | Bộ nhớ `EditSession` (params + store, không tính cache ảnh) SHALL ≤ 1 MB; mở/đóng 500 session SHALL không tăng RSS > 5%. | NFR-019 |
| REQ-P02-21 | Ubiquitous | Hệ thống SHALL xuất danh mục slider `ParamMeta[]` (path, default, neutral, min, max, step, unit, i18n, tier) qua `dev_param_catalog` để UI dựng control, reset double-click và tooltip TT-07. | FR-031, FR-032, SPEC-F05 |
| REQ-P02-22 | Optional | WHERE nguồn là ảnh RGB (không RAW), section `demosaic` và trường chỉ-RAW (`exposure.hl_reconstruct`, `denoise` default) SHALL dùng default RGB (`x-literaw.default_rgb`) và node N00–N04 SHALL được thay bởi node nạp RGB; giai đoạn H không tồn tại (N04 bị thay): `exposure.hl_reconstruct` SHALL bị ẩn khỏi catalog (`dev_param_catalog`) và bỏ qua khi validate patch (giữ default RGB = `off`). A01 SHALL lấy ảnh từ node nạp RGB; A02–A04 giữ nguyên; N04N/N04R chạy trên ảnh đã nạp (REQ-P02-39). | FR-002, CHG-001, CHG-003 |
| REQ-P02-23 | Ubiquitous | `NodeRegistry` SHALL khai báo thêm năm node phụ (A05 theo DEC-070, DEC-156), nằm ngoài chuỗi pixel N00→N18, kết nối như sau (bảng dưới). `NodeId` SHALL là chuỗi hợp lệ `^(N\d{2}[DNR]?\|A\d{2})$` (gồm N04N, N04R, N10D, A01…). Bảng node A01–A05 ngay dưới bảng yêu cầu. | DEC-034, CHG-001, DEC-156 |
| REQ-P02-24 | Ubiquitous | N14 (Local adjustments) và N15 (Retouch layers) SHALL có thêm cạnh input từ `A04` (qua A03/A02). Cạnh này là cạnh **dữ liệu phụ** (mask atlas); `PipelineGraph` SHALL vẫn là DAG, kiểm vòng gồm cả cạnh A*. Thứ tự topo preview: …N13 → {A01 → A02 → A03 → A05 → A04} → N14 → N15 → …; A01–A03 SHALL chạy bất đồng bộ nền (không chặn frame), A04 SHALL chạy theo level/tile của lần render. | CHG-001 |
| REQ-P02-25 | Ubiquitous | `PathToNodeMap` SHALL ánh xạ `/ai/face/*` → A02 và `/ai/parsing/*` → A03; `/geometry/orientation` và `/lens/profile` SHALL **dirty thêm A01** (cùng node hiện có N02/N17). Mọi path khác SHALL không dirty A01–A04: đổi exposure/WB/HSL/LUT/curve/crop không được làm A02/A03 chạy lại (span `node{id:"A03"}` = 0). | CHG-001, NFR-004 |
| REQ-P02-26 | Ubiquitous | Cache key của A01–A03 SHALL = blake3(`node_id` ‖ `impl_version` ‖ `params_hash(sections)` ‖ `analysis_ctx_hash` ‖ `model_id@version`[] ‖ `provider_class`?) với `analysis_ctx_hash` = blake3(`source.fast_hash` ‖ `orientation` ‖ `lens_profile_hash` ‖ `L_A` ‖ `A01.impl_version`) — **độc lập `DevelopParams` sáng tạo** và **độc lập working space**. Key bền trên đĩa (`AiResultCache`, M02) SHALL = `(hash ảnh, model@version)` theo DEC-033, trong đó "hash ảnh" = `analysis_ctx_hash` và `model@version` lấy từ `models.lock` (M02). `provider_class` (GPU/CPU) SHALL **không** nằm trong key đĩa (kết quả hoán đổi giữa provider, IoU ≥ 0,98); nó chỉ được ghi vào metadata entry để chẩn đoán. | DEC-033, CHG-001 |
| REQ-P02-27 | State | WHILE một `models.lock` mới đổi `model@version` của bất kỳ model nào A02/A03 dùng, hệ thống SHALL coi entry cache đĩa cũ là miss có chủ đích (không xóa, tuân LRU/TTL của M02); kết quả mới SHALL ghi entry mới; sidecar tham chiếu SHALL cập nhật `maskset_hash` (CHG-002) khi lưu lần sau. | DEC-033, CHG-001, CHG-002 |
| REQ-P02-28 | Ubiquitous | `AiResultCache` SHALL do M02 sở hữu; P02 chỉ gọi qua trait `AiCachePort::{get(key), put(key, bytes)}`. Entry SHALL không chứa ảnh nguồn, đường dẫn tuyệt đối, hoặc dữ liệu định danh (tuân quyền riêng tư M02); đọc entry hỏng SHALL trả cache miss, không panic (fuzz theo T-M04-09). | CHG-001 |
| REQ-P02-29 | Event | WHEN A02/A03 cần model và VRAM đang vượt ngân sách, `RenderScheduler` SHALL ủy quyền cho scheduler M02 (nạp tuần tự, giải phóng LRU — DEC-035) và `NodeCache` GPU SHALL giảm ngân sách tương ứng thay vì cộng dồn; tổng VRAM (cache node + model AI) SHALL ≤ NFR-018. Model kém ưu tiên SHALL chạy CPU; node SHALL phát `dev://degraded{reason:"ai_cpu_fallback"}` khi chuyển CPU. | DEC-035, NFR-018, CHG-001 |
| REQ-P02-30 | Ubiquitous | A01–A03 SHALL chạy trên **worker nền** theo `RenderRequest` kiểu `Analysis`, độc lập generation render ảnh: kéo slider (generation mới) SHALL không hủy phân tích đang chạy (khác N-node); hủy chỉ khi đổi `analysis_ctx_hash` (xoay/lens profile) hoặc đóng ảnh. Kết quả SHALL phát `ai://mask-ready` (M04) / dùng `job://progress` (F04); khi chưa sẵn sàng, N14/N15 SHALL dùng mask rỗng + trạng thái "đang phân tích" (không chặn frame). | CHG-001, NFR-004 |
| REQ-P02-31 | Ubiquitous | Section `ai` SHALL được thêm vào `DevelopParams` với `x-literaw.node` = A02/A03: `ai.face{group_mode: bool=false, max_landmark_faces: u8=16 (1..32)}`, `ai.parsing{max_parse_faces: u8=8 (1..16), capability: enum[auto, full, lite]=auto}`; là thay đổi **cộng thêm** nên **không** tăng `PARAMS_SCHEMA_VERSION` riêng — cùng bump v2 của CHG-002 (REQ-P02-03). | CHG-001, CHG-002 |
| REQ-P02-32 | Ubiquitous | Span `node{id, level, cache=hit\|miss, ms}` (REQ-P02-19) SHALL áp cho A01–A04; thêm trường `model` cho A02/A03 để đếm suy luận. | CHG-001 |
| REQ-P02-33 | Ubiquitous | Giai đoạn **H (highlight reconstruction)** SHALL thuộc node **N04**, chạy **sau** thuật toán demosaic và **trước** khi N04 phát output `RGBA16Float` camera-native linear; nó SHALL dùng mặt nạ clip theo kênh (kênh A của N04) và hệ số cân bằng as-shot; thuật toán thuộc SPEC-P05 qua trait `HighlightStage` (P03 gọi), P02 chỉ định nghĩa vị trí, section tham số, và key. | DEC-036, CHG-003 |
| REQ-P02-34 | Ubiquitous | N04 SHALL đọc thêm section con `exposure.hl_reconstruct` (một trường), nên `sections(N04)` = `["demosaic", "exposure.hl_reconstruct"]`; **N07** SHALL đọc `exposure.*` **trừ** `hl_reconstruct` (`sections(N07)` = `["exposure"]` với `hl_reconstruct` loại khỏi hash). `params_hash(sections)` của hai node SHALL tính trên tập trường tương ứng (hỗ trợ section con theo path). | CHG-003 |
| REQ-P02-35 | Ubiquitous | Cache key N04 SHALL = blake3(`node_id` ‖ `impl_version` ‖ `params_hash(demosaic)` ‖ `hl_mode` (u8: off=0, clip=1, opposed=2) ‖ `HighlightStage.impl_version` ‖ key input ‖ `roi` ‖ `level` ‖ `quality` ‖ `ctx`) — `hl_mode` và `HighlightStage.impl_version` SHALL là một phần "key ext" mà P03 nối vào (`demosaic_types.rs`). Khi `hl_mode = off`, `HighlightStage.impl_version` SHALL **không** vào key (đổi thuật toán `opposed` không làm miss cache khi đang `off`). | DEC-036, CHG-003 |
| REQ-P02-36 | Event | WHEN `exposure.hl_reconstruct` đổi, hệ thống SHALL đánh dấu bẩn **N04** (và mọi node hạ nguồn N04N…N18), SHALL **không** coi N07 là nguồn bẩn riêng; pyramid dựng sau N04 SHALL được dựng lại. WHEN chỉ `exposure.ev` (hoặc trường khác của `exposure.*`) đổi, N04 SHALL trúng cache (không chạy lại giai đoạn H). | TC-UNIT-PIPE-022, TC-INT-PIPE-021, CHG-003 |
| REQ-P02-37 | Ubiquitous | Giai đoạn H SHALL dùng **một** bản thuật toán duy nhất của P05 cho mọi `Quality` (`interactive` và `settled`) — không có bản H "nhanh" (DEC-157); `Quality` chỉ ảnh hưởng demosaic của N04 (REQ-P02-16) và `HighlightStage.impl_version` vào key theo REQ-P02-35. | CHG-003, DEC-157 |
| REQ-P02-38 | Event | WHEN chỉ tham số `denoise.*` đổi, N04 SHALL trúng cache và chỉ **N04N** (Denoise cổ điển, đứng **sau N04, trước N05**, cache high theo tầng pyramid, halo 126, chủ P09) trở xuống được tính lại. Mã N03 (denoise trước demosaic) bị **bỏ**, giữ trống, không tái dùng. | DEC-054, CHG-005, CHG-0058 |
| REQ-P02-39 | Ubiquitous | Với nguồn RGB (không RAW), N04N SHALL chạy trên ảnh đã nạp (sau node nạp RGB, trước N05) với mô hình nhiễu ước lượng từ ảnh. | DEC-054, CHG-005 |
| REQ-P02-40 | Ubiquitous | Node **N04R Heal/Clone/Remove** SHALL nằm sau N04N và trước N05; đọc section `heal.ops[]`; cache high theo từng op với khoá nối chuỗi qua các op chồng lấn phía trước (M06). | DEC-063, CHG-006 |
| REQ-P02-41 | Event | WHEN chỉ tham số develop từ N05 trở xuống đổi, N04R SHALL trúng cache. | DEC-063, CHG-006 |
| REQ-P02-42 | Ubiquitous | `x-literaw.amount` SHALL nhận một trong `lerp`, `lerp_mired`, `lerp_points`, `lerp_polar`, `scale`, `discrete`; schema cũ có `none` SHALL đọc như `discrete` (alias đọc), và ghi ra `discrete`. `/wb/temp_k` SHALL dùng `lerp_mired` (đồng bộ REQ-P05-22). | DEC-092, DEC-059, CHG-007 |
| REQ-P02-43 | Ubiquitous | `look.skin_protect_scope` SHALL ∈ {`lut`, `color_stack`}, mặc định `lut`; thiếu trường ⇒ `lut`. N13 với `color_stack` phụ thuộc đầu vào N11 (dirty từ N11); cache key N13 SHALL gồm `skin_protect_scope` (thuật toán thuộc SPEC-P08, REQ-P08-30). | DEC-092, CHG-007 |

**Nút phụ A01–A05 (REQ-P02-23)** — nằm ngoài chuỗi pixel chính, chỉ cấp input mask cho N14/N15:

| Node | Kind | Inputs | Sections hash | Cache | Ghi chú |
|---|---|---|---|---|---|
| `A01` AnalysisImage | Mixed | source pyramid (P11) | `geometry.orientation`, `lens.profile` (id/profile, không slider %) | normal | sRGB8, cạnh dài L_A = 2048, tự chuẩn hóa phơi sáng; độc lập tham số sáng tạo (M03 plan §2.2) |
| `A02` FaceAnalysis | Ai | A01 | `ai.face` (`group_mode`, ngưỡng, `max_landmark_faces`) | high + `AiResultCache` đĩa | output `FaceSet` (M03) |
| `A03` PersonParsing | Ai | A01, A02 | `ai.parsing` (`max_parse_faces`, capability ép) | high + `AiResultCache` đĩa | output `MaskSet` ở độ phân giải mask (M04) |
| `A04` MaskRefine | Gpu | A03 + guide nguồn ở level/tile (biến đổi trung tính của A01) | — (không có section; key theo `(class, face_idx, level, roi)`) | none (a,b cache theo key A03) | output R8 tile cho N14/N15 (`mask_at`) |
| `A05` SceneSegmentation | Ai (model) / Mixed (cổ điển) | A01 (+ A02 khi task dùng mặt) | — (không có section develop; key gồm `options_hash` của `mask_ai_generate` + `faceset_hash?`) | high + `AiResultCache` đĩa | output `MaskSet` lớp toàn cục `person`/`subject`/`sky`, upsample qua A04; key, chạy nền và bất biến với tham số sáng tạo như A01–A03 (REQ-P02-26, -30); thuật toán thuộc SPEC-M05 (REQ-M05-07) — DEC-156 |

## 4. Tiêu chí chấp nhận
- **AC-P02-01** (REQ-P02-01, -02, -03) — Given workspace, When `cargo run -p gen-contracts`, Then `params.schema.json` hợp lệ Draft 2020-12, mọi lá có `default` + (`minimum,maximum` hoặc `enum`) + `x-literaw.{node,neutral,i18n,tier,amount}`; `git diff --exit-code` sạch.
  - Kiểm chứng: TC-UNIT-PARAM-001, TC-INT-IPC-002
- **AC-P02-02** (REQ-P02-02) — Given mọi `x-literaw.i18n` ≠ null, When chạy `i18n:check` (F05), Then key tồn tại đủ 4 trường vi/en; key còn thiếu nằm trong `contracts/path-to-node.md §3` (danh sách chờ) và CI cảnh báo.
  - Kiểm chứng: TC-UNIT-PARAM-002
- **AC-P02-03** (REQ-P02-04) — Given proptest 10 000 `DevelopParams` ngẫu nhiên hợp lệ, When `load(save(p))`, Then bằng `p`; `save(default)` = `{}`; `save` không chứa trường bằng default.
  - Kiểm chứng: TC-UNIT-PARAM-003
- **AC-P02-04** (REQ-P02-05) — Given cặp params chỉ khác `0.0/-0.0`, thứ tự key, hoặc chênh < step/1000, When hash, Then bằng nhau; Given khác 1 step, Then khác.
  - Kiểm chứng: TC-UNIT-PIPE-007
- **AC-P02-05** (REQ-P02-06, -07) — Given session version 7, When patch `{"tone":{"shadows":25}}`, Then version 8, có 1 `ParamChange{paths:["/tone/shadows"]}` và 1 event; When patch `{"tone":{"shadows":250,"highlights":10}}`, Then `E_INVALID_ARG{path:"/tone/shadows",min:-100,max:100}`, version vẫn 8, highlights không đổi.
  - Kiểm chứng: TC-UNIT-PARAM-004, TC-INT-IPC-003
- **AC-P02-06** (REQ-P02-08) — Given params đã chỉnh 5 section, When reset section `tone`, Then chỉ `tone` về default; When reset all, Then `save()` = `{}`; cả hai tạo `ParamChange` có `source:"reset"`.
  - Kiểm chứng: TC-UNIT-PARAM-005
- **AC-P02-07** (REQ-P02-09, -10, -23, -24) — Given registry, When khởi tạo graph, Then DAG không vòng, thứ tự topo = N00 → N01 → N02 → N04 → [pyramid] → N04N(L) → N04R(L) → N05 → … → N10 → N10D → N11 → … → N13 → {A01 → A02 → A03 → A05 → A04} → N14 → N15 → N16 → N17 → N18 (N03 vắng; pyramid dựng ngay sau N04, N04N/N04R chạy ở level L của request — DEC-152); graph có cạnh giả tạo vòng (gồm A04→N14→…→A01) → `Err(Cycle)`; mọi path lá của schema có node.
  - Kiểm chứng: TC-UNIT-PIPE-006, TC-UNIT-PIPE-008
- **AC-P02-08** (REQ-P02-11, -12, -19, -34, -36) — Given render xong, When đổi `tone.shadows`, Then N00–N07 cache hit, N08…N20 chạy (đếm span `node`); When đổi `geometry.crop`, Then không tính lại N04 (demosaic). When đổi `exposure.ev`, Then N00–N06 và N04 hit (span `node{id:"N04"}` cache=hit), chỉ N07 trở xuống chạy; When đổi `exposure.hl_reconstruct`, Then N04 miss rồi mọi node hạ nguồn. A01–A04 không có span khi đổi tone/exposure/WB/HSL/LUT; đổi `geometry.orientation` → chạy lại A01–A04.
  - Kiểm chứng: TC-UNIT-PIPE-001, TC-UNIT-PIPE-002, TC-INT-PIPE-013, TC-INT-PIPE-021
- **AC-P02-09** (REQ-P02-12) — Given chuỗi patch A→B→A, When render ở A lần 2, Then mọi node trúng cache (0 dispatch) nếu chưa evict; proptest: key bằng nhau ⟺ (params node + input + ctx) bằng nhau.
  - Kiểm chứng: TC-UNIT-PIPE-009
- **AC-P02-10** (REQ-P02-13) — Given ngân sách 256 MB và chèn 1 GB entry ngẫu nhiên có ưu tiên, When kết thúc, Then tổng ≤ 256 MB mọi thời điểm, entry base N04–N06 level L2 còn khi entry thấp hơn bị evict trước.
  - Kiểm chứng: TC-UNIT-PIPE-003
- **AC-P02-11** (REQ-P02-14) — Given 1 000 patch trong 1 s (giả lập slider 1 kHz), When kết thúc, Then số render bắt đầu ≤ số frame (60) + 1, frame cuối có `version` = version patch cuối.
  - Kiểm chứng: TC-INT-IPC-006, TC-UNIT-PIPE-010
- **AC-P02-12** (REQ-P02-15) — Given render settled 24MP CPU executor đang chạy, When hủy, Then dừng ≤ 1 pass (≤ 16 ms ở L3; đo); job export mô phỏng hủy ≤ 200 ms.
  - Kiểm chứng: TC-INT-IPC-007, TC-UNIT-PIPE-011
- **AC-P02-13** (REQ-P02-16) — Given chuỗi patch cách nhau 30 ms rồi dừng, When quan sát `dev://render-state`, Then các frame trong chuỗi có `quality=interactive`, frame cuối `settled` xuất hiện 120 ± 20 ms sau patch cuối.
  - Kiểm chứng: TC-UNIT-PIPE-012
- **AC-P02-14** (REQ-P02-17) — Given allocator cache giả lập thất bại, When render, Then có frame (CPU hoặc level thấp hơn), event `dev://degraded{reason:"low_memory"}`, không panic.
  - Kiểm chứng: TC-INT-PIPE-015
- **AC-P02-15** (REQ-P02-18) — Given CPU reference executor + node mock, When render 2 lần (rayon 1 và 8 luồng), Then hash output bằng nhau.
  - Kiểm chứng: TC-INT-PIPE-012
- **AC-P02-16** (REQ-P02-20) — Given 500 lần mở/đóng session (mosaic giả 24MP), When đo RSS, Then tăng < 5%; `size_of` params + store ≤ 1 MB.
  - Kiểm chứng: TC-PERF-PIPE-003
- **AC-P02-17** (REQ-P02-21) — Given `dev_param_catalog`, When UI dựng slider `edit.basic.exposure`, Then min −5, max 5, step 0.01, default 0, đơn vị "EV", key tooltip tồn tại.
  - Kiểm chứng: TC-UNIT-PARAM-006
- **AC-P02-18** (REQ-P02-06, NFR-004) — Given Tier B, When 1 patch slider, Then chi phí core (nhận IPC → validate → hash → dirty → enqueue render) ≤ 1 ms p95; hash toàn bộ params ≤ 50 µs.
  - Kiểm chứng: TC-PERF-PIPE-001
- **AC-P02-19** (REQ-P02-22, -39) — Given ảnh JPEG, When mở session, Then graph không có N00–N04 RAW, `demosaic` và `exposure.hl_reconstruct` không có trong catalog (patch chứa nó bị bỏ qua), default RGB áp dụng, N04N/N04R chạy trên ảnh đã nạp.
  - Kiểm chứng: TC-UNIT-PIPE-013
- **AC-P02-20** (REQ-P02-23, -24, -25, -26, -30, -31, -32) — Given graph có A01–A04, When kéo slider `tone.shadows` 50 lần, Then span `node{id:"A03"}` = 0 và phân tích đang chạy không bị hủy; When đổi `geometry.orientation`, Then A01–A04 chạy lại; proptest: key A01–A03 bằng nhau ⟺ (`analysis_ctx` + `model@version` + options) bằng nhau, và không phụ thuộc working space/adapter/`provider_class`; khi A03 chưa xong N14/N15 dùng mask rỗng, frame không bị chặn.
  - Kiểm chứng: TC-UNIT-PIPE-020, TC-UNIT-PIPE-021, TC-INT-PIPE-020, TC-UNIT-PIPE-009 (mở rộng)
- **AC-P02-21** (REQ-P02-27, -28, -29) — Given `models.lock` đổi `model@version`, When mở lại ảnh, Then entry đĩa cũ là miss (không bị xóa) và entry mới được ghi; entry hỏng → miss không panic; khi VRAM vượt ngân sách, A02/A03 chạy CPU kèm `dev://degraded{reason:"ai_cpu_fallback"}` và tổng VRAM (cache node + model AI) ≤ NFR-018.
  - Kiểm chứng: TC-UNIT-PIPE-021, TC-INT-PIPE-015 (mở rộng), fuzz T-M04-09
- **AC-P02-22** (REQ-P02-33, -35, -36, -37) — Given nguồn RAW, When đổi `exposure.hl_reconstruct`, Then dirty N04 chứ không dirty N07 riêng; key N04 đổi theo `hl_mode`; khi `hl_mode=off` đổi `HighlightStage.impl_version` không làm miss N04; `interactive` và `settled` với `opposed` cho cùng output giai đoạn H (một bản duy nhất — DEC-157).
  - Kiểm chứng: TC-UNIT-PIPE-022, TC-INT-PIPE-021, TC-UNIT-PIPE-009 (mở rộng)
- **AC-P02-23** (REQ-P02-38, -40, -41, -10) — Given nguồn RAW, When chỉ đổi `denoise.*`, Then N04 hit, chỉ N04N trở xuống chạy; When đổi `lens.ca`, Then dirty N17 (không N02); When chỉ đổi tham số develop từ N05 trở xuống, Then N04R hit; When đổi `heal.ops[k]`, Then chỉ vùng của op k và các op chồng lấn phía sau bị dirty.
  - Kiểm chứng: TC-INT-PIPE-022, TC-UNIT-PIPE-023, TC-UNIT-PIPE-024, TC-INT-PIPE-023
- **AC-P02-24** (REQ-P02-42, -43, -02) — Given schema cũ có `x-literaw.amount = "none"`, When nạp, Then đọc như `discrete` và schema sinh ra ghi `discrete`; `look.skin_protect_scope` thiếu ⇒ `lut`; giá trị ngoài {`lut`,`color_stack`} → `E_INVALID_ARG`; đổi scope làm đổi cache key N13.
  - Kiểm chứng: TC-UNIT-PARAM-007, TC-UNIT-PARAM-008

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Chi phí core mỗi patch (validate+hash+dirty+enqueue) | ≤ 1 ms p95 | criterion | TC-PERF-PIPE-001 |
| `params_hash` toàn bộ | ≤ 50 µs | criterion | TC-PERF-PIPE-001 |
| Cache lookup/insert | ≤ 10 µs | criterion | TC-PERF-PIPE-002 |
| Slider → frame present (end-to-end, góp phần) | ≤ 33 ms p95 fit-screen 24MP Tier B (NFR-004; xem Q-P02-05) | e2e timestamp | TC-PERF-PIPE-002 |
| History click → preview (cache hit) | ≤ 100 ms (FR-151) | e2e | TC-PERF-PIPE-002 |
| Trễ hủy | ≤ 1 pass (≤ 16 ms L3); job ≤ 200 ms | unit/integration | TC-UNIT-PIPE-011, TC-INT-IPC-007 |
| Settle timer | 120 ± 20 ms | unit (clock giả) | TC-UNIT-PIPE-012 |
| RAM EditSession | ≤ 1 MB; soak 500 lần < 5% | soak | TC-PERF-PIPE-003 |
| Cache GPU | ≤ min(0,45·VRAM, 1,5 GB) | đo wgpu (P11) | TC-UNIT-PIPE-003 |
| Độ chính xác màu | P02 không biến đổi màu; bit-identical giữa 2 lần chạy | hash | TC-INT-PIPE-012 |

## 6. UX, i18n, tooltip, hướng dẫn
- Mỗi lá có `x-literaw.i18n` = tool-leaf theo schema locale SPEC-F05 (`<module>.<tool>.<field>` với 4 trường). Ánh xạ tới key **đã có** (vd. `edit.basic.temperature`, `edit.detail.sharp_amount`, `effects.grain.amount`) và danh sách key **còn thiếu** cần F05/Content bổ sung: xem `contracts/path-to-node.md §3`.
- Nhãn History (P13) dùng `common.history.<section>.<field>` hoặc label_key do caller truyền — P02 chỉ truyền `label`/`coalesceKey` từ IPC.
- Đơn vị hiển thị (`x-literaw.unit`: `K`, `EV`, `%`, `°`, `px`) định dạng theo locale (dấu thập phân "," cho vi) bởi UI (F05 formatter).
- Không có control mới ngoài danh mục; tier dùng cho UI 3 tầng (FR-030).

## 7. Dữ liệu & hợp đồng
- `contracts/params.schema.json` — JSON Schema 2020-12 của `DevelopParams` (bản đề xuất v1; bản thật sinh từ Rust, so diff).
- `contracts/params_types.rs` — struct Rust + derive + `x-literaw` attribute; `ParamStore`, `EditSession`, `ParamChange`, `ParamMeta`.
- `contracts/params.d.ts` — phác thảo TS sinh bởi specta.
- `contracts/graph_types.rs` — `NodeId`, `NodeDesc`, `NodeRegistry`, `PipelineGraph`, `CacheKey`, `AiCachePort`, `NodeCache`, `RenderScheduler`, `RenderRequest`, `Quality`, `NodeExec`.
- `contracts/path-to-node.md` — bảng section → node (gồm A01–A04, N04N, N04R, N10D), quy tắc dirty, key i18n còn thiếu.
- Cổng `AiCachePort::{get, put}` (trong `graph_types.rs`) — hiện thực bởi `AiResultCache` của SPEC-M02 (REQ-P02-28). `params.schema.json` hiện hành `$id` `…/params/2.json` (section `ai`, envelope `heal`, `look.skin_protect_scope`). Phong bì `heal` (cùng `masks`, `retouch`) chỉ định nghĩa ở P02 `params/2`; sidecar v3 (P13) lưu chúng ở gốc tài liệu, không lồng trong `params`, và `$ref` `params/2.json#/properties/heal` (DEC-160).
- IPC (SPEC-F04): `dev_get_params`, `dev_set_params`, `dev_reset_params`, `dev_param_catalog` (mới); event `dev://params-changed`, `dev://render-state` (bổ sung trường `quality`, `gen`, `version`, `outOfBounds` — tương thích cộng thêm; CHG-0060: `outOfBounds` theo kết quả N17 của lần render `settled` gần nhất, `interactive` không đổi cờ), `dev://degraded`.
- Quy ước tên trường: struct IPC dùng camelCase (F04) nhưng **nội dung `params` giữ snake_case** như sidecar (một JSON duy nhất cho IPC, sidecar, preset) — cần F04 ghi nhận ngoại lệ (xem Q-P02-07).

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: F04 (IPC, ErrorCode, event), F06 (span), P01 (`RawImage`, `fast_hash`), M02 (`AiResultCache`, scheduler VRAM — REQ-P02-28/-29), P11 (pyramid cho A01). Tiêu thụ: P03–P13, M01, R0x, L0x, U0x.
- Rủi ro: schema là "hợp đồng xương sống" — thay đổi sau S2 gây migration; giảm bằng review Opus + snapshot.
- Rủi ro: hash float gây miss cache giả (do làm tròn) hoặc trùng giả (làm tròn quá thô) — kiểm bằng proptest.
- Rủi ro: hủy GPU không tức thời (command buffer đã submit) — giới hạn theo pass (≤ 16 ms).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-P02-01 — **Nguồn sự thật schema**: `01_REPO_STRUCTURE §143` + IMP-FND-007/IMP-TIP-003 nói `params.schema.json` là nguồn → `tools/gen-schema` sinh Rust/TS; `03_REPO_LAYOUT` + CLAUDE.md nói Rust + schemars là nguồn. Spec chọn **Rust là nguồn**; cần sửa 01_REPO_STRUCTURE + IMP-FND-007. — Tech Lead — S1 → **Chốt 2026-12-17:** Rust + schemars là nguồn sự thật; `params.schema.json`/`params.d.ts` là artefact sinh ra (CI kiểm drift). Follow-up sửa 01_REPO_STRUCTURE + IMP-FND-007/IMP-TIP-003.
- [x] Q-P02-02 — **Định dạng patch**: `01_ARCHITECTURE_OVERVIEW §6.1` mô tả patch `{path, value}` (ví dụ path `tone.exposure` — sai, exposure là section riêng), API_CONTRACTS dùng JsonMergePatch, History (06 §2) dùng JSON-Patch RFC 6902. Spec: IPC = JsonMergePatch, History = RFC 6902 có `old` (sinh bởi diff). Sửa 01_ARCH §6.1. — Tech Lead — S1 → **Chốt 2026-12-17:** IPC = JsonMergePatch, History = RFC 6902 có `old` (sinh bởi diff); sửa 01_ARCH §6.1 (follow-up).
- [x] Q-P02-03 — **Working space** ProPhoto (02/03/06 settings) vs Rec.2020 linear (Concept Q-01, spec map P04): ảnh hưởng `ctx.working_space` trong cache key và ý nghĩa tham số màu. Cần ADR chốt (P04). — Imaging Lead — S1 → **Chốt 2026-12-17:** linear Rec.2020 D65 cố định (DEC-019/DEC-153, REQ-P04-01); `ctx.working_space` là hằng trong cache key; ProPhoto bị loại.
- [x] Q-P02-04 — Không có node cho **creative sharpening** (`sharpen.*` ở 06 §1 và FR Detail) — N19 là output sharpening khi export. Spec tạm thêm node `N10D Detail sharpen` (sau N10); P09 chốt vị trí. **Đã chốt (DEC-055, CHG-005):** N10D chính thức, sau N10 và trước N11. — Imaging Lead — S2
- [x] Q-P02-05 — NFR-004 (slider p95 ≤ 33 ms) vs `08-qa/06_PERFORMANCE` PERF-05 (p95 ≤ 66 ms): cần thống nhất mục tiêu & máy đo. — QA + Tech Lead — S1 → **Chốt 2026-12-17:** 33 ms p95 là mục tiêu thiết kế (NFR-004); 66 ms (PERF-05) là ngưỡng fail hồi quy trên máy CI Tier B; đo cả hai bằng TC-PERF-PIPE-002 (xem verification §3). Follow-up PERF-05 ghi rõ vai trò ngưỡng.
- [x] Q-P02-06 — Ngân sách cache cho iGPU (bộ nhớ chia sẻ) chưa có trong 02 §5; spec đề xuất `min(0,25·RAM khả dụng, 1 GB)`. — Tech Lead — S2 → **Chốt 2026-12-17:** ngân sách cache iGPU = `min(0,25·RAM khả dụng, 1 GB)`; follow-up bổ sung vào 02 §5.
- [x] Q-P02-07 — Trùng tên "version": `paramsVersion` (bộ đếm revision runtime, SPEC-F04) vs `PARAMS_SCHEMA_VERSION` (phiên bản schema). Đề xuất đổi tên IPC thành `paramsRev` ở API v2 hoặc ghi rõ trong glossary. — Tech Lead — trước Review → **Chốt 2026-12-17:** giữ `paramsVersion` (revision runtime) ở API v1, đổi `paramsRev` ở API v2; thêm 2 mục glossary phân biệt với `PARAMS_SCHEMA_VERSION` (follow-up).
- [x] Q-P02-08 — FR-032 "giá trị ngoài khoảng bị kẹp và báo nhẹ": spec đặt **UI kẹp**, core **từ chối** (E_INVALID_ARG) để giữ hợp đồng chặt; preset import (L0x) tự kẹp + ImportReport. Xác nhận với UX. — UX + Tech Lead — S1 → **Chốt 2026-12-17:** UI kẹp, core từ chối `E_INVALID_ARG`; preset import (L0x) tự kẹp + ImportReport.
- [x] Q-P02-09 — Default theo loại nguồn (RAW: sharpen 40, chroma NR 25; RGB: 0) làm phức tạp quy tắc sparse "trung tính = mặc định" (06 §1.2). Spec dùng `default` (RAW) + `x-literaw.default_rgb`; sparse so với default theo loại nguồn của sidecar (`source.kind`). Cần P13 + Imaging xác nhận. — Imaging Lead — S1 → **Chốt 2026-12-17:** `default` (RAW) + `x-literaw.default_rgb`; sparse so với default theo `source.kind` của sidecar.
- [x] Q-P02-10 — Crate nền ngoài BOM §16: `blake3`, `serde_json`, `json-patch`/`json_merge_patch` (tự viết ~80 dòng?), `tokio-util` (CancellationToken), `rayon`, `ryu`, `lru` (hoặc tự viết). Cần bổ sung BOM. — Tech Lead + Legal — S1 → **Chốt 2026-12-17:** chấp nhận `blake3`, `serde_json`, `tokio-util`, `rayon`, `ryu`; tự viết JsonMergePatch (~80 dòng) và LRU nhỏ; follow-up bổ sung BOM §16 + Legal kiểm license.
- [x] Q-P02-11 — `look.film_sim.grain/halation` trùng chức năng `effects.grain` + `effects.halation` (02 N13 vs N16). Spec: film sim chỉ chọn LUT/curve; grain/halation ở `effects` (một nơi). — Imaging Lead — S2 → **Chốt 2026-12-17:** film sim chỉ chọn LUT/curve; grain/halation chỉ ở `effects` (một nơi).
- [x] Q-P02-12 — Mask AI (A01–A04) nằm ngoài chuỗi pixel và không tất định bit-identical (DEC-033, REQ-P02-18): xác nhận golden pipeline luôn dùng mask giả cố định, và cờ lùi `ai_nodes` (graph về N00–N20) còn cần giữ hay không. — Tech Lead + AI Lead — trước Approved → **Chốt 2026-12-17:** golden pipeline luôn dùng mask giả cố định (A01–A04 ngoài chuỗi bit-identical); giữ cờ lùi `ai_nodes` làm kill-switch (graph về N00–N20), kiểm ở verification §3.
- [x] Q-P02-13 — Đánh đổi `exposure.hl_reconstruct` ở N04: đổi 3 giá trị (`off|clip|opposed`) buộc chạy lại N04 (đắt); chấp nhận (DEC-036). Cần chốt thêm có giữ bản N04 trước H trong cache hay không (tối ưu tùy chọn). — Imaging Lead — S2 → **Chốt 2026-12-17:** chấp nhận chạy lại N04 khi đổi `hl_reconstruct` (DEC-036); không giữ bản N04 trước H trong cache ở 1.0 (tối ưu hoãn, đo sau).
