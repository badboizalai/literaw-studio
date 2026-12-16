---
id: SPEC-P02
title: Processing graph, parameter model (versioned, serde+schemars), node cache & invalidation, cancellation
status: Draft
version: 0.1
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
2. **Đồ thị node tĩnh** N00–N20 + `PathToNodeMap` sinh từ metadata schema → biết chính xác node nào bẩn khi một path đổi.
3. **Node cache** content-addressed (key blake3) → đổi slider chỉ tính lại từ node bẩn; undo/redo trúng cache.
4. **RenderScheduler** latest-wins + hủy hợp tác + 2 mức chất lượng (interactive/settled).
P02 là **khung**; thuật toán từng node thuộc P03–P10, M01, R0x; GPU executor thuộc F02/P11.

## 2. Phạm vi
- Trong phạm vi:
  - `DevelopParams` (sections: `wb, profile, exposure, tone, curve, presence, hsl, vibrance, saturation, grading, look, denoise, sharpen, lens, geometry, effects, demosaic`, khung `masks`, `retouch`) với default, neutral, range, step, unit, node, i18n key, tier, quy tắc Amount (`x-literaw`).
  - `PARAMS_SCHEMA_VERSION` + xuất `params.schema.json` (2020-12) và kiểm CI "bản sinh == bản commit".
  - Biểu diễn **sparse** (bỏ giá trị = default), canonical serialization, `params_hash`.
  - `ParamStore`: áp JsonMergePatch (RFC 7396), validate, diff → `ParamChange` (changed paths, before/after) cho P13 History.
  - `EditSession` + `paramsVersion` (bộ đếm revision) + command `dev_get_params`, `dev_set_params`, `dev_reset_params`; event `dev://params-changed`, `dev://render-state`, `dev://degraded` (SPEC-F04).
  - `NodeRegistry` (N00–N20: id, kind, cache class, halo, impl_version, sections), `PipelineGraph` (DAG, phát hiện vòng), `PathToNodeMap`, dirty propagation.
  - `NodeCache` (LRU theo bytes, ngân sách, ưu tiên, content-addressed), cache key.
  - `RenderScheduler`: generation, latest-wins, `CancellationToken`, chất lượng `interactive`/`settled` (settle 120 ms), chọn level pyramid (giao diện với P11), degrade khi thiếu bộ nhớ.
  - `CpuReferenceExecutor` (khung + node mock) phục vụ test xác định và golden của các spec node.
- **Ngoài phạm vi (Out of scope):**
  - Thuật toán node (demosaic P03, màu P04, tone P05–P07, LUT P08, detail P09, optics/geometry P10, mask M01, retouch R0x, effects L0x).
  - GPU executor, shader fusion, preview pyramid/tile/VRAM chi tiết (F02, P11); export settings N18–N20 (P12 — không thuộc `DevelopParams`).
  - History/undo/snapshot/autosave/sidecar (P13 — P02 chỉ phát `ParamChange`).
  - Preset Amount scaling engine (L0x/IMP-IO-008) — P02 chỉ cung cấp metadata `x-literaw.amount`.
  - Đồ thị do người dùng tự nối (không có node editor).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-P02-01 | Ubiquitous | `DevelopParams` SHALL được định nghĩa bằng Rust (`literaw-core::params`) với `serde` + `schemars`; JSON Schema 2020-12 (`params.schema.json`), kiểu TS và danh mục slider SHALL được **sinh** từ đó; CI SHALL fail nếu bản sinh khác bản commit. | CLAUDE.md, 03_REPO_LAYOUT, IMP-FND-007 |
| REQ-P02-02 | Ubiquitous | Mỗi tham số lá SHALL khai báo trong schema: `type`, `default`, `minimum/maximum` (số) hoặc `enum`, và `x-literaw` gồm `node`, `neutral`, `step`, `unit`, `i18n` (tool-leaf 4 trường), `tier` (`oneclick\|basic\|advanced`), `amount` (`lerp\|lerp_points\|none`). | Constitution 6.1, FR-031, FR-119 |
| REQ-P02-03 | Ubiquitous | Schema SHALL mang `PARAMS_SCHEMA_VERSION` (u32, bắt đầu 1) trong `$id` (`…/params/<v>.json`); thay đổi phá vỡ SHALL tăng version và cung cấp migration (thực thi trong chuỗi migration sidecar của P13). | 06_DATA_MODEL §1.3, NFR-066 |
| REQ-P02-04 | Ubiquitous | Biểu diễn lưu trữ SHALL là **sparse**: trường bằng default theo loại nguồn (RAW/RGB) bị bỏ; nạp SHALL điền default; `serialize(deserialize(x))` SHALL ổn định (idempotent). | 06_DATA_MODEL §1.2 |
| REQ-P02-05 | Ubiquitous | `params_hash(section)` SHALL tính trên canonical form (key sắp xếp, `-0.0→0.0`, số thực f32 làm tròn tới `step/1000`, NaN/Inf bị từ chối khi validate) bằng blake3; cùng giá trị ngữ nghĩa SHALL cho cùng hash. | TC-UNIT-PIPE-007 |
| REQ-P02-06 | Event | WHEN nhận `dev_set_params{sessionId, patch, label?, coalesceKey?}`, `EditSession` SHALL áp JsonMergePatch (RFC 7396; `null` = về default) lên params, validate toàn bộ, và nếu hợp lệ: tăng `paramsVersion` đúng 1, phát `ParamChange` cho History (P13), phát `dev://params-changed{sessionId, version, source}`, yêu cầu render. | 05_API_CONTRACTS, REQ-F04-07 |
| REQ-P02-07 | Unwanted | IF patch có path không tồn tại, sai kiểu, ngoài khoảng, NaN/Inf, hoặc vượt giới hạn cấu trúc (curve > 16 điểm, masks > 32) THEN `EditSession` SHALL từ chối **toàn bộ** patch (nguyên tử), không đổi `paramsVersion`, trả `E_INVALID_ARG{path, expected, min, max}`. | FR-032, TC-INT-IPC-003 |
| REQ-P02-08 | Event | WHEN `dev_reset_params{scope:'all'\|'section', path?}`, hệ thống SHALL đặt các path tương ứng về default (FR-031/FR-155) như một patch thường (có History, có `paramsVersion`). | FR-031, FR-155 |
| REQ-P02-09 | Ubiquitous | `NodeRegistry` SHALL khai báo tĩnh N00–N20 (02_IMAGE_PIPELINE §3) với `impl_version`, `cache_class` (`none\|normal\|high`), `halo(scale)`, section tham số; `PipelineGraph` SHALL là DAG, kiểm vòng lúc khởi tạo (Err(Cycle)). | 02_PIPELINE §2–3, TC-UNIT-PIPE-006 |
| REQ-P02-10 | Ubiquitous | `PathToNodeMap` SHALL được sinh từ `x-literaw.node` của schema (không viết tay) và ánh xạ mọi path lá tới đúng 1 node; test SHALL fail nếu có path chưa ánh xạ. | 02_PIPELINE §5 |
| REQ-P02-11 | Event | WHEN một patch đổi tập path P, hệ thống SHALL đánh dấu bẩn node `n(p)` với mọi p ∈ P và lan truyền tới mọi node hạ nguồn; node thượng nguồn SHALL giữ cache hợp lệ. | TC-UNIT-PIPE-001, -002, TC-INT-PIPE-013 |
| REQ-P02-12 | Ubiquitous | Cache key của output node SHALL = blake3(`node_id` ‖ `impl_version` ‖ `params_hash(sections của node)` ‖ key input ‖ `roi` ‖ `level` ‖ `quality` ‖ `ctx`), trong đó `ctx` = {source `fast_hash`, decoder version, working space id, adapter class (gpu/cpu)}; hai trạng thái params giống nhau SHALL cho cùng key (undo/redo trúng cache). | 02_PIPELINE §5, FR-151 |
| REQ-P02-13 | Ubiquitous | `NodeCache` SHALL giới hạn theo bytes: GPU = `min(0.45·VRAM, 1,5 GB)` (iGPU/bộ nhớ chia sẻ: `min(0.25·RAM_khả_dụng, 1 GB)`), CPU = 512 MB; evict LRU có trọng số ưu tiên (base N04–N06 > N08 > mask > khác; level lớn trước). | 02_PIPELINE §5, NFR-016/017/018, TC-UNIT-PIPE-003 |
| REQ-P02-14 | Event | WHEN có yêu cầu render mới cho session trong khi generation cũ đang chạy, `RenderScheduler` SHALL hủy generation cũ (CancellationToken) và chạy generation mới (latest-wins); số render bắt đầu SHALL ≤ số patch và frame cuối SHALL luôn phản ánh patch cuối. | TC-INT-IPC-006, REQ-F04-18 |
| REQ-P02-15 | Ubiquitous | Node executor SHALL kiểm token hủy ở biên mỗi pass/tile; độ trễ hủy SHALL ≤ 1 pass (≤ 16 ms ở level interactive) và job export/batch hủy ≤ 200 ms. | TC-INT-IPC-007, IMP-PIPE-005 |
| REQ-P02-16 | State | WHILE người dùng đang kéo (patch đến < 120 ms trước), scheduler SHALL render chất lượng `interactive` (level pyramid +1, demosaic nhanh); WHEN không có patch mới trong 120 ms, scheduler SHALL render `settled` (level theo zoom, thuật toán đầy đủ) và phát `dev://render-state` tương ứng. | 02_PIPELINE §4, FR-178 |
| REQ-P02-17 | Unwanted | IF cấp phát cache/texture thất bại (OOM, VRAM) THEN scheduler SHALL evict và thử lại 1 lần, rồi giảm level/tile; nếu vẫn lỗi SHALL chuyển CPU executor cho generation đó, phát `dev://degraded{reason}` và không crash. | TC-INT-PIPE-015, Constitution 12.1 |
| REQ-P02-18 | Ubiquitous | Với cùng `RawImage`, params, adapter và phiên bản, kết quả render SHALL bit-identical giữa 2 lần chạy (thứ tự rayon/tile không ảnh hưởng). | TC-INT-PIPE-012 |
| REQ-P02-19 | Ubiquitous | Mỗi lần chạy node SHALL tạo span `node{id, level, cache=hit\|miss, ms}` (SPEC-F06) để đếm dispatch. | TC-INT-PIPE-013, REQ-F06-16 |
| REQ-P02-20 | Ubiquitous | Bộ nhớ `EditSession` (params + store, không tính cache ảnh) SHALL ≤ 1 MB; mở/đóng 500 session SHALL không tăng RSS > 5%. | NFR-019 |
| REQ-P02-21 | Ubiquitous | Hệ thống SHALL xuất danh mục slider `ParamMeta[]` (path, default, neutral, min, max, step, unit, i18n, tier) qua `dev_param_catalog` để UI dựng control, reset double-click và tooltip TT-07. | FR-031, FR-032, SPEC-F05 |
| REQ-P02-22 | Optional | WHERE nguồn là ảnh RGB (không RAW), section `demosaic` và trường chỉ-RAW (`exposure.hl_reconstruct`, `denoise` default) SHALL dùng default RGB (`x-literaw.default_rgb`) và node N00–N04 SHALL được thay bởi node nạp RGB. | FR-002 |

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
- **AC-P02-07** (REQ-P02-09, -10) — Given registry, When khởi tạo graph, Then DAG không vòng, thứ tự topo = N00…N20; graph có cạnh giả tạo vòng → `Err(Cycle)`; mọi path lá của schema có node.
  - Kiểm chứng: TC-UNIT-PIPE-006, TC-UNIT-PIPE-008
- **AC-P02-08** (REQ-P02-11, -12, -19) — Given render xong, When đổi `tone.shadows`, Then N00–N07 cache hit, N08…N20 chạy (đếm span `node`); When đổi `geometry.crop`, Then không tính lại N04 (demosaic).
  - Kiểm chứng: TC-UNIT-PIPE-001, TC-UNIT-PIPE-002, TC-INT-PIPE-013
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
- **AC-P02-19** (REQ-P02-22) — Given ảnh JPEG, When mở session, Then graph không có N00–N04 RAW, `demosaic` không có trong catalog, default RGB áp dụng.
  - Kiểm chứng: TC-UNIT-PIPE-013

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
- `contracts/graph_types.rs` — `NodeId`, `NodeDesc`, `NodeRegistry`, `PipelineGraph`, `CacheKey`, `NodeCache`, `RenderScheduler`, `RenderRequest`, `Quality`, `NodeExec`.
- `contracts/path-to-node.md` — bảng section → node, quy tắc dirty, key i18n còn thiếu.
- IPC (SPEC-F04): `dev_get_params`, `dev_set_params`, `dev_reset_params`, `dev_param_catalog` (mới); event `dev://params-changed`, `dev://render-state` (bổ sung trường `quality`, `gen`, `version` — tương thích cộng thêm), `dev://degraded`.
- Quy ước tên trường: struct IPC dùng camelCase (F04) nhưng **nội dung `params` giữ snake_case** như sidecar (một JSON duy nhất cho IPC, sidecar, preset) — cần F04 ghi nhận ngoại lệ (xem Q-P02-07).

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: F04 (IPC, ErrorCode, event), F06 (span), P01 (`RawImage`, `fast_hash`). Tiêu thụ: P03–P13, M01, R0x, L0x, U0x.
- Rủi ro: schema là "hợp đồng xương sống" — thay đổi sau S2 gây migration; giảm bằng review Opus + snapshot.
- Rủi ro: hash float gây miss cache giả (do làm tròn) hoặc trùng giả (làm tròn quá thô) — kiểm bằng proptest.
- Rủi ro: hủy GPU không tức thời (command buffer đã submit) — giới hạn theo pass (≤ 16 ms).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q-P02-01 — **Nguồn sự thật schema**: `01_REPO_STRUCTURE §143` + IMP-FND-007/IMP-TIP-003 nói `params.schema.json` là nguồn → `tools/gen-schema` sinh Rust/TS; `03_REPO_LAYOUT` + CLAUDE.md nói Rust + schemars là nguồn. Spec chọn **Rust là nguồn**; cần sửa 01_REPO_STRUCTURE + IMP-FND-007. — Tech Lead — S1
- [ ] Q-P02-02 — **Định dạng patch**: `01_ARCHITECTURE_OVERVIEW §6.1` mô tả patch `{path, value}` (ví dụ path `tone.exposure` — sai, exposure là section riêng), API_CONTRACTS dùng JsonMergePatch, History (06 §2) dùng JSON-Patch RFC 6902. Spec: IPC = JsonMergePatch, History = RFC 6902 có `old` (sinh bởi diff). Sửa 01_ARCH §6.1. — Tech Lead — S1
- [ ] Q-P02-03 — **Working space** ProPhoto (02/03/06 settings) vs Rec.2020 linear (Concept Q-01, spec map P04): ảnh hưởng `ctx.working_space` trong cache key và ý nghĩa tham số màu. Cần ADR chốt (P04). — Imaging Lead — S1
- [ ] Q-P02-04 — Không có node cho **creative sharpening** (`sharpen.*` ở 06 §1 và FR Detail) — N19 là output sharpening khi export. Spec tạm thêm node `N10D Detail sharpen` (sau N10); P09 chốt vị trí. — Imaging Lead — S2
- [ ] Q-P02-05 — NFR-004 (slider p95 ≤ 33 ms) vs `08-qa/06_PERFORMANCE` PERF-05 (p95 ≤ 66 ms): cần thống nhất mục tiêu & máy đo. — QA + Tech Lead — S1
- [ ] Q-P02-06 — Ngân sách cache cho iGPU (bộ nhớ chia sẻ) chưa có trong 02 §5; spec đề xuất `min(0,25·RAM khả dụng, 1 GB)`. — Tech Lead — S2
- [ ] Q-P02-07 — Trùng tên "version": `paramsVersion` (bộ đếm revision runtime, SPEC-F04) vs `PARAMS_SCHEMA_VERSION` (phiên bản schema). Đề xuất đổi tên IPC thành `paramsRev` ở API v2 hoặc ghi rõ trong glossary. — Tech Lead — trước Review
- [ ] Q-P02-08 — FR-032 "giá trị ngoài khoảng bị kẹp và báo nhẹ": spec đặt **UI kẹp**, core **từ chối** (E_INVALID_ARG) để giữ hợp đồng chặt; preset import (L0x) tự kẹp + ImportReport. Xác nhận với UX. — UX + Tech Lead — S1
- [ ] Q-P02-09 — Default theo loại nguồn (RAW: sharpen 40, chroma NR 25; RGB: 0) làm phức tạp quy tắc sparse "trung tính = mặc định" (06 §1.2). Spec dùng `default` (RAW) + `x-literaw.default_rgb`; sparse so với default theo loại nguồn của sidecar (`source.kind`). Cần P13 + Imaging xác nhận. — Imaging Lead — S1
- [ ] Q-P02-10 — Crate nền ngoài BOM §16: `blake3`, `serde_json`, `json-patch`/`json_merge_patch` (tự viết ~80 dòng?), `tokio-util` (CancellationToken), `rayon`, `ryu`, `lru` (hoặc tự viết). Cần bổ sung BOM. — Tech Lead + Legal — S1
- [ ] Q-P02-11 — `look.film_sim.grain/halation` trùng chức năng `effects.grain` + `effects.halation` (02 N13 vs N16). Spec: film sim chỉ chọn LUT/curve; grain/halation ở `effects` (một nơi). — Imaging Lead — S2
