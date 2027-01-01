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
| Lock `schema_version` / `lock_seq` | … / … |
| `{MODELS_HOST}` (Q3) | … |

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-M02-01 | 01, 02, 03 | TC-UNIT-AIRT-001, TC-INT-AIRT-001 | Một phần: UNIT-001 đạt; INT-001 chưa làm | `cargo test -p literaw-core --test ai_gate` (T-M02-03) |
| AC-M02-02 | 04 | TC-INT-AI-009, TC-INT-AIRT-002 | Một phần: registry và `ai_model_ensure` đạt; TC-INT-AIRT-002 riêng chưa làm | `cargo test -p literaw-ai --test registry` (T-M02-04); `cargo test -p literaw-app --test ai_ipc` (T-M02-11) |
| AC-M02-03 | 05 | TC-UNIT-AIRT-002 | Đạt (khóa test; khóa thật chưa nhúng) | `cargo test -p literaw-ai --test registry` (T-M02-04) |
| AC-M02-04 | 06, 07 | TC-E2E-AIRT-001, TC-INT-AIRT-003 | Một phần: INT-003 đạt (mock CDN, file 200 KB); E2E-001 chưa làm | `cargo test -p literaw-app --test ai_ipc` (T-M02-11) |
| AC-M02-05 | 07, 08 | TC-INT-AIRT-004, TC-INT-AIRT-005 | Một phần: resume, sai sha, HTTP lỗi/redirect đạt với mock CDN (file 200 KB, chưa phải 50 MB) | `cargo test -p literaw-ai --test download` (T-M02-05); `cargo test -p literaw-app --test ai_ipc` (T-M02-11) |
| AC-M02-06 | 09, 10, 17 | TC-E2E-AIRT-002, TC-INT-AIRT-006 | Một phần: INT-006 đạt (Air-gapped 0 request, gói lạ, zip-slip); E2E-002 chưa làm | `cargo test -p literaw-app --test ai_ipc` (T-M02-11) |
| AC-M02-07 | 11, 22 | TC-INT-AIRT-007 | Một phần: thứ tự provider và DirectML trên 2 GPU thật đạt (model 2 node tự sinh); `ai_get_runtime` và `gpu.switch` chưa làm | `cargo test -p literaw-ai --test provider -- --ignored` trên Windows (T-M02-06) |
| AC-M02-08 | 12, 13 | TC-INT-AI-007, TC-INT-AIRT-008 | Một phần: fallback runtime, canary và `ai-health.json` đạt với lỗi giả lập, cả khi chạy qua `InferenceService`; app chưa phát `ai://runtime-changed` (chưa có `InferenceService` trong app) | `cargo test -p literaw-ai --test fallback --test provider --test service` (T-M02-07, T-M02-06, T-M02-09) |
| AC-M02-09 | 14, 15 | TC-INT-AI-008, TC-PERF-AIRT-001 | Một phần: INT-008 đạt với backend, đồng hồ và VRAM giả; chưa kiểm danh sách DLL thật với `OrtBackend`, PERF-001 (VRAM/RAM thật) chờ T-M02-16 | `cargo test -p literaw-ai --test pool` (T-M02-08) |
| AC-M02-10 | 16 | TC-INT-AIRT-009 | Một phần: thứ tự ưu tiên, latest-wins và hủy đạt với backend giả; `job://cancelled` của tải model đã nối, chưa có test riêng | `cargo test -p literaw-ai --test service` (T-M02-09) |
| AC-M02-11 | 19 | TC-INT-AIRT-010 | Một phần: chặn chạy mới, không đụng file mask; mở/export với `AiResultCache` chờ T-M02-10 | `cargo test -p literaw-ai --test registry` (T-M02-04) |
| AC-M02-12 | 20 | TC-UNIT-AIRT-003 | Đạt ở mức cache (khóa P02, LRU, file hỏng, purge; fuzz header 5 phút ≈ 27,6 triệu lần, 0 crash); app chưa nối `AiResultCache` | `cargo test -p literaw-ai --test cache`; `cargo +nightly fuzz run ai_cache_header` (T-M02-10) |
| AC-M02-13 | 21, 23 | TC-E2E-AIRT-003, TC-UNIT-AIRT-004 | Một phần: UNIT-004 đạt; bảng About đạt ở mức component với IPC giả (mục Cài đặt "Giới thiệu"); E2E-003 trên Windows chưa làm, `THIRD_PARTY_NOTICES` chờ T-D07-05 | `cargo test -p literaw-core --test ai_gate` (T-M02-03); `pnpm -C ui exec vitest run --configLoader runner src/lib/about` (T-M02-14) |
| AC-M02-14 | 24 | TC-INT-AIRT-011 | Chưa chạy: test và workflow đã viết, máy dev không có pip nên chờ CI `model-qa`. Lock trong repo còn v1 (chưa có `io.canary.tol`, dùng dung sai tạm); phát hành R2 chưa chạy | `python -I models/scripts/parity.py --self-test` trong `model-qa.yml` (T-M02-15) |
| AC-M02-15 | 26 | TC-UNIT-AIRT-009 | Một phần: `ModelState` ≠ `Ready`; cờ `batch-face-group` chưa làm | `cargo test -p literaw-ai --test registry` (T-M02-04) |
| (unit) | — | TC-UNIT-AIRT-005 | Đạt | `cargo test -p literaw-ai --test provider` (T-M02-06) |
| (unit) | — | TC-UNIT-AIRT-006 | Đạt | `cargo test -p literaw-ai --test download` (T-M02-05) |
| (unit) | — | TC-UNIT-AIRT-007 | Đạt: lock v1 dev và ví dụ v2 (hash placeholder được thay bằng giá trị giả) | `cargo test -p speclint --test models_v2` (T-M02-01) |
| (unit) | 06, 13, 22 | TC-UNIT-AIRT-008 | Đạt (11 test Vitest, IPC giả lập) | `pnpm -C ui exec vitest run src/lib/ai` (T-M02-12) |
| (perf) | — | TC-PERF-AIRT-001…004 (§2) | … | … |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| RAM idle tăng (AI chưa dùng) | 0 MB (± 5) | … | M-B | … |
| Khởi tạo runtime | ≤ 300 ms (A/B), ≤ 600 ms (C) | … | M-A/M-B/M-I | … |
| Session cold Track A | ≤ 1,5 s GPU B; ≤ 0,8 s CPU | … | M-B | … |
| Canary | ≤ 50 ms | … | M-B | … |
| sha256 | ≥ 400 MB/s | … | M-B | … |
| Overhead run | ≤ 2 ms p95 | 0,075 ms p95 (máy dev, WSL, model rỗng, T-M02-09); M-B chưa đo | M-B | … |
| VRAM AI / Track A resident | ≤ ai_budget / ≤ 300 MB | … | M-B | … |
| RAM AI CPU (Track A) | ≤ 250 MB | … | M-B | … |
| Hủy | ≤ 200 ms | ≤ 200 ms (ngưỡng trong test, backend giả, T-M02-09) | WSL | ✔ |
| Kích thước runtime DLL / Track A bundled | installer ≤ 150 MB / ≤ 25 MB | … | CI | … |
| 0 kết nối khi Air-gapped | 0 | … | M-B | … |
| 0 panic / 1.000 lỗi giả lập | 0 | 0 (backend giả, T-M02-07) | WSL | ✔ |

## 3. Provider/fallback theo máy
| Máy | Adapter chọn | Precision | Canary | Fallback xảy ra? | Ghi chú blocklist |
|---|---|---|---|---|---|
| M-I | … | … | … | … | … |
| M-B | … | … | … | … | … |
| M-A | … | … | … | … | … |
| M-10 (Win10 22H2) | … | … | … | … | … |
| CI (WARP/CPU) | … | … | … | … | ci-smoke |
| Máy dev, Windows 11 (T-M02-06, model 2 node) | RTX 5070 Ti, driver 32.0.16.2124 | fp32 | Đạt | Không | Không cần |
| Máy dev, Windows 11 (T-M02-06, model 2 node) | AMD Radeon iGPU, driver 32.0.21045.35002 | fp32 | Đạt | Không | Không cần |
| Máy dev, Windows 11 (T-M02-06, model 2 node) | WARP | fp32 | Không chạy tới | Có, về CPU (DirectML báo `C0262002`) | Bị loại sẵn |

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key (`common.settings.ai.*`, `common.dialog.model_download.*`, `common.status.ai.*`, `common.settings.about.models.*`)  - [ ] tooltip ≤ 80 ký tự  - [ ] guide `13-ai-va-quyen-rieng-tu`  - [ ] dialog bàn phím/aria/tương phản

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
