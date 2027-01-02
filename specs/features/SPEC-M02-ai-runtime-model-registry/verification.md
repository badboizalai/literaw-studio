---
id: VER-M02
spec: SPEC-M02
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-M02 (AI runtime)

> Skeleton. Ô `…` = chưa đo; không điền ước lượng. Backend/phiên bản ghi theo ADR-013.

## 0. Cấu hình đã kiểm
| Thành phần | Giá trị |
|---|---|
| `ort` / ONNX Runtime / DirectML (DEC-008) | 2.0.0-rc.15 / 1.24.4 / 1.15.4 |
| Backend mặc định & thứ tự fallback (ADR-013) | CPU fp32; DirectML(dGPU) → DirectML(iGPU) → CPU khi entry có `directml` |
| Lock `schema_version` / `lock_seq` | 2 / 1 (repo; 0 entry `ship: true`) |
| `{MODELS_HOST}` (Q3) | … |

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-M02-01 | 01, 02, 03 | TC-UNIT-AIRT-001, TC-INT-AIRT-001 | Một phần: UNIT-001 đạt; INT-001 chưa làm | `cargo test -p literaw-core --test ai_gate` (T-M02-03) |
| AC-M02-02 | 04 | TC-INT-AI-009, TC-INT-AIRT-002 | Một phần: registry và `ai_model_ensure` đạt; TC-INT-AIRT-002 riêng chưa làm | `cargo test -p literaw-ai --test registry` (T-M02-04); `cargo test -p literaw-app --test ai_ipc` (T-M02-11) |
| AC-M02-03 | 05 | TC-UNIT-AIRT-002 | Đạt (khóa test; khóa thật chưa nhúng) | `cargo test -p literaw-ai --test registry` (T-M02-04) |
| AC-M02-04 | 06, 07 | TC-E2E-AIRT-001, TC-INT-AIRT-003 | Một phần: INT-003 đạt (mock CDN, file 200 KB); E2E-001 có harness, chờ Windows, model tải rời đã duyệt và trace mạng/job; test kích hoạt qua IPC do chưa nối thao tác Chọn da | `cargo test -p literaw-app --test ai_ipc` (T-M02-11); §2.1 |
| AC-M02-05 | 07, 08 | TC-INT-AIRT-004, TC-INT-AIRT-005 | Một phần: resume, sai sha, HTTP lỗi/redirect đạt với mock CDN (file 200 KB, chưa phải 50 MB) | `cargo test -p literaw-ai --test download` (T-M02-05); `cargo test -p literaw-app --test ai_ipc` (T-M02-11) |
| AC-M02-06 | 09, 10, 17 | TC-E2E-AIRT-002, TC-INT-AIRT-006 | Một phần: INT-006 đạt (Air-gapped 0 request, gói lạ, zip-slip); E2E-002 có harness, chờ Windows, capture luồng M03/M04 và proxy/ETW | `cargo test -p literaw-app --test ai_ipc` (T-M02-11); §2.1 |
| AC-M02-07 | 11, 22 | TC-INT-AIRT-007 | Một phần: thứ tự provider và DirectML trên 2 GPU thật đạt (model 2 node tự sinh); `ai_get_runtime` và `gpu.switch` chưa làm | `cargo test -p literaw-ai --test provider -- --ignored` trên Windows (T-M02-06) |
| AC-M02-08 | 12, 13 | TC-INT-AI-007, TC-INT-AIRT-008 | Một phần: fallback runtime, canary và `ai-health.json` đạt với lỗi giả lập, cả khi chạy qua `InferenceService`; app chưa phát `ai://runtime-changed` (chưa có `InferenceService` trong app) | `cargo test -p literaw-ai --test fallback --test provider --test service` (T-M02-07, T-M02-06, T-M02-09) |
| AC-M02-09 | 14, 15 | TC-INT-AI-008, TC-PERF-AIRT-001 | Một phần: INT-008 đạt với backend, đồng hồ và VRAM giả; PERF-001 có gate, chờ danh sách DLL, working set và DXGI từ máy ma trận | `cargo test -p literaw-ai --test pool` (T-M02-08) |
| AC-M02-10 | 16 | TC-INT-AIRT-009 | Một phần: thứ tự ưu tiên, latest-wins và hủy đạt với backend giả; `job://cancelled` của tải model đã nối, chưa có test riêng | `cargo test -p literaw-ai --test service` (T-M02-09) |
| AC-M02-11 | 19 | TC-INT-AIRT-010 | Một phần: chặn chạy mới, không đụng file mask; mở/export với `AiResultCache` chờ T-M02-10 | `cargo test -p literaw-ai --test registry` (T-M02-04) |
| AC-M02-12 | 20 | TC-UNIT-AIRT-003 | Đạt ở mức cache (khóa P02, LRU, file hỏng, purge; fuzz header 5 phút ≈ 27,6 triệu lần, 0 crash); app chưa nối `AiResultCache` | `cargo test -p literaw-ai --test cache`; `cargo +nightly fuzz run ai_cache_header` (T-M02-10) |
| AC-M02-13 | 21, 23 | TC-E2E-AIRT-003, TC-UNIT-AIRT-004 | Một phần: UNIT-004 đạt; bảng About đạt ở mức component với IPC giả (mục Cài đặt "Giới thiệu"); E2E-003 có harness About và đối chiếu `THIRD_PARTY_NOTICES.txt`; chờ Windows và bản release có model ship | `cargo test -p literaw-core --test ai_gate` (T-M02-03); `pnpm -C ui exec vitest run --configLoader runner src/lib/about` (T-M02-14) |
| AC-M02-14 | 24 | TC-INT-AIRT-011 | Chưa chạy: test và workflow đã viết, máy dev không có pip nên chờ CI `model-qa`. Lock trong repo còn v1 (chưa có `io.canary.tol`, dùng dung sai tạm); phát hành R2 chưa chạy | `python -I models/scripts/parity.py --self-test` trong `model-qa.yml` (T-M02-15) |
| AC-M02-15 | 26 | TC-UNIT-AIRT-009 | Một phần: `ModelState` ≠ `Ready`; cờ `batch-face-group` chưa làm | `cargo test -p literaw-ai --test registry` (T-M02-04) |
| (unit) | — | TC-UNIT-AIRT-005 | Đạt | `cargo test -p literaw-ai --test provider` (T-M02-06) |
| (unit) | — | TC-UNIT-AIRT-006 | Đạt | `cargo test -p literaw-ai --test download` (T-M02-05) |
| (unit) | — | TC-UNIT-AIRT-007 | Đạt: lock v1 dev và ví dụ v2 (hash placeholder được thay bằng giá trị giả) | `cargo test -p speclint --test models_v2` (T-M02-01) |
| (unit) | 06, 13, 22 | TC-UNIT-AIRT-008 | Đạt (11 test Vitest, IPC giả lập) | `pnpm -C ui exec vitest run src/lib/ai` (T-M02-12) |
| (perf) | — | TC-PERF-AIRT-001 | Chờ capture Windows; gate báo thiếu JSON tại WSL | §2.1 |
| (perf) | — | TC-PERF-AIRT-002 | Chờ trace cold/canary Windows và CI WARP/CPU; gate báo thiếu JSON tại WSL | §2.1 |
| (perf) | — | TC-PERF-AIRT-003 | Đạt trên WSL release, model giả cho overhead; chưa đo trên ma trận QA | `cargo bench -p literaw-ai --bench service` |
| (perf) | — | TC-PERF-AIRT-004 | Chờ inventory bản release có Track A; gate báo thiếu JSON tại WSL | §2.1 |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| RAM idle tăng (AI chưa dùng; ORT/DirectML chưa nạp) | 0 MB (± 5) | Chờ working set của app và danh sách module Windows | M-B | Chưa kiểm |
| Khởi tạo runtime | ≤ 300 ms (A/B), ≤ 600 ms (C) | Chờ trace nạp DLL, enumerate adapter và blocklist | M-A/M-B/M-I/CI | Chưa kiểm |
| Session cold Track A | ≤ 1,5 s GPU B; ≤ 0,8 s CPU | Lock chưa có model ship; cần trace cả kiểm SHA lần đầu | M-B | Chưa kiểm |
| Canary | ≤ 50 ms, 1 lần mỗi cấu hình/driver | Chờ trace GPU Track A | M-B | Chưa kiểm |
| sha256 | ≥ 400 MB/s | 1.140,1 MB/s, registry xác minh file tổng hợp 20 MB, cache xác minh trống | WSL release; M-B chưa đo | Đạt WSL |
| Overhead run | ≤ 2 ms p95 | 0,073 ms p95, 2.000 yêu cầu tensor 256² × 3, backend không tính toán | WSL release; M-B chưa đo | Đạt WSL |
| VRAM AI / Track A resident | ≤ ai_budget / ≤ 300 MB | Chờ DXGI và workload Track A | M-B | Chưa kiểm |
| RAM AI CPU (Track A) | ≤ 250 MB | Chờ working set CPU EP với model Track A | M-B | Chưa kiểm |
| Unload idle | > 60 s và giải phóng trong 1 s sau mốc; VRAM ≤ 20 MB (AC-M02-09) | Đã kiểm đồng hồ giả; chờ VRAM và session trên Windows | WSL / M-B | Chưa kiểm trên máy chuẩn |
| Hủy | ≤ 200 ms | ≤ 200 ms (ngưỡng trong test, backend giả, T-M02-09) | WSL | ✔ |
| Kích thước runtime DLL / Track A bundled / model tải rời | ≤ 150 MB / ≤ 25 MB / ≤ 600 MB | Chờ inventory artifact cài đặt và gói phát hành model; 0 entry ship trong lock hiện tại | CI | Chưa kiểm |
| Progress tải model / resume | ≥ 2 sự kiện/s / không tải lại phần đã có | Đã kiểm resume mock CDN 200 KB (T-M02-05/11); chờ tốc độ sự kiện trên luồng tải thật | WSL / M-B | Chưa kiểm trên máy chuẩn |
| Kết nối Air-gapped / dữ liệu ảnh, landmark, mask gửi đi | 0 kết nối / 0 byte | 0 request ở IPC với CDN giả (T-M02-11); chờ bộ đếm native và kết quả mask M03/M04 | WSL / M-B | Chưa kiểm trên máy chuẩn |
| 0 panic / 1.000 lỗi giả lập | 0 | 0 (backend giả, T-M02-07) | WSL | ✔ |

### 2.1 Chạy lại T-M02-16

- **PERF-001/002/004.** Chạy `cargo test --release -p literaw-ai --bench qa -- --ignored --nocapture` với `LITERAW_AI_PERF_EVIDENCE` trỏ đến JSON do QA tổng hợp từ trace theo từng máy. Mỗi mục `M-I`, `M-B`, `M-A`, `CI` có `source` dẫn tới trace hoặc inventory, kèm định danh build, model, adapter và driver trong nguồn. Tên trường và đơn vị được khai báo trong `crates/literaw-ai/benches/qa.rs`. Đo MB thập phân; lấy đỉnh giữa các model Track A cho các trường `max_*`, so working set với build đối chứng khi idle, và kiểm thời điểm unload cùng số session/VRAM tại mốc 61 s. CI đo working set/module lúc idle, RAM khi dùng CPU và ghi WARP rơi về CPU, tổng byte DLL thực tế trong installer, tổng byte model đóng gói và tải rời. Giữ trace nguồn để QA/TL duyệt.
- **PERF-003.** Chạy `cargo bench -p literaw-ai --bench service` trên từng máy. Lượt WSL báo `sha256_file_20mb: 1140.1 MB/s` và `infer_overhead_256x256x3 p95: 72.918µs`; cả hai đạt ngưỡng. Chưa có số M-I/M-B/M-A/CI.
- **E2E-001…003.** Chạy `pnpm exec playwright test e2e/ai/runtime.spec.ts --workers=1 --output=target/e2e-ai` từ gốc repo trên Windows với tauri-driver, `SHELL_APP` là exe release, `LITERAW_AI_E2E_MODEL` là ID model tải rời đã duyệt. `LITERAW_AI_CONSENT_CAPTURE` là JSON tổng hợp trace ETW/CDN và IPC cho lượt bấm tải; `LITERAW_AI_AIR_GAPPED_CAPTURE` là JSON tổng hợp lượt M03/M04 trên cùng ảnh tổng hợp khi bật/tắt firewall, gồm kiểm gói hợp lệ và gói lạ qua hộp thoại native. Dùng các trường trong `e2e/ai/runtime.spec.ts`. `LITERAW_AI_RELEASE_NOTICES` trỏ đến `THIRD_PARTY_NOTICES.txt` trong artifact. Harness chạy UI và IPC thật; QA thu các phép đo ngoài WebView2. WSL phát hiện đủ ba TC và cả ba báo thiếu Windows WebView2.
- **Còn mở.** M-I/M-B/M-A, WARP trên CI, native E2E và ký duyệt QA/TL. Chưa có dữ liệu GPU của M02 cho Q5 hoặc parity đủ điều kiện thêm `directml` (DEC-052).

## 3. Provider/fallback theo máy
| Máy | Adapter chọn | Precision | Canary | Fallback xảy ra? | Ghi chú blocklist |
|---|---|---|---|---|---|
| M-I | Intel iGPU (máy yêu cầu) | Chưa kiểm | Chưa kiểm | Chưa kiểm | Chờ Windows ma trận (BLK-007) |
| M-B | GTX 1650 (máy yêu cầu) | Chưa kiểm | Chưa kiểm | Chưa kiểm | Chờ Windows ma trận (BLK-007) |
| M-A | RTX 3060 (máy yêu cầu) | Chưa kiểm | Chưa kiểm | Chưa kiểm | Chờ Windows ma trận (BLK-007) |
| M-10 (Win10 22H2) | Chưa kiểm | Chưa kiểm | Chưa kiểm | Chưa kiểm | Chờ Windows ma trận (BLK-007) |
| CI (WARP/CPU) | Chưa kiểm ở T-M02-16 | Chưa kiểm | Chưa kiểm | Chưa kiểm | Chờ trace ci-smoke |
| Máy dev, Windows 11 (T-M02-06, model 2 node) | RTX 5070 Ti, driver 32.0.16.2124 | fp32 | Đạt | Không | Không cần |
| Máy dev, Windows 11 (T-M02-06, model 2 node) | AMD Radeon iGPU, driver 32.0.21045.35002 | fp32 | Đạt | Không | Không cần |
| Máy dev, Windows 11 (T-M02-06, model 2 node) | WARP | fp32 | Không chạy tới | Có, về CPU (DirectML báo `C0262002`) | Bị loại sẵn |

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key (`common.settings.ai.*`, `common.dialog.model_download.*`, `common.status.ai.*`, `common.about.models.*`)  - [ ] tooltip ≤ 80 ký tự  - [ ] guide `13-ai-va-quyen-rieng-tu`  - [ ] dialog bàn phím/aria/tương phản

## 5. Hiến chương
- [ ] 1 offline/không gửi dữ liệu khuôn mặt  - [ ] 2 thu hồi không phá dữ liệu  - [ ] 3 RAM idle/VRAM  - [ ] 8 gate CI + runtime, notices  - [ ] 12 ký lock, sha256, không panic  - [ ] 13 ADR-013 tham chiếu, CHG schema v2 duyệt

## 6. Vấn đề tồn đọng & ngoại lệ
- Q1–Q14 → đã đóng ở CHG-0029 (spec §9); hạng mục đo (Q5, gate DirectML — DEC-052) ghi ở §2–3.
- **Câu hỏi mở (T-M02-03):** theo đúng chữ REQ-M02-02, entry YELLOW không có `approval` bị chặn cả khi `dev_only` + `dev-models`. Hai entry F03 trong `models/models.lock.json` thuộc dạng này, nên build dev sẽ không nạp được chúng. → Quyết định 2026-12-22: giữ nguyên REQ-M02-02, không miễn trừ `dev_only`; test dùng lock giả.
- **Câu hỏi mở (T-M02-03):** `literaw-core` đang phụ thuộc `literaw-ai` (chưa dùng), còn T-M02-04 cần `literaw-ai` dùng kiểu của `literaw-core::ai`. Phải gỡ cạnh `core → ai` (và kiểm `retouch → ai`) trước T-M02-04, nếu không sẽ thành vòng. → Đã giải quyết bằng CHG-0037: kiểu nằm ở `literaw-ai::runtime`, `literaw-ai` không phụ thuộc `literaw-core`.
- **Câu hỏi mở (T-M02-08):** REQ-M02-14 cho "model kém ưu tiên" chạy CPU, còn plan §2.6 chỉ định nghĩa LRU. `SessionPool` đang theo LRU: giải phóng session không bận cũ nhất rồi mới chuyển model sang CPU, nên job nền có thể đẩy model tương tác đang rảnh khỏi GPU. `Priority` chưa có mã (T-M02-09); cần quyết định ở đó có giữ chỗ cho model tương tác không. → T-M02-09 giữ nguyên LRU: giữ chỗ phải sửa `pool/`, ngoài mục Files. Vẫn cần quyết định.
- **Câu hỏi mở (T-M02-09):** plan §2.5 ghi "hạ ưu tiên job nền" khi frame > 50 ms, nhưng nền đã là mức thấp nhất. Đang hiểu là hoãn: không bắt đầu yêu cầu nền mới trong 250 ms kể từ frame chậm. Con số 250 ms là tạm chọn, cần duyệt.
- **Tồn đọng (T-M02-09):** `RenderScheduler` chưa gọi `FrameListener::frame_rendered`, app chưa hiện thực `service::Host`, và `ModelRegistry` chưa cho đọc `blocklist` mà `Host::blocklist` cần. `runtime_info` và `unload_idle` của contract chưa có: pool tự giải phóng session sau 60 s, còn `ai_get_runtime` (T-M02-11) cần nhiều trường hơn contract.
- **Tồn đọng (T-M02-08):** app chưa có `SessionPool`, nên `VramBudgeter::resident_mb()` (MB thập phân) chưa được gán vào `MachineInfo.ai_resident_vram` (byte). Task nối `SessionPool` vào app phải làm việc này.
- **Tồn đọng bảo mật (review #247, ghi ở T-M02-07):** `ModelStore` băm file rồi trả về đường dẫn; ORT sẽ mở lại đường dẫn đó, nên file có thể bị thay giữa hai bước. Chưa có mã ORT nào dùng `ResolvedModel.path`. T-M02-06 cần đọc file một lần, băm và tạo session từ chính các byte đó; việc này đổi `ResolvedModel` trong `contracts/ai_runtime.rs` nên có thể cần CHG. → Đã xử lý ở T-M02-06: `OrtBackend` đọc file một lần, so với `ResolvedModel.file.sha256` rồi tạo session từ chính các byte đó; contract không đổi.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  AI Eng: ___  Legal: ___
