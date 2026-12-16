---
id: PLAN-P02
spec: SPEC-P02
status: Draft
version: 0.1
---

# Kế hoạch kỹ thuật — SPEC-P02

## 1. Kiểm tra hiến chương
| Điều | Đáp ứng |
|---|---|
| 1.1 Non-destructive | Params chỉ là dữ liệu; không ghi ảnh gốc; P02 không đụng I/O tệp. |
| 3.x Ngân sách | Bảng §5 spec; criterion + e2e đo. |
| 6.1 Tooltip 4 trường | `x-literaw.i18n` trỏ tool-leaf; CI kiểm (T-P02-03). |
| 12.1 Không crash | Validate nguyên tử; degrade OOM; executor trả `ExecError`, không panic. |
| 13 SDD | Schema là contract; snapshot `insta`; test trước. |

## 2. Thiết kế
### 2.1 Vị trí mã
```
crates/literaw-core/src/params/
  mod.rs          # DevelopParams + sections, defaults_for(kind)
  meta.rs         # ParamMeta catalog, đọc x-literaw từ schema sinh
  validate.rs     # range/NaN/constraints → ParamError(path)
  sparse.rs       # to/from sparse JSON
  merge_patch.rs  # RFC 7396 (tự viết ~100 dòng, test theo ví dụ RFC)
  canonical.rs    # canonical bytes + params_hash
  store.rs        # ParamStore (apply, diff, reset)
crates/literaw-params-derive/   # (tùy chọn) proc-macro #[param(...)] → schemars extend + meta
crates/literaw-core/src/graph/{registry,graph,path_map,cache,scheduler,exec_cpu,mock_nodes}.rs
crates/literaw-app/src/session/{edit_session.rs, commands.rs}   # actor + IPC
tools/gen-contracts/            # (F04) thêm export params.schema.json + catalog snapshot
ui/src/lib/params/              # store Svelte theo paramsVersion, catalog cache
```

### 2.2 Mô hình tham số
- **Rust-first:** struct section `#[serde(default, deny_unknown_fields)]`, số nguyên `i16/u16` cho slider nguyên (tránh lỗi float), `f32` cho EV/radius/tọa độ. Metadata `x-literaw` gắn bằng `#[schemars(extend("x-literaw" = …))]` (schemars 1.x hỗ trợ `extend`) — proc-macro `#[param]` là tiện ích, có thể hoãn.
- **Sinh schema:** `schemars::schema_for!(DevelopParams)` với `SchemaSettings::draft2020_12()`; post-process: đặt `$id` theo `PARAMS_SCHEMA_VERSION`, sắp key ổn định; ghi `contracts/params.schema.json` (bản hiện tại trong spec là **đề xuất viết tay** để chốt hợp đồng trước khi có code; T-P02-02 sẽ thay bằng bản sinh và diff phải rỗng về ngữ nghĩa).
- **Sparse:** so sánh từng lá với `defaults_for(kind)`; section rỗng bị bỏ; mảng rỗng bị bỏ. Loader: `from_sparse_json` = merge default ← sparse, rồi `validate()`.
- **Default theo nguồn:** `default` (RAW) và `x-literaw.default_rgb`; `SourceKind` ghi trong sidecar `source.kind` (P13) để sparse không đổi nghĩa khi đổi loại nguồn (không xảy ra cho cùng tệp).
- **Neutral vs default:** `neutral` = giá trị "không tác động" (Amount 0% của preset nội suy về neutral — FR-119); khác `default` ở `denoise.chroma`, `sharpen.amount`, `look.amount` (default 100, neutral 0).
- **Canonical hash:** duyệt Value theo BTreeMap; float → `round(v / (step/1000))` thành i64 (step lấy từ StepTable; trường không có step dùng 1e-6); bool/enum/string giữ nguyên; mảng giữ thứ tự. blake3 incremental, không cấp phát chuỗi trung gian (ghi thẳng vào Hasher).
- **JsonMergePatch:** áp lên **bản sparse đầy đủ default** (materialized Value), không lên struct — để `null` xóa đúng nghĩa; sau đó `from_sparse_json` → validate → diff với trước (lá) → `changed_paths`. Patch không đổi gì → không tăng rev (tránh history rỗng).
- **Diff:** so sánh 2 Value materialized theo lá → danh sách JSON Pointer + before/after sparse cho P13 (P13 dựng RFC 6902 có `old`).

### 2.3 Đồ thị & dirty
- `NodeRegistry` là mảng `static` (bảng path-to-node §1); `PipelineGraph::build` lọc `raw_only`/`export_only` theo nguồn/mục đích, topo sort Kahn, phát hiện vòng.
- `PathToNodeMap::from_schema`: duyệt schema (resolve `$ref`), lấy `x-literaw.node` gần nhất (lá kế thừa node của section); ngoại lệ `/lens/distortion → N17` khai báo ngay trong schema lá.
- Dirty: `first_dirty` = min topo index của node các path đổi; scheduler chạy toàn bộ chuỗi nhưng **lookup cache theo key** — node thượng nguồn hit tự nhiên; không cần cờ dirty bền vững (giảm lỗi trạng thái). Span `node{cache=hit|miss}` cho TC-INT-PIPE-013.

### 2.4 Cache
- Hai pool: GPU (payload handle texture, bytes = w·h·bpp) và CPU (mosaic N00, buffer CPU executor).
- Cấu trúc: `HashMap<CacheKey, Arc<CacheEntry>>` + danh sách LRU (intrusive list hoặc `lru` crate) dưới `parking_lot::Mutex`; lookup ≤ 10 µs. Evict theo điểm (graph_types.rs) cho tới khi ≤ ngân sách; entry đang được generation hiện tại dùng (Arc strong > 1) không bị giải phóng thực tế cho tới khi thả.
- Content-addressed → undo/redo/history click trúng cache (FR-151 ≤ 100 ms).
- Ngân sách động: khi `dev://degraded{low_memory}` → giảm 50% trong 60 s.

### 2.5 Scheduler, chất lượng, hủy
- Actor/session (tokio task) nhận `on_patch(rev, first_dirty)`: nếu có generation chạy → `token.cancel()`; tạo generation mới `Interactive` (level = level_theo_zoom + 1); khởi động lại settle timer 120 ms; khi timer bắn và không có patch mới → `Settled`.
- Render chạy trên luồng GPU-submit/cpu-pool (01_ARCH §5), không trên main thread. Kiểm token: trước mỗi node, giữa các tile (CPU executor: mỗi tile 256²; GPU: giữa các pass/command buffer).
- Throttle phía UI (F04 `throttleLatest`) + latest-wins phía core ⇒ số render ≤ số frame.
- Kết quả cũ hơn generation mới nhất bị bỏ (không present) — VersionGate UI (F04) là lớp bảo vệ thứ hai.

### 2.6 Degrade
OOM khi insert/alloc → `evict_to(budget/2)` → thử lại → level+1 → CPU executor (`AdapterClass::Cpu`, key khác) → nếu vẫn lỗi: trả frame trước + `dev://degraded{low_memory}` + log `warn`. Device lost (TC-INT-PIPE-014) thuộc F02/P11 nhưng dùng cùng đường.

### 2.7 Phương án đã cân nhắc
| Phương án | Lý do không chọn |
|---|---|
| `params.schema.json` viết tay là nguồn → sinh Rust (01_REPO_STRUCTURE) | Hai nguồn sự thật với logic validate Rust; generator Rust từ JSON Schema kém (typify) — chọn Rust-first (CLAUDE.md). Q-P02-01. |
| Patch RFC 6902 qua IPC | UI phải tự tạo op + `old`; merge patch đơn giản cho slider; history dùng 6902 do core sinh. |
| Dirty flags bền vững theo node | Dễ lệch trạng thái khi hủy giữa chừng; content-addressed cache cho kết quả tương đương, đơn giản hơn. |
| Cache theo node-id (không content) | Undo/redo không trúng cache → vi phạm FR-151. |
| Graph động (node editor) | Ngoài phạm vi sản phẩm; registry tĩnh đủ và xác định. |

## 3. Crates (BOM §16)
| Crate | License | BOM | Ghi chú |
|---|---|---|---|
| `serde`, `schemars` 1.x, `jsonschema` (test) | MIT/Apache | #16 | schema 2020-12 |
| `specta`/`tauri-specta` | MIT | #12 (Tauri stack, F04) | TS |
| `serde_json`, `blake3` (CC0/Apache), `tokio` + `tokio-util`, `rayon`, `parking_lot`, `thiserror`, `ryu` (nếu cần) | MIT/Apache/CC0 | **ngoài BOM** (Q-P02-10) | nền tảng |
| `lru` (tùy chọn) | MIT | ngoài BOM | hoặc tự viết |
| Dev: `proptest`, `insta`, `criterion` | MIT/Apache | #17 | |
Không dùng crate `json-patch`/`json_merge_patch` (tự viết, nhỏ, test RFC) — tránh thêm phụ thuộc.

## 4. Contracts
`params.schema.json`, `params_types.rs`, `params.d.ts`, `graph_types.rs`, `path-to-node.md` (xem spec §7).

## 5. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Schema/snapshot | schema hợp lệ 2020-12; mỗi lá đủ metadata; diff bản sinh = 0; catalog snapshot | TC-UNIT-PARAM-001, TC-INT-IPC-002 |
| i18n | `x-literaw.i18n` tồn tại trong locale (F05 checker) | TC-UNIT-PARAM-002 |
| Property | round-trip sparse (10 000); merge patch: `apply(p, diff(p,q)) == q`; patch lỗi ⇒ store không đổi; hash ổn định (-0.0, thứ tự key, < step/1000) | TC-UNIT-PARAM-003, -004, TC-UNIT-PIPE-007 |
| Unit | reset scope; catalog; graph topo/cycle; path map đủ; first_dirty; cache LRU/ưu tiên/ngân sách; key bằng nhau ⟺ đầu vào bằng nhau; settle timer (clock giả); latest-wins; cancel ≤ 1 pass; RGB graph | TC-UNIT-PARAM-005, -006, TC-UNIT-PIPE-001…003, -006, -008…-013 |
| Integration | 5 node mock CPU: đếm dispatch qua span; determinism rayon 1 vs 8; OOM giả lập → degraded; IPC slider 1 kHz; cancel job | TC-INT-PIPE-012, -013, -015, TC-INT-IPC-003, -006, -007 |
| Perf | criterion patch path, hash, cache; e2e slider (khi P05 + F02 có) ; soak 500 session | TC-PERF-PIPE-001…003 |
| Golden | Không có golden ảnh ở P02; cung cấp **khung golden** (`literaw-testkit::golden`) dùng CPU reference executor cho P03–P10 (TC-GOLD-001…005) | — |

## 6. Rollout
- S1: T-P02-01…08 (params + store + IPC + registry/graph) — mở khóa F04 T-F04-xx (command thật) và P13.
- S2: T-P02-09…16 (cache, scheduler, degrade, perf) cùng P03/F02.
- Không feature flag; schema v1 đóng băng khi SPEC-P02 → Approved; sau đó chỉ thêm trường tùy chọn (không tăng version).

## 7. Rủi ro & spike
| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| schemars `extend` không giữ thứ tự/đủ metadata cho `$ref` | TB | Spike 0,5 ngày trong T-P02-02; fallback: post-process Value |
| Lượng tử hóa hash sai → miss/hit giả | TB | Proptest; step lấy từ schema |
| Hủy GPU trễ | TB | Giới hạn kích thước pass; đo ở P11 |
| Mâu thuẫn tài liệu (Q-P02-01…03) | Cao | Chốt trước Review; ADR cho working space |

## 3. Contracts — ánh xạ template
Xem mục «4. Contracts» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.

## 4. Chiến lược kiểm thử — ánh xạ template
Xem mục «5. Chiến lược kiểm thử» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.

## 5. Rollout — ánh xạ template
Xem mục «6. Rollout» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.

## 6. Rủi ro — ánh xạ template
Xem mục «7. Rủi ro & spike» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.
