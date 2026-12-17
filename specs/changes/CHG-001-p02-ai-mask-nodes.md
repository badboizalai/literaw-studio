---
id: CHG-001
title: Thêm node đồ thị A01–A04 (phân tích AI / mask AI) vào SPEC-P02; cache mask theo (hash ảnh, model@version)
spec: SPEC-P02
status: Merged            # Draft|Review|Approved|Merged|Rejected
owner: Tech Lead (A/R) · Imaging Lead (C) · AI Lead (C)
---
# CHG-001 — Thêm node A01–A04 vào SPEC-P02

> Nguồn quyết định: DEC-034 (cần CHG-001 cho P02 trước khi P02 Approved), DEC-033 (cache mask AI theo hash ảnh + model@version), DEC-035 (VRAM). Phiên bản spec đích: SPEC-P02 v0.1 → v0.2 (khi merge). Liên quan: CHG-002 (P13), CHG-003 (P02, N04).

## Vì sao
- SPEC-M03 (REQ/plan §2.1, `contracts/ipc-face.md` §3, Q6) và SPEC-M04 (plan §2, `contracts/mask-format.md` §5, Q7) cần bốn node phụ không có trong `NodeRegistry` N00–N20 của SPEC-P02: `A01 AnalysisImage`, `A02 FaceAnalysis`, `A03 PersonParsing`, `A04 MaskRefine`. SPEC-P02 hiện cố định `NodeId` = "N00".."N20","N10D" (REQ-P02-09), `NodeKind::Ai` đã có nhưng chưa có node dùng.
- Các node này **không phụ thuộc tham số develop sáng tạo** (kéo slider không được tính lại mask) và nằm **ngoài chuỗi pixel chính**: chúng chỉ cấp input mask cho N14 (M01) và N15 (R01–R04). Cần quy tắc dirty/cache/key riêng.
- DEC-033: NFR-034 (tất định bit-identical) chỉ áp cho pipeline không AI; mask AI tính một lần, cache cục bộ theo `(hash ảnh, model@version)`; giữa provider (CPU/DirectML) IoU ≥ 0,98 so với tham chiếu CPU.
- DEC-035: tổng VRAM cache node + model AI không được vượt NFR-018 → `NodeCache` GPU phải nhường ngân sách cho scheduler M02.
- Không làm CHG này thì T-M03-08, T-M04-09 (tasks M03/M04) bị chặn (đã ghi "sau CHG P02").

## Ảnh hưởng (FR/NFR/US/TC/contracts/code bị tác động)
- **Spec:** SPEC-P02 `spec.md` §2 (phạm vi), §3 (REQ-P02-09, -11, -12, -13, -22), §4 (AC-P02-07, -08), §7, §9 (Q-P02-12 mới). Không đổi SPEC-M03/M04 (đã coi đây là đề xuất); chỉ đổi trạng thái "đề xuất CHG" thành tham chiếu CHG-001 khi merge.
- **FR/NFR:** FR-104 (landmark overlay), FR-067 (parsing), NFR-004 (kéo slider ≤ 33 ms — A01–A04 không được nằm trên đường nóng), NFR-016/017/018 (ngân sách bộ nhớ/VRAM), NFR-034 (tất định — phạm vi giới hạn theo DEC-033).
- **Contracts:** `SPEC-P02/contracts/graph_types.rs` (`NodeId`, `NodeDesc`, `CacheKey.ctx`, `NodeExec`), `contracts/path-to-node.md` (§1 bảng node, §2 quy tắc dirty, thứ tự topo), `contracts/params.schema.json` (+ section `ai`), `contracts/params_types.rs`, `contracts/params.d.ts`.
- **TC:** TC-UNIT-PIPE-001/-002/-006/-008/-009 (mở rộng), mới: TC-UNIT-PIPE-020 (dirty A*), TC-UNIT-PIPE-021 (key A*), TC-INT-PIPE-020 (kéo slider 50 lần → span A03 = 0, đồng bộ AC-M04-xx).
- **Code:** `literaw-core::graph::{registry,graph,cache,scheduler}`, `literaw-ai` (executor A02/A03), `literaw-gpu` (A04), `gen-contracts`.
- **Phụ thuộc chéo:** CHG-002 (sidecar tham chiếu mask/face), SPEC-M02 (`AiResultCache`, scheduler VRAM), SPEC-P11 (pyramid cho A01).

## Delta yêu cầu
### ADDED
- REQ-P02-23 (đề xuất) (Ubiquitous): `NodeRegistry` SHALL khai báo thêm bốn node phụ, nằm ngoài chuỗi pixel N00→N18, kết nối như sau:

  | Node | Kind | Input | Sections hash | Cache class | Ghi chú |
  |---|---|---|---|---|---|
  | `A01` AnalysisImage | Mixed | source pyramid (P11) | `geometry.orientation`, `lens.profile` (id/profile, không slider %) | normal | sRGB8, cạnh dài L_A = 2048, tự chuẩn hóa phơi sáng; độc lập tham số sáng tạo (M03 plan §2.2) |
  | `A02` FaceAnalysis | Ai | A01 | `ai.face` (`group_mode`, ngưỡng, `max_landmark_faces`) | high + `AiResultCache` đĩa | output `FaceSet` (M03) |
  | `A03` PersonParsing | Ai | A01, A02 | `ai.parsing` (`max_parse_faces`, capability ép) | high + `AiResultCache` đĩa | output `MaskSet` ở độ phân giải mask (M04) |
  | `A04` MaskRefine | Gpu | A03 + guide nguồn ở level/tile (biến đổi trung tính của A01) | — (không có section; key theo `(class, face_idx, level, roi)`) | none (a,b cache theo key A03) | output R8 tile cho N14/N15 (`mask_at`) |

  `NodeId` SHALL mở rộng thành chuỗi hợp lệ `^(N\d{2}D?|A\d{2})$`.
- REQ-P02-24 (đề xuất) (Ubiquitous): N14 (Local adjustments) và N15 (Retouch layers) SHALL có thêm cạnh input từ `A04` (qua A03/A02). Cạnh này là cạnh **dữ liệu phụ** (mask atlas); `PipelineGraph` SHALL vẫn là DAG, kiểm vòng gồm cả cạnh A*. Thứ tự topo preview: …N13 → {A01 → A02 → A03 → A04} → N14 → N15 → …; A01–A03 SHALL chạy bất đồng bộ nền (không chặn frame), A04 SHALL chạy theo level/tile của lần render.
- REQ-P02-25 (đề xuất) (Ubiquitous): `PathToNodeMap` SHALL ánh xạ `/ai/face/*` → A02 và `/ai/parsing/*` → A03; `/geometry/orientation` và `/lens/profile` SHALL **dirty thêm A01** (cùng node hiện có N02/N17). Mọi path khác SHALL không dirty A01–A04: đổi exposure/WB/HSL/LUT/curve/crop không được làm A02/A03 chạy lại (span `node{id:"A03"}` = 0).
- REQ-P02-26 (đề xuất) (Ubiquitous): Cache key của A01–A03 SHALL = blake3(`node_id` ‖ `impl_version` ‖ `params_hash(sections)` ‖ `analysis_ctx_hash` ‖ `model_id@version`[] ‖ `provider_class`?) với `analysis_ctx_hash` = blake3(`source.fast_hash` ‖ `orientation` ‖ `lens_profile_hash` ‖ `L_A` ‖ `A01.impl_version`) — **độc lập `DevelopParams` sáng tạo** và **độc lập working space**. Key bền trên đĩa (`AiResultCache`, M02) SHALL = `(hash ảnh, model@version)` theo DEC-033, trong đó "hash ảnh" = `analysis_ctx_hash` và `model@version` lấy từ `models.lock` (M02). `provider_class` (GPU/CPU) SHALL **không** nằm trong key đĩa (DEC-033: kết quả hoán đổi giữa provider, IoU ≥ 0,98); nó chỉ được ghi vào metadata entry để chẩn đoán.
- REQ-P02-27 (đề xuất) (State): WHILE một `models.lock` mới đổi `model@version` của bất kỳ model nào A02/A03 dùng, hệ thống SHALL coi entry cache đĩa cũ là miss có chủ đích (không xóa, tuân LRU/TTL của M02); kết quả mới SHALL ghi entry mới; sidecar tham chiếu SHALL cập nhật `maskset_hash` (CHG-002) khi lưu lần sau.
- REQ-P02-28 (đề xuất) (Ubiquitous): `AiResultCache` SHALL do M02 sở hữu; P02 chỉ gọi qua trait `AiCachePort::{get(key), put(key, bytes)}`. Entry SHALL không chứa ảnh nguồn, đường dẫn tuyệt đối, hoặc dữ liệu định danh (tuân quyền riêng tư M02); đọc entry hỏng SHALL trả cache miss, không panic (fuzz theo T-M04-09).
- REQ-P02-29 (đề xuất) (Event): WHEN A02/A03 cần model và VRAM đang vượt ngân sách, `RenderScheduler` SHALL ủy quyền cho scheduler M02 (nạp tuần tự, giải phóng LRU — DEC-035) và `NodeCache` GPU SHALL giảm ngân sách tương ứng thay vì cộng dồn; tổng VRAM (cache node + model AI) SHALL ≤ NFR-018. Model kém ưu tiên SHALL chạy CPU; node SHALL phát `dev://degraded{reason:"ai_cpu_fallback"}` khi chuyển CPU.
- REQ-P02-30 (đề xuất) (Ubiquitous): A01–A03 SHALL chạy trên **worker nền** theo `RenderRequest` kiểu `Analysis`, độc lập generation render ảnh: kéo slider (generation mới) SHALL không hủy phân tích đang chạy (khác N-node); hủy chỉ khi đổi `analysis_ctx_hash` (xoay/lens profile) hoặc đóng ảnh. Kết quả SHALL phát `ai://mask-ready` (M04) / dùng `job://progress` (F04); khi chưa sẵn sàng, N14/N15 SHALL dùng mask rỗng + trạng thái "đang phân tích" (không chặn frame).
- REQ-P02-31 (đề xuất) (Ubiquitous): Section `ai` SHALL được thêm vào `DevelopParams` với `x-literaw.node` = A02/A03: `ai.face{group_mode: bool=false, max_landmark_faces: u8=16 (1..32)}`, `ai.parsing{max_parse_faces: u8 (1..16), capability: enum[auto, full, lite]=auto}`; là thay đổi **cộng thêm** (không phá vỡ) nên **không** tăng `PARAMS_SCHEMA_VERSION` riêng — cùng bump v2 của CHG-002.
- REQ-P02-32 (đề xuất) (Ubiquitous): Span `node{id, level, cache=hit|miss, ms}` (REQ-P02-19) SHALL áp cho A01–A04; thêm trường `model` cho A02/A03 để đếm suy luận.

### MODIFIED
- REQ-P02-09: trước → "`NodeRegistry` SHALL khai báo tĩnh N00–N20 (…)" → sau → "SHALL khai báo tĩnh N00–N20 và nút phụ A01–A04 (REQ-P02-23 (đề xuất)); `PipelineGraph` SHALL là DAG, kiểm vòng gồm cả A*".
- REQ-P02-11 (đề xuất) (dirty): trước → "lan truyền tới mọi node hạ nguồn" → sau → thêm: "node A01–A03 chỉ bị dirty bởi path thuộc sections của chúng (REQ-P02-25); dirty A02 lan tới A03, A04, N14, N15; dirty N14/N15 SHALL không lan ngược tới A*".
- REQ-P02-12: trước → key gồm `ctx` = {source fast_hash, decoder version, working space id, adapter class} → sau → giữ nguyên cho N-node; với A01–A03 dùng key REQ-P02-26 (đề xuất) (không có `working space id`, `adapter class`); `A04` kế thừa key A03 + `(class, face_idx, level, roi)`.
- REQ-P02-13: trước → ưu tiên evict "base N04–N06 > N08 > mask > khác" → sau → "base N04–N06 > N08 > mask atlas (A04/N14) > khác; entry `A02/A03` RAM-side đứng sau mask atlas và vẫn có bản trên đĩa".
- REQ-P02-18 (bit-identical): trước → áp mọi render → sau → "áp cho mọi node **không AI** (N00–N20); A02/A03 chịu DEC-033 (IoU ≥ 0,98 giữa provider, tất định trong cùng provider/phiên bản)".
- REQ-P02-22: trước → thay N00–N04 khi nguồn RGB → sau → thêm: "A01 SHALL lấy ảnh từ node nạp RGB; A02–A04 giữ nguyên".
- AC-P02-07: trước → thứ tự topo = N00…N20 → sau → thứ tự topo gồm A*; thêm ca "cạnh giả tạo vòng giữa A04→N14→…→A01" → `Err(Cycle)`.
- AC-P02-08: trước → đổi `tone.shadows` → N00–N07 hit, N08…N20 chạy → sau → thêm: "A01–A04 không có span khi đổi tone/exposure/WB/HSL/LUT; đổi `geometry.orientation` → chạy lại A01–A04".

### REMOVED
- (không có) — nhưng ghi chú trong `contracts/path-to-node.md` §1 "N14/N15 chỉ có input mask do người dùng vẽ" bị thay bằng REQ-P02-24 (đề xuất).

## Rủi ro & phương án lui
- **Nhiễu hot path (NFR-004):** A* chạy nền, không nằm trong chuỗi slider; kiểm bằng TC-PERF-PIPE-001 (chi phí core ≤ 1 ms p95 không đổi khi graph có A*). Lui: tắt A* bằng feature flag `ai_nodes` (graph về N00–N20).
- **Tất định bị hiểu sai:** NFR-034 chỉ cho pipeline không AI (DEC-033). Giảm: ghi rõ trong REQ-P02-18 đã sửa; test golden pipeline dùng mask giả cố định, không chạy model.
- **VRAM vượt NFR-018 (DEC-035):** phụ thuộc scheduler M02; nếu chưa có thì A02/A03 chạy CPU. Lui: ép `capability=lite`.
- **Cache key sai → mask cũ/lạc:** proptest "key bằng nhau ⟺ (analysis_ctx + model@version + options) bằng nhau" (mở rộng TC-UNIT-PIPE-009).
- **Thay đổi hợp đồng đồ thị sau S2 gây migration:** vì chỉ **cộng thêm** node/section, cache cũ của N-node vẫn hợp lệ; chỉ cần `impl_version` registry tăng.
- **Lui toàn bộ:** nếu CHG bị Rejected → M03/M04 phải tự chạy ngoài đồ thị (trái DEC-034), N14/N15 nhận mask qua kênh riêng; tốn tính lại. Không khuyến nghị.

## Tasks (liên kết tasks.md)
- T-P02-CHG1-01 — Cập nhật `graph_types.rs` (`NodeId` regex, `NodeDesc` A*, `AiCachePort`, `CacheKey` biến thể analysis) + `path-to-node.md` (bảng + topo + dirty). Opus-spec/Sonnet, medium.
- T-P02-CHG1-02 — Thêm section `ai` vào `params_types.rs`/`params.schema.json`/`params.d.ts`, sinh lại bằng `gen-contracts`. Sonnet, medium.
- T-P02-CHG1-03 — Test: TC-UNIT-PIPE-020/-021, TC-INT-PIPE-020; mở rộng TC-UNIT-PIPE-006/-008/-009. Haiku/Sonnet.
- T-P02-CHG1-04 — Executor khung A01–A04 (mock) trong CPU reference executor để M03/M04 gắn thật (liên kết T-M03-08, T-M04-09).
- Thêm vào `SPEC-P02/tasks.md` khi merge; sau merge: tăng SPEC-P02 → v0.2, chuyển CHG sang `changes/archive/`.

## Duyệt
PM: ___  Tech Lead: ___
