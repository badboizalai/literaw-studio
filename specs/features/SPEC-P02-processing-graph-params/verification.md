---
id: VER-P02
spec: SPEC-P02
status: Draft
date: 2026-12-26
---
# Báo cáo kiểm chứng — SPEC-P02

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-P02-01 | REQ-P02-01, -02, -03 | TC-UNIT-PARAM-001, TC-INT-IPC-002 | Một phần: TC-UNIT-PARAM-001 xanh (T-P02-02 + T-P02-19: `PARAMS_SCHEMA_VERSION=2`, `$id` `…/params/2.json`, section `ai`, envelope `heal`, diff khớp `contracts/params.schema.json`); `gen-contracts` + diff chạy trên CI | `cargo test -p literaw-core params::tests` |
| AC-P02-02 | REQ-P02-02 | TC-UNIT-PARAM-002 | Một phần (T-P02-03: rule + 6 test xanh; repo thật 0 lỗi, 19 key chờ là cảnh báo; 67 key `x-literaw.i18n` chưa có trong vi/en → 134 cảnh báo `PARAM_I18N_MISSING`) | `pnpm -C tools/i18n-check test` |
| AC-P02-03 | REQ-P02-04 | TC-UNIT-PARAM-003 | Đạt (T-P02-04: proptest 10 000 cases + unit tests xanh) | `cargo test -p literaw-core params::sparse` |
| AC-P02-04 | REQ-P02-05 | TC-UNIT-PIPE-007 | Đạt (T-P02-04: -0.0/0.0, thứ tự key, lượng tử hóa float, sub-section xanh) | `cargo test -p literaw-core params::canonical` |
| AC-P02-05 | REQ-P02-06, -07 | TC-UNIT-PARAM-004, TC-INT-IPC-003 | Đạt (T-P02-01 validate; T-P02-05: 15 vector RFC 7396, proptest `apply(p, diff(p,q)) == q` hai chiều và patch lỗi không đổi gì, 1 patch = 1 version + 1 `ParamChange` + 1 event + 1 yêu cầu render, JSON bất kỳ → `Ok` hoặc `E_INVALID_ARG{path}`). TC-INT-IPC-003 gọi qua `SessionRegistry`/`ipc_guard`, chưa qua webview thật | `cargo test -p literaw-core --lib params`; `cargo test -p literaw-app --test dev_params` |
| AC-P02-06 | REQ-P02-08 | TC-UNIT-PARAM-005 | Đạt (T-P02-05: reset section/lá/tất cả cho RAW và RGB, `source: reset`, path lạ → `E_INVALID_ARG`) | `cargo test -p literaw-core --lib params::store`; `cargo test -p literaw-app --test dev_params` |
| AC-P02-07 | REQ-P02-09, -10, -23, -24 | TC-UNIT-PIPE-006, TC-UNIT-PIPE-008 | Đạt: TC-UNIT-PIPE-006 (T-P02-07) + TC-UNIT-PIPE-008 (T-P02-08: PathToNodeMap mọi lá schema có node, `/lens/distortion`→N17, `/exposure/hl_reconstruct`→N04, `first_dirty` topo) xanh | `cargo test -p literaw-core graph` |
| AC-P02-08 | REQ-P02-11, -12, -19, -34, -36 | TC-UNIT-PIPE-001, TC-UNIT-PIPE-002, TC-INT-PIPE-013, TC-INT-PIPE-021 | Một phần (T-P02-21): TC-UNIT-PIPE-001/-002 và TC-INT-PIPE-021 (mock pipeline RAW: `exposure.ev` → N04 hit, `exposure.hl_reconstruct` → N04 miss + hạ nguồn, N07 `params_hash` loại `hl_reconstruct`, crop/tone → N04 hit) xanh; TC-INT-PIPE-013 (T-P02-10: CPU executor + node mock, đếm span `node{cache}`: đổi `tone.shadows` → chỉ N08…N18 miss, `exposure.ev` → N07…N18, crop → N17…N18; A01–A05 chưa chạy trong executor này) xanh | `cargo test -p literaw-core --test stage_h_n04 --test exec_cpu` |
| AC-P02-09 | REQ-P02-12 | TC-UNIT-PIPE-009 | Đạt (T-P02-09: proptest `cache_key` bằng nhau khi và chỉ khi đầu vào bằng nhau; A→B→A trên `MemoryNodeCache` 0 miss; key A*/N04 từ T-P02-18/21) | `cargo test -p literaw-core` |
| AC-P02-10 | REQ-P02-13 | TC-UNIT-PIPE-003 | Đạt (T-P02-09: 256 MB, chèn ≥ 1 GB, tổng luôn ≤ ngân sách, base N04–N06 L2 còn; xem Q-P02-14) | `cargo test -p literaw-core graph::cache` |
| AC-P02-11 | REQ-P02-14 | TC-INT-IPC-006, TC-UNIT-PIPE-010 | Đạt (T-P02-11: TC-UNIT-PIPE-010; T-P02-14: TC-INT-IPC-006 — 1 000 giá trị slider, lấy mẫu 60 khung giả lập → 60 patch qua IPC Tauri mock, số render bắt đầu ≤ 61, job bị patch vượt không được render, frame settled cuối = version patch cuối; renderer và đồng hồ khung giả lập, `throttleLatest` phía UI kiểm riêng bằng TC-UNIT-UI-002) | `cargo test -p literaw-app --test slider_flood`; `cargo test -p literaw-core --lib graph::scheduler` |
| AC-P02-12 | REQ-P02-15 | TC-INT-IPC-007, TC-UNIT-PIPE-011 | Đạt (T-P02-11): TC-UNIT-PIPE-011 render settled L3 (750×500) CPU executor + node mock bị submit mới hủy giữa chừng → `Cancelled` ≤ 16 ms, generation mới được present; TC-INT-IPC-007 job export mô phỏng 24MP (pass toàn ảnh, kiểm token mỗi tile 256²) `cancel_all` → dừng ≤ 200 ms | `cargo test -p literaw-core --test scheduler` |
| AC-P02-13 | REQ-P02-16 | TC-UNIT-PIPE-012 | Đạt (T-P02-13, clock giả): patch cách 30 ms → interactive (level +1); settled đúng sau 120 ms kể từ patch cuối, `dev://render-state` phát tương ứng. `EditSession` gọi `on_patch` (T-P02-05); luồng render gọi `render_step` ở T-P02-14 | `cargo test -p literaw-core --lib graph::scheduler`; `cargo test -p literaw-app --lib session::edit_session` |
| AC-P02-14 | REQ-P02-17 | TC-INT-PIPE-015 | Đạt một phần (T-P02-15, allocator giả lập): evict + thử lại → level +1 → `AdapterClass::Cpu`; có frame, cờ `low_memory`, không panic. **Chưa làm:** phát event `dev://degraded` từ `literaw-app` (ngoài `Files:`, nối khi có actor `EditSession`) | `cargo test -p literaw-core --test degrade` |
| AC-P02-15 | REQ-P02-18 | TC-INT-PIPE-012 | Đạt (T-P02-10: node mock trên CPU executor, output bit-identical với rayon 1 và 8 luồng) | `cargo test -p literaw-core --test exec_cpu` |
| AC-P02-16 | REQ-P02-20 | TC-PERF-PIPE-003 | Đạt một phần (T-P02-16, WSL): soak 500 session RSS +0.19% (< 5%), `ParamStore` 536 B (≤ 1 MB). Chưa đo trên Tier B | `cargo bench -p literaw-core --bench params` (xem bench/soak_sessions/README.md) |
| AC-P02-17 | REQ-P02-21 | TC-UNIT-PARAM-006 | Đạt (T-P02-06): `dev_param_catalog` đọc `x-literaw` từ schema; `edit.basic.exposure` có min −5, max 5, step 0.01, default 0, unit "EV", i18n khớp. Store UI bỏ snapshot cũ theo `paramsVersion`. **Chưa làm:** ẩn `exposure.hl_reconstruct` khỏi catalog RGB (REQ-P02-22) | `cargo test -p literaw-core --lib params::meta`; `pnpm --dir ui exec vitest run src/lib/params` |
| AC-P02-18 | REQ-P02-06 | TC-PERF-PIPE-001 | Đạt một phần (T-P02-16, WSL): patch path ≈ 82 µs, `params_hash_all` ≈ 16 µs (trung bình criterion, chưa p95; chưa đo core trọn đường IPC→enqueue) | `cargo bench -p literaw-core --bench params` |
| AC-P02-19 | REQ-P02-22, -39 | TC-UNIT-PIPE-013 | Một phần: TC-UNIT-PIPE-013 phần graph RGB xanh (T-P02-07: lọc N00–N04 raw_only, giữ N04N/N04R/A01–A05); patch chứa `demosaic`/`exposure.hl_reconstruct` cho nguồn RGB bị bỏ qua (T-P02-05); catalog (T-P02-06) chưa ẩn `hl_reconstruct` cho RGB | `cargo test -p literaw-core graph` |
| AC-P02-20 | REQ-P02-23…26, -30, -31, -32 | TC-UNIT-PIPE-020, TC-UNIT-PIPE-021, TC-INT-PIPE-020 | Đạt (T-P02-18 + T-P02-19 + T-P02-20): TC-UNIT-PIPE-020 (`PathToNodeMap` `/ai/face/*`→A02, `/ai/parsing/*`→A03, `/geometry/orientation` & `/lens/profile` dirty thêm A01 qua `aux_dirty`), TC-UNIT-PARAM-001 (section `ai` + `heal` + schema v2), TC-UNIT-PIPE-021 (proptest key analysis + ctx/mask key), TC-INT-PIPE-020 (`RenderRequest{kind: Analysis}` độc lập 50 lần kéo slider, đổi `ctx_hash`/đóng ảnh hủy phân tích, `resolve_mask` trả mask rỗng + `analyzing=true` không chặn frame, span `node{id,level,cache,ms,model}` cho A01–A04) xanh | `cargo test -p literaw-core --test analysis_vram_spans` |
| AC-P02-21 | REQ-P02-27, -28, -29 | TC-UNIT-PIPE-021, TC-INT-PIPE-015 (mở rộng) | Đạt một phần (T-P02-20): TC-UNIT-PIPE-021 (`AiResultCache` thực: đổi `model@version` trong `models.lock` → miss có chủ đích, giữ nguyên entry cũ, ghi entry mới; entry hỏng trên đĩa → miss không panic), TC-INT-PIPE-015 mở rộng (`SessionPool`/`VramBudgeter` M02 + `MemoryNodeCache::set_ai_vram_reserved` giảm ngân sách GPU không cộng dồn, fallback CPU trả `AI_CPU_FALLBACK` `"ai_cpu_fallback"`). **Chưa làm:** thêm biến thể `DegradeReason::AiCpuFallback` vào `literaw-app/src/ipc/events.rs` (ngoài `Files:`, tránh bump IPC trong task này, tương tự T-P02-15) | `cargo test -p literaw-core --test analysis_vram_spans` |
| AC-P02-22 | REQ-P02-33, -35, -36, -37 | TC-UNIT-PIPE-022, TC-INT-PIPE-021 | Đạt (T-P02-21: TC-UNIT-PIPE-022 & TC-INT-PIPE-021 xanh — section con `N04=["demosaic","exposure.hl_reconstruct"]`, loại trừ `N07=["exposure","-exposure.hl_reconstruct"]`, `impl_version` N04/N07=2, `key_ext` bỏ `HighlightStage.impl_version` khi `hl_mode=off`, một bản H cho `Interactive`/`Settled`; hook GPU N04 ở T-P03-xx / `HighlightStage` ở T-P05-xx) | `cargo test -p literaw-core --test stage_h_n04` |
| AC-P02-23 | REQ-P02-38…41 | TC-INT-PIPE-022, TC-UNIT-PIPE-023, TC-UNIT-PIPE-024, TC-INT-PIPE-023 | Đạt (T-P02-22 + T-P02-23): TC-INT-PIPE-022 (đổi `denoise.*` → N04 hit, chỉ N04N trở xuống chạy; nguồn RGB chạy N04N trên ảnh đã nạp; N03 bỏ trống; N10D chính thức sau N10 trước N11), TC-UNIT-PIPE-023 (`lens.ca`/`lens.distortion` → N17, cô lập `N02.sections = ["lens", "-lens.distortion", "-lens.ca"]`, bump `impl_version` N02/N17), TC-UNIT-PIPE-024 (N04R, mẫu `NodeId` `[DNR]`, `/heal/*` → N04R, `heal_dirty_ops` + khóa nối chuỗi `heal_op_keys`/`heal_patch_key` đồng bộ M06 `heal_types.rs`), và TC-INT-PIPE-023 (đổi tham số từ N05 trở xuống → N04R hit, đổi N04N/heal → N04R miss; hỗ trợ RGB) xanh | `cargo test -p literaw-core --test denoise_tca_n10d --test heal_n04r` |
| AC-P02-24 | REQ-P02-42, -43 | TC-UNIT-PARAM-007, TC-UNIT-PARAM-008 | Đạt (T-P02-24: `AmountRule` + alias `none`→`discrete`, `lerp_polar` cho `grading_wheel.{h,s}`, `look.skin_protect_scope` mặc định `lut`/validate/cache key N13 xanh) | `cargo test -p literaw-core params::tests` |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-PARAM-001…006 (module mới `PARAM`), TC-UNIT-PIPE-008…013, TC-PERF-PIPE-001…003; từ CHG: TC-UNIT-PIPE-020…024, TC-INT-PIPE-020…023, TC-UNIT-PARAM-007…008 (đã gộp đề xuất vào `specs/changes/CHG-0071-params-source-of-truth/proposal.md`).

**Tổng hợp AC:** 16/24 đạt đầy đủ ở mức unit/int (AC-P02-03…07, -09…13, -15, -17, -20, -22, -23, -24); 8/24 đạt một phần (AC-P02-01, -02, -08, -14, -16, -18, -19, -21 — chủ yếu do chưa đo trên máy Tier B thật, chưa nối `dev://degraded` / `AiCpuFallback` từ `literaw-app`, chưa ẩn `hl_reconstruct` khỏi catalog RGB, và 67 key `x-literaw.i18n` còn thiếu ở `locales/{vi,en}.json` đang là cảnh báo).

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Chi phí core mỗi patch p95 | ≤ 1 ms | patch path ≈ 82 µs (trung bình criterion, chưa p95 trọn đường IPC→enqueue) | WSL2 dev (chưa đo Tier B) | Một phần |
| `params_hash` toàn bộ | ≤ 50 µs | ≈ 16 µs (trung bình criterion) | WSL2 dev (chưa đo Tier B) | Đạt trên máy dev |
| Cache lookup/insert | ≤ 10 µs | lookup 27 ns; insert + evict 4,2 µs (1024 entry) | WSL2 dev (chưa đo Tier B) | Đạt trên máy dev |
| Slider → frame p95 (khi có P05+F02) | ≤ 33 ms | chưa đo (chờ ghép GPU executor P05+F02) | Tier B | Chưa đo |
| History click → preview (cache hit) | ≤ 100 ms | chưa đo (chờ ghép GPU executor + P13) | Tier B | Chưa đo |
| Trễ hủy | ≤ 1 pass (≤ 16 ms L3); job ≤ 200 ms | đạt unit/int (`TC-UNIT-PIPE-011`, `TC-INT-IPC-007`, CPU mock) | WSL2 dev / CI | Đạt (CPU mock) |
| Settle | 120 ± 20 ms | đạt unit clock giả (`TC-UNIT-PIPE-012`) | WSL2 dev / CI | Đạt (clock giả) |
| Soak 500 session | RSS < +5% | RSS +0,19%, `ParamStore` 536 B (≤ 1 MB) | WSL2 dev (chưa đo Tier B) | Đạt trên máy dev |

## 3. Golden/Ảnh
- Không có golden ảnh. Harness golden (T-P02-12) self-test: xanh 4/4 (`cargo test -p literaw-testkit --lib golden`: render mock 2 lần bit-exact, fingerprint phát hiện lệch 1 ulp, ΔE2000 chấp nhận/từ chối đúng ngưỡng, lệch kích thước). Determinism rayon 1 vs 8: xem T-P02-10 (`cargo test -p literaw-core --test exec_cpu`).

## 4. i18n / Tooltip / Guide / A11y
- [ ] Mọi `x-literaw.i18n` tồn tại vi/en (còn 67 key `PARAM_I18N_MISSING` là cảnh báo, chờ nội dung F05/Content)  - [x] Key chờ (path-to-node §3) đã liệt kê và kiểm tự động ở `tools/i18n-check` (T-P02-03)  - [x] Catalog trả đúng đơn vị/range/step/i18n từ schema (`dev_param_catalog`, T-P02-06)

## 5. Hiến chương
- [x] Điều 1.1, 3.x, 6.1, 12.1, 13 (Rust làm nguồn chân lý, không `unwrap` ngoài test, `thiserror`, hợp đồng sinh từ `gen-contracts`, không gửi dữ liệu ảnh ra mạng)

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-P02-01…13 đã chốt trong `spec.md §9`; đề xuất cập nhật tài liệu mâu thuẫn (`01_REPO_STRUCTURE`, `IMP-FND-007`, `01_ARCHITECTURE_OVERVIEW §6.1`, `02_IMAGE_PIPELINE §5`, `PERF-05`, glossary, BOM §16, `docs/08-qa`) được gộp trong `specs/changes/CHG-0071-params-source-of-truth/proposal.md` (`Draft`).
- Q-P02-14 (mở, T-P02-09): công thức evict `age × (1+level)/(1+priority)` trong `contracts/graph_types.rs` không thỏa AC-P02-10 (entry khác ở L0 có trọng số thấp hơn base L2). Code làm theo AC: bậc ưu tiên tuyệt đối → level lớn → LRU. Đã đưa vào `CHG-0071` chờ Tech Lead xác nhận.
- Hạng mục nối `literaw-app` còn lại (ngoài phạm vi `Files:` các task lõi trước): phát event `dev://degraded` từ `literaw-app` (T-P02-15), thêm `DegradeReason::AiCpuFallback` vào `literaw-app/src/ipc/events.rs` (T-P02-20), ẩn `exposure.hl_reconstruct` khỏi `dev_param_catalog` cho nguồn RGB (T-P02-06).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___

## 8. Hạng mục đóng từ câu hỏi mở (2026-12-17)
- [ ] TC-PERF-PIPE-002 đo cả mục tiêu 33 ms p95 (thiết kế) và ngưỡng fail 66 ms (CI Tier B) (Q-P02-05)
- [ ] Golden pipeline dùng mask AI giả cố định; bật/tắt cờ `ai_nodes` cho cùng kết quả N00–N20 (Q-P02-12)
- [x] Ngân sách cache iGPU `min(0,25·RAM khả dụng, 1 GB)` có test (Q-P02-06)
