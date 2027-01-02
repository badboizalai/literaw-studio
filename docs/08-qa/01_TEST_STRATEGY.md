# 01 — Chiến lược kiểm thử (Test Strategy) — LiteRAW Studio

- **Mục đích:** Định nghĩa cách LiteRAW Studio được kiểm thử từ unit đến beta UAT, đảm bảo đạt các cam kết cốt lõi (nhẹ, dễ dùng, đẹp chuẩn Á, offline-first, VI/EN tức thì).
- **Phạm vi:** Toàn bộ ứng dụng desktop Windows (Rust core, wgpu, ONNX AI, Tauri v2 + Svelte 5 UI), installer NSIS, dịch vụ phụ trợ tùy chọn (update, license, crash report).
- **Chủ sở hữu:** QA/Release Engineer (phối hợp Tech Lead, Imaging Scientist, AI Engineer, Frontend).
- **Trạng thái:** Draft
- **Liên kết:** `02_UNIT_TEST_PLAN.md`, `03_INTEGRATION_TEST_PLAN.md`, `04_GOLDEN_IMAGE_VISUAL_REGRESSION.md`, `05_E2E_UAT_PLAN.md`, `06_PERFORMANCE_TEST_PLAN.md`, `07_TEST_DATA_MANAGEMENT.md`, `08_QA_CHECKLISTS.md`, `../PROJECT_BRIEF.md`, `../06-research/04_TECH_STACK.md`, `../06-research/06_FEATURE_MATRIX.md`

---

## 1. Nguyên tắc chất lượng

1. **Pipeline ảnh là sản phẩm**: sai màu 1 ΔE ở mọi người dùng tệ hơn crash hiếm gặp. Golden-image là "hợp đồng" quan trọng nhất.
2. **Shift-left**: logic thuần (toán màu, curve, preset parser) kiểm thử ở unit/property test; GPU/UI chỉ kiểm thử những gì unit không bắt được.
3. **Determinism**: mọi test pipeline dùng seed cố định, CPU reference implementation là "oracle" cho shader WGSL.
4. **Non-destructive là bất biến**: không test nào được phép (và không code nào được) sửa file RAW gốc; có test kiểm tra hash file gốc trước/sau.
5. **Offline-first**: toàn bộ test chức năng chạy không cần mạng; test mạng dùng mock server.
6. **Dữ liệu thật, đa dạng**: bộ ảnh có da châu Á đa dạng (xem `07_TEST_DATA_MANAGEMENT.md`) để tránh bias retouch/AI.

## 2. Kim tự tháp kiểm thử (Test Pyramid)

```
                 /\            Beta UAT + Exploratory (thủ công)        ~2%
                /  \           E2E (Playwright + tauri-driver)          ~5%
               /----\          Golden-image / visual regression         ~8%
              /------\         Integration + Contract (IPC, ONNX, IO)   ~20%
             /--------\        Unit + Property + Snapshot (Rust & TS)   ~65%
            /__________\       (tỷ lệ theo số test case, không theo thời gian)
```

Ngân sách thời gian CI mục tiêu: PR check <= 15 phút (unit + integration nhanh + lint); nightly <= 90 phút (golden full, fuzz ngắn, perf smoke); weekly: perf full, GPU matrix, fuzz dài.

## 3. Các mức kiểm thử

| # | Mức | Mục tiêu | Công cụ | Tần suất | Chủ sở hữu |
|---|---|---|---|---|---|
| L1 | Unit (Rust) | Hàm thuần: màu, curve, HSL, WB, parser | `cargo test`, `cargo-nextest`, `insta`, `proptest` | Mỗi commit | Dev |
| L1b | Unit (TS/Svelte) | Component, store, i18n, tooltip | Vitest + `@testing-library/svelte` | Mỗi commit | Frontend |
| L2 | Integration | LibRaw per camera, pipeline CPU vs GPU, ONNX, IO/sidecar | `cargo test --test`, nextest, `tempfile` | Mỗi PR (nhanh) / nightly (đầy đủ) | Dev + QA |
| L3 | Contract (IPC) | Schema command/event Tauri giữa UI và core không vỡ | `specta`/`ts-rs` sinh type + snapshot JSON schema, Vitest contract tests, `insta` | Mỗi PR | Frontend + Core |
| L4 | Golden-image / Visual regression | Output pixel đúng chuẩn | harness riêng (`xtask golden`), ΔE2000, SSIM, `insta` cho metric JSON | Nightly + PR chạm shader/pipeline | Imaging + QA |
| L5 | E2E | Luồng người dùng thật trên app build | Playwright + `tauri-driver` (WebDriver, WebView2) | Nightly + release | QA |
| L6 | Performance / Benchmark | Vi benchmark + so sánh Lightroom | `criterion`, `tracing` + Tracy, WPR, PresentMon | Weekly + trước release | QA + Core |
| L7 | Memory / Leak | RAM idle/peak, rò rỉ VRAM/handle | `dhat`, `heaptrack` (WSL), Windows Performance Recorder, soak test 4h | Weekly | QA |
| L8 | GPU compatibility | Chạy đúng trên iGPU/dGPU các hãng | Ma trận phần cứng thật + self-hosted runner | Mỗi RC | QA |
| L9 | AI model accuracy | Chất lượng mask/landmark/inpaint/denoise | Bộ eval có nhãn, metric IoU/NME/PSNR/LPIPS | Khi đổi model/version | AI Engineer |
| L10 | i18n / L10n | Đủ key, không tràn UI, đúng ngữ pháp VI/EN | script completeness, pseudo-locale, screenshot diff | Mỗi PR chạm locale + release | Frontend + QA |
| L11 | Accessibility (a11y) | Bàn phím, contrast, ARIA, screen reader | `axe-core` (qua `@axe-core/playwright`), kiểm tra tay NVDA | Nightly + release | Frontend + QA |
| L12 | Installer / Upgrade | Cài mới, nâng cấp, gỡ, rollback | VM sạch (Windows 10/11), script PowerShell, Hyper-V snapshot | Mỗi RC | Release Eng |
| L13 | Security | Parser an toàn, supply chain, update/license | `cargo-fuzz`, `cargo-audit`, `cargo-deny`, `cargo-geiger`, SAST (CodeQL), kiểm tra chữ ký | Mỗi PR (audit) / weekly (fuzz) | QA + Tech Lead |
| L14 | Exploratory | Tìm lỗi ngoài kịch bản | Session-based test (charter 60–90 phút) | Mỗi sprint | QA |
| L15 | Beta UAT | Xác nhận giá trị với photographer thật | Closed beta 30–50 người VN, khảo sát SUS/NPS | Phase 6 | PM + QA |

## 4. Công cụ chi tiết theo mức

### 4.1 Rust
- **`cargo test` / `cargo nextest`**: nextest chạy song song, retry flaky có kiểm soát (`retries = 0` cho unit; `retries = 1` cho test GPU, mọi retry được log và tính vào "flaky budget").
- **`insta`**: snapshot cho serialize preset/sidecar JSON, kết quả parse `.xmp`, metric golden. Quy trình `cargo insta review` bắt buộc reviewer.
- **`proptest`**: property: curve monotone, WB round-trip, ma trận khả nghịch, roundtrip JSON, clamp, bất biến không NaN/Inf.
- **`criterion`**: benchmark micro (demosaic, curve LUT bake, HSL, tile blur). Lưu baseline, CI cảnh báo khi chậm > 7%.
- **`cargo-fuzz` (libFuzzer)**: targets: parser RAF/ARW/CR3/NEF metadata, `.xmp` parser, `.cube` parser, sidecar JSON, preset import. Corpus từ file mẫu cắt ngắn/biến đổi. Chạy ASAN. Nightly 10 phút/target, weekly 2h/target. Mọi crash = S1.
- **`cargo-llvm-cov`**: coverage line + branch (nightly toolchain), báo cáo lcov upload Codecov/HTML artifact.
- **`cargo-mutants`** (tùy chọn, hàng tháng) cho crate `color`, `curves` để đo chất lượng test.
- **`wgpu` test**: chạy shader trên adapter `llvmpipe`/WARP (software) trong CI cho parity tolerance rộng; adapter thật trên self-hosted runner.

### 4.2 Frontend (TS/Svelte 5)
- **Vitest** + `@testing-library/svelte` + `jsdom`/`happy-dom`: component, store, i18n, tooltip.
- **Mock IPC**: `@tauri-apps/api/mocks` (`mockIPC`) để test component không cần core.
- **`svelte-check`, `eslint`, `prettier`, `tsc --noEmit`** là gate.
- **Playwright**: chạy với `tauri-driver` (WebDriver) cho app thật; chạy với `vite preview` + mockIPC cho test UI nhanh trên Chromium.
- **`@axe-core/playwright`**: scan a11y mỗi màn hình chính.

### 4.3 Khác
- **Windows Performance Recorder (WPR/WPA)**, **PresentMon**, **Tracy** + `tracing`: xem `06_PERFORMANCE_TEST_PLAN.md`.
- **Git-LFS** cho ảnh tham chiếu; **DVC/S3 (R2)** tùy chọn cho RAW lớn (xem `07`).
- **GitHub Actions**: `windows-latest` (chính), `ubuntu-24.04` (unit/core, WSL tương đương), self-hosted Windows runner có GPU (nightly GPU).

## 5. Mục tiêu coverage theo crate

(Giả định workspace crates; đổi tên theo `../04-architecture`.)

| Crate / module | Line cov | Branch cov | Ghi chú |
|---|---|---|---|
| `lr-color` (WB, ma trận, colorspace, ΔE) | >= 95% | >= 90% | Toán thuần, bắt buộc property test |
| `lr-curves` (curve, tone, HSL, color grading) | >= 95% | >= 90% | Monotonic/continuity |
| `lr-preset` (preset JSON, .xmp, .cube, sidecar, migration) | >= 92% | >= 88% | + fuzz |
| `lr-raw` (wrapper LibRaw, metadata, orientation) | >= 80% | >= 70% | FFI khó cover; bù bằng integration per camera |
| `lr-pipeline` (graph, cache node, tile planner) | >= 88% | >= 80% | Test invalidation cache |
| `lr-gpu` (wgpu host code, shader dispatch) | >= 70% | >= 60% | Shader kiểm bằng parity/golden, không tính line |
| `lr-ai` (ONNX session, pre/post-process) | >= 80% | >= 70% | Pre/post cover cao, model chạy ở integration |
| `lr-retouch` (heal, smooth, mask logic) | >= 85% | >= 75% | |
| `lr-io` (đọc/ghi, export, SQLite cache) | >= 88% | >= 80% | Concurrency test |
| `lr-ipc` (command layer Tauri) | >= 85% | >= 75% | Contract snapshot |
| `lr-update`, `lr-license` | >= 90% | >= 85% | An toàn quan trọng |
| Frontend `src/lib/**` (store, i18n, utils) | >= 90% | >= 80% | Vitest v8 coverage |
| Frontend components | >= 75% | >= 65% | |
| **Toàn workspace (tối thiểu)** | **>= 85%** | **>= 75%** | Gate PR: không giảm > 0.5% so với main |

Coverage là điều kiện cần, không đủ: module `color`/`curves` còn phải qua mutation score >= 70%.

## 6. Môi trường kiểm thử

| Env | Mô tả | Dùng cho |
|---|---|---|
| ENV-DEV | WSL Ubuntu 24.04 (Rust, Node), llvmpipe/Mesa Vulkan | Unit, integration CPU, fuzz, dev |
| ENV-CI-LINUX | GitHub Actions ubuntu-24.04 | Unit, lint, coverage, fuzz ngắn, snapshot |
| ENV-CI-WIN | GitHub Actions windows-latest (WARP/software D3D12) | Build release, integration Windows, installer smoke, E2E headless |
| ENV-GPU | Self-hosted Windows 11 runner + GPU thật (xem ma trận `06`) | Parity GPU, golden GPU, perf |
| ENV-VM-CLEAN | Hyper-V VM Windows 10 22H2 / 11 23H2/24H2 sạch, snapshot | Installer/upgrade/uninstall, WebView2 vắng mặt |
| ENV-MOCK | Mock server (axum/wiremock) cho update, license, crash | Integration mạng |
| ENV-BETA | Máy thật của beta tester | UAT |
| ENV-STG | Update/license endpoint staging (Terraform root `infra/envs/staging`) | Test update thật trước release |

## 7. Tiêu chí vào / ra (Entry / Exit Criteria)

### 7.1 Theo giai đoạn
| Giai đoạn | Entry | Exit |
|---|---|---|
| Sprint (feature done) | Code review xong, test viết kèm, CI xanh | Coverage không giảm, 0 bug S1/S2 mở thuộc feature, tooltip + i18n key đủ (DoD) |
| Alpha (nội bộ, cuối Phase 3) | Pipeline + retouch cơ bản chạy, golden baseline v0 | 0 S1; <= 5 S2; golden pass 100% module đã có; crash-free sessions nội bộ >= 98% |
| Beta (Phase 6) | Feature-complete MVP, installer chạy, i18n 100% key | Xem 7.2 |
| Release Candidate | Beta exit đạt, freeze code | Xem 7.3 |
| GA 1.0 | RC đạt | Sign-off QA + PM + Tech Lead |

### 7.2 Beta exit
- 0 bug S1 mở, 0 S2 mở không có workaround được duyệt.
- Crash-free sessions >= 99.0% (telemetry opt-in + báo cáo tay).
- SUS trung bình >= 75, NPS >= +30, >= 80% task UAT hoàn thành không trợ giúp.
- Perf đạt NFR (RAM idle < 400MB, mở preview < 1.5s) trên >= 90% máy beta.

### 7.3 Release exit (RC → GA)
- Toàn bộ checklist `08_QA_CHECKLISTS.md` mục Release đạt.
- Golden 100% pass hoặc sai khác đã được Imaging Scientist phê duyệt bằng chữ ký.
- Không regression perf > 10% so với baseline đã ký.
- GPU matrix: mọi GPU Tier-1 pass; Tier-2 không có S1/S2.
- Security: 0 lỗ hổng cao/critical (cargo-audit/deny), fuzz 7 ngày không crash mới, installer đã ký (code signing) và quét AV (VirusTotal) sạch.
- Installer: cài mới/nâng cấp/gỡ pass trên Win10 22H2, Win11 23H2, Win11 24H2.
- Tài liệu: sổ hướng dẫn VI/EN khớp bản build; license bên thứ ba (LibRaw LGPL, ONNX models) kiểm tra xong.

## 8. Định nghĩa mức độ nghiêm trọng & ưu tiên lỗi

### 8.1 Severity (tác động kỹ thuật)
| Mức | Định nghĩa | Ví dụ |
|---|---|---|
| **S1 – Blocker/Critical** | Crash, mất/hỏng dữ liệu ảnh gốc hoặc sidecar, treo >30s, lỗ hổng bảo mật, không cài/không mở được, sai màu nghiêm trọng hàng loạt | Ghi đè file RAW; export ra ảnh đen; app crash khi mở RAF |
| **S2 – Major** | Tính năng chính hỏng, không có workaround dễ; sai ΔE vượt ngưỡng đáng kể; perf tệ hơn NFR > 50% | Mask AI không chạy; slider lag > 500ms; export treo ở ảnh 61MP |
| **S3 – Minor** | Tính năng phụ lỗi hoặc có workaround; lệch nhỏ | Tooltip sai vị trí; sao không lưu khi undo |
| **S4 – Trivial/Cosmetic** | Thẩm mỹ, typo, căn lề | Sai dấu tiếng Việt 1 chỗ, icon lệch 1px |

### 8.2 Priority (thứ tự xử lý, do PM/Tech Lead gán)
| Mức | Ý nghĩa | SLA sửa |
|---|---|---|
| **P0** | Chặn release/dừng làm việc | Trong 24h, hotfix |
| **P1** | Phải sửa trong sprint hiện tại | <= 1 sprint |
| **P2** | Sửa trước GA | Trước RC |
| **P3** | Nice-to-have/backlog | Sau GA |

Ma trận mặc định (có thể điều chỉnh theo ngữ cảnh): S1→P0; S2→P1; S3→P2; S4→P3. Lỗi S3 xuất hiện ở onboarding/one-click flow có thể nâng lên P1 vì ảnh hưởng ấn tượng đầu.

### 8.3 Vòng đời lỗi
`New → Triaged → In Progress → Fixed (in build X) → Verified → Closed`; hoặc `Won't Fix / Duplicate / Cannot Reproduce / Deferred`. Mỗi lỗi S1/S2 sau fix phải có test tái hiện (regression test) trước khi đóng.

## 9. Chiến lược theo rủi ro (trọng điểm)

| Rủi ro (liên kết RISK-xxx) | Giảm thiểu bằng test |
|---|---|
| LibRaw FFI crash/UB với RAW lỗi | Fuzz + sandbox decode trong thread riêng, test file hỏng/cắt ngắn |
| Khác biệt GPU driver → màu khác | Parity CPU vs GPU, ma trận GPU, ΔE tolerance, golden theo adapter |
| X-Trans demosaic chậm/artifact | Golden riêng RAF, benchmark, ảnh chart độ phân giải |
| AI model bias da châu Á | Bộ eval đa dạng skin tone (Fitzpatrick II–V, Monk), chỉ số theo nhóm |
| i18n tràn chữ tiếng Việt (dấu, dài) | Pseudo-locale, screenshot diff, kiểm key |
| Memory leak khi chỉnh lâu/batch | Soak 4h + batch 200 ảnh, theo dõi RAM/VRAM |
| Update/license lỗi khóa user | Mock server fail-modes, test offline không grace, license hợp lệ offline vô hạn (DEC-140) |
| Cross-compile `.exe` từ WSL lệch CI | Build chính chỉ từ CI windows-latest; cross-compile smoke-only |

## 10. Quản lý flaky test
- Test flaky bị gắn tag `#[ignore = "flaky: ISSUE-123"]` + ticket, hạn sửa 1 sprint; tỉ lệ flaky mục tiêu < 1%.
- Retry chỉ ở test GPU/E2E, luôn báo cáo.

## 11. Báo cáo & chỉ số QA
Dashboard hàng tuần: pass rate, coverage, defect density (bug/KLOC), escaped defects (bug ngoài beta/GA), MTTR S1/S2, flaky rate, perf trend, golden drift, crash-free %.

## 12. Vai trò & trách nhiệm
| Vai trò | Trách nhiệm test |
|---|---|
| QA/Release Eng | Chiến lược, E2E, perf, installer, UAT, báo cáo |
| Tech Lead/Core | Unit/integration core, fuzz, review test |
| Imaging Scientist | Golden approval, ngưỡng ΔE, dữ liệu màu |
| AI Engineer | Eval model, bias audit |
| Frontend/UX | Vitest, a11y, i18n, tooltip |
| PM | Duyệt exit criteria, quản lý beta |
| Trend Curator | Duyệt thẩm mỹ preset/trend pack (acceptance thủ công) |
