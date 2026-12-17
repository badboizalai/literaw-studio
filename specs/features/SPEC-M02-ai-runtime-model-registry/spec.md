---
id: SPEC-M02
title: "AI runtime: model registry (models/models.lock.json), lazy download CDN + sha256 + chữ ký, license gate runtime, VRAM budget, chọn provider DirectML/WinML/CPU + fallback"
status: Draft            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.2
owner: AI/Retouch Engineer (A/R) · Tech Lead (C) · QA/Release (C — CDN, ký) · Legal (C — license gate) · Frontend/UX (C — dialog tải model)
refs:
  fr: [FR-065, FR-067, FR-078, FR-176, FR-177]
  us: [US-051, US-053, US-100, US-101]
  nfr: [NFR-011, NFR-018, NFR-021, NFR-022, NFR-023, NFR-025, NFR-041, NFR-045, NFR-046, NFR-064, NFR-065]
  adr: [ADR-006, ADR-009, ADR-010]
  dec: [DEC-001, DEC-004, DEC-006, DEC-008, DEC-011, DEC-026, DEC-027]
  risk: [RISK-004, RISK-005, RISK-013]
  blk: [BLK-007, BLK-008, BLK-011]
  depends: [SPEC-F00, SPEC-F03, SPEC-F04, SPEC-F05, SPEC-F06]
  consumers: [SPEC-M03, SPEC-M04, SPEC-M05, SPEC-M06, SPEC-R01, SPEC-R02]
---
# SPEC-M02 — AI runtime: model registry, tải lười, license gate, VRAM budget, provider & fallback

> Thuật ngữ: Concept Clarity §2 (Mask, Offline-first). Hiến chương Điều 1 (offline, ảnh không rời máy), 3 (ngân sách), 8 (license gate), 12 (không panic qua biên, ký số). Kiến trúc: `04-architecture/04_AI_SUBSYSTEM.md` (đọc kèm ghi chú DEC-004), `07_SECURITY_PRIVACY_ARCH.md` §1–2, §7. IPC: `07-engineering/05_API_CONTRACTS.md` §9, SPEC-F04 (`job://*`, `IpcError`). Manifest: **DEC-001** — duy nhất `models/models.lock.json`, schema gốc `SPEC-F00/contracts/models.lock.schema.json`.

## 1. Bối cảnh & mục tiêu
Mọi tính năng AI của 1.0 (face/landmark M03, face/skin parsing M04, subject/sky M05, inpaint M06, denoise) cần **một runtime chung** để: (1) biết model nào được phép chạy (license 3 lớp code/weights/dataset — PROJECT_BRIEF v0.2, Constitution 8.3); (2) lấy file model an toàn (đóng gói sẵn hoặc tải lười một lần từ CDN, sha256 + chữ ký); (3) chọn execution provider tốt nhất trên máy người dùng (DirectML — **đang bảo trì** — hoặc WinML nếu ADR-013 (đề xuất) chọn, luôn có CPU fallback) và rơi về CPU an toàn khi GPU/driver lỗi; (4) không làm vỡ ngân sách VRAM/RAM của pipeline ảnh (NFR-018, RAM idle < 400 MB); (5) không bao giờ gửi ảnh/khuôn mặt ra khỏi máy. SPEC-F03 (spike) đo và đề xuất backend; **M02 hiện thực bản sản phẩm** dựa trên kết quả đó — kết quả spike hiện **chưa có** nên mọi chỗ phụ thuộc được đánh dấu "chờ ADR-013 (đề xuất)" (Q1).

Người hưởng lợi: photographer (AI chạy offline, không bị hỏi lại, không crash khi driver lỗi), AI Eng (thêm model chỉ bằng entry lock + task adapter, NFR-064), Legal/QA (gate tự động, có bằng chứng).

## 2. Phạm vi
- **Trong phạm vi:**
  - Crate `literaw-ai` (01_REPO_STRUCTURE): `ModelRegistry`, `LicenseGate`, `ModelStore` (thư mục model cục bộ), `ModelFetcher` (trait; hiện thực HTTP nằm ở `literaw-app::net` — 07_SEC §2), `ProviderSelector`, `SessionPool`, `VramBudgeter`, `InferenceService` (hàng đợi ưu tiên, hủy), `AiResultCache` (khung chung; định dạng mask cụ thể do M04 định nghĩa).
  - Trait `InferenceBackend`/`Session` chốt từ bản nháp `SPEC-F03/contracts/inference-backend.md` (định nghĩa trong `literaw-core`, hiện thực `ort` ở `literaw-ai`).
  - Mở rộng schema `models/models.lock.json` (**schema_version 2**: phân phối, I/O, yêu cầu runtime, thu hồi, chữ ký) qua **change proposal vào SPEC-F00** (Q2) — giữ một tên file duy nhất theo DEC-001.
  - Ký và kiểm chữ ký lock (ed25519/minisign), chống rollback (`lock_seq`), danh sách thu hồi.
  - Tải lười: hỏi đồng ý, `Range` resume, sha256 streaming, rename nguyên tử, hủy, chế độ Air-gapped, nhập gói model offline.
  - Chọn provider/adapter (DXGI), health-check canary, blocklist driver, fallback chuỗi, ép fp32/CPU theo người dùng.
  - VRAM/RAM budget cho AI + cơ chế unload idle; phối hợp với `NodeCache` của SPEC-P02.
  - IPC `ai_*` (05_API_CONTRACTS §9) + event; i18n/tooltip cho Cài đặt AI, dialog tải model, trang "Model & giấy phép" trong About.
  - Pipeline build/convert/QA model chung (`models/scripts/`, workflow `model-qa.yml`) + phát hành model lên CDN (bucket Terraform `literaw-models`).
- **Ngoài phạm vi (Out of scope):**
  - Tiền/hậu xử lý theo từng model (M03 face, M04 parsing, M05/M06…) — M02 chỉ cung cấp `Session` + tensor.
  - Huấn luyện model (Track B → phụ lục SPEC-M04), quantization int8 (IMP-AI-011, sau 1.0 trừ khi M0x yêu cầu).
  - Worker process cô lập crash driver cho AI (IMP-AI-013) — 1.0 dùng `catch_unwind` + fallback; xem Q9.
  - CUDA/TensorRT/OpenVINO EP (04_AI §1: không dùng).
  - Hạ tầng Terraform chi tiết (SPEC-D0x, `09-devops/04_INFRA_TERRAFORM.md`) — M02 chỉ định nghĩa layout URL + yêu cầu.
  - Telemetry nội dung AI (cấm theo 07_SEC §6).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-M02-01 | Ubiquitous | Hệ thống SHALL dùng **một** manifest `models/models.lock.json` làm nguồn sự thật cho mọi model (dev và ship); bản đóng gói SHALL được nhúng trong binary đã ký Authenticode và chỉ chứa entry `ship: true`. | DEC-001, REQ-F00-16, NFR-045 |
| REQ-M02-02 | Ubiquitous | `LicenseGate` SHALL cho phép tạo session cho một model chỉ khi: có đủ 3 license `code`/`weights`/`dataset` với `evidence`; `verdict` ∈ {GREEN, YELLOW+`approval` còn hạn}; `ship: true` (build release) hoặc `dev_only: true` + feature `dev-models` (build dev); không bị thu hồi. | Constitution 8.3, PROJECT_BRIEF v0.2, REQ-F00-15 |
| REQ-M02-03 | Unwanted | IF một model không qua `LicenseGate` THEN hệ thống SHALL từ chối tải/nạp, trả `E_AI_FAILED{reason:'license_gate', modelId}`, ghi log mức `warn` (không đường dẫn), và tính năng phụ thuộc SHALL chuyển sang phương án fallback do spec tiêu thụ định nghĩa. | Constitution 8.3, 12.1 |
| REQ-M02-04 | Event | WHEN nạp một file model (bundled, tải về hoặc nhập offline) lần đầu trong tiến trình, hệ thống SHALL tính sha256 và so với lock; IF khác THEN SHALL không tạo session, cách ly file (đổi tên `.quarantine`), trả `E_MODEL_INTEGRITY`. | NFR-045, TC-INT-AI-009 |
| REQ-M02-05 | Event | WHEN nhận một bản lock cập nhật từ mạng (model mới/thu hồi), hệ thống SHALL kiểm chữ ký ed25519 bằng public key nhúng (khóa riêng cho model, tách khóa updater/license) và `lock_seq` > `lock_seq` hiện hành; IF sai chữ ký hoặc `lock_seq` không tăng THEN SHALL bỏ bản cập nhật, giữ bản đang có, ghi log. | 07_SEC §1, Constitution 12.3, NFR-041 |
| REQ-M02-06 | Event | WHEN một tính năng cần model chưa có cục bộ (`ai_model_ensure`), hệ thống SHALL phát `ai://model-required {modelId, sizeBytes, license}` và **không** tự tải; việc tải chỉ bắt đầu sau khi người dùng đồng ý trong dialog (tên, dung lượng, giấy phép, câu "Mô hình chạy hoàn toàn trên máy bạn; ảnh không được gửi đi"). | Constitution 1.1, 04_AI §3, §8 |
| REQ-M02-07 | Event | WHEN `ai_model_download{modelId}` được gọi, hệ thống SHALL trả `{jobId}` ≤ 20 ms, tải từng file từ CDN qua HTTPS (chỉ host trong allowlist `literaw-app::net`), ghi `<file>.part`, resume bằng HTTP `Range` + `If-Range`, tính sha256 streaming, kiểm `size` và sha256 trước khi rename nguyên tử; phát `job://progress{kind:'model_download'}` ≤ 10/s và đúng một event terminal. | REQ-F04-10, 04_AI §3, 07_SEC §2 |
| REQ-M02-08 | Unwanted | IF tải lỗi mạng THEN hệ thống SHALL thử lại tối đa 3 lần (backoff 1 s/2 s/4 s, timeout kết nối 10 s) rồi trả `E_MODEL_DOWNLOAD`; IF sha256 sai sau khi tải đủ THEN SHALL xóa `.part`, tải lại từ đầu **một** lần, rồi trả `E_MODEL_INTEGRITY`. | 04_AI §3, 07_SEC §2 |
| REQ-M02-09 | State | WHILE chế độ Air-gapped bật hoặc không có mạng, hệ thống SHALL không mở kết nối nào; `ai_model_download` SHALL trả `E_NETWORK_OFF` và UI SHALL đề xuất "Nhập gói model offline". | 07_SEC §2, NFR-046 |
| REQ-M02-10 | Event | WHEN `ai_model_import_offline{path}` được gọi với gói model, hệ thống SHALL chỉ chấp nhận file có (id, version, sha256) khớp một entry lock hợp lệ qua `LicenseGate`, sao chép vào `ModelStore` nguyên tử; file lạ SHALL bị từ chối (`E_MODEL_INTEGRITY`). | 04_AI §3 |
| REQ-M02-11 | Event | WHEN `InferenceService` khởi tạo lần đầu (lazy, không ở lúc mở app), `ProviderSelector` SHALL liệt kê adapter DXGI, áp blocklist, và chọn provider theo thứ tự đã chốt trong ADR-013 (đề xuất) — mặc định tạm: `DirectML(dGPU VRAM lớn nhất) → DirectML(iGPU) → CPU` — tôn trọng lựa chọn người dùng `performance.ai_provider` (`auto`\|`gpu`\|`cpu`) và adapter. | ADR-006, F03 contract §2, FR-176 |
| REQ-M02-12 | Event | WHEN tạo session GPU lần đầu cho (model, adapter, precision), hệ thống SHALL chạy **canary** (input cố định trong lock, so output với kỳ vọng theo dung sai `io.canary.tol`); IF lỗi/NaN/vượt dung sai THEN SHALL thử fp32 trên cùng adapter, rồi CPU, ghi kết quả vào `ai-health.json` cục bộ (khóa theo driver version) để lần sau bỏ qua cấu hình hỏng. | RISK-005, F03 REQ-F03-06 |
| REQ-M02-13 | Unwanted | IF một lần `run` GPU lỗi, trả NaN/Inf, hoặc mất thiết bị THEN `InferenceService` SHALL chạy lại yêu cầu đó trên CPU (một lần), đánh dấu provider của model là `degraded` cho phiên, phát `ai://runtime-changed {provider, reason}` và không panic qua biên IPC. | Constitution 12.1, TC-INT-AI-007 |
| REQ-M02-14 | Ubiquitous | `VramBudgeter` SHALL giới hạn VRAM AI ở `ai_budget = min(0.4 × DXGI Budget, 1,2 GB)` (Q6 phối hợp với `NodeCache` P02), giữ tối đa 2 model resident, unload session idle > 60 s; IF `requirements.min_vram_mb` > khả dụng THEN SHALL chọn biến thể nhỏ hơn (fp16) hoặc CPU. | 04_AI §1, §4, NFR-018 |
| REQ-M02-15 | Ubiquitous | Khi không có tính năng AI nào được dùng trong phiên, hệ thống SHALL không nạp ORT/DirectML DLL và không tạo session (RAM idle không đổi); nạp lần đầu SHALL diễn ra trên `ai-pool`, không chặn UI. | Constitution 3.1, 3.4, TC-INT-AI-008 |
| REQ-M02-16 | Event | WHEN nhiều yêu cầu AI chờ, `InferenceService` SHALL phục vụ theo ưu tiên (1) mask tương tác, (2) retouch tự động, (3) nền (denoise/inpaint lớn/batch), latest-wins cho cùng (session, task); mọi yêu cầu SHALL hủy được qua `CancellationToken` giữa các stage/tile ≤ 200 ms. | 04_AI §4, REQ-F04-11 |
| REQ-M02-17 | Ubiquitous | `literaw-ai` SHALL không có mã mạng; mọi I/O mạng đi qua trait `ModelFetcher` do `literaw-app::net` hiện thực; ảnh, tensor, landmark, mask SHALL không bao giờ được ghi ra ngoài `%LOCALAPPDATA%/LiteRAW/` hay gửi qua mạng/telemetry/crash report. | Constitution 1.3, 1.4, 07_SEC §6, NFR-046 |
| REQ-M02-18 | Ubiquitous | ORT session SHALL được tạo với: không đăng ký custom-op library ngoài, chỉ nạp model từ `ModelStore`/resource bundled, số luồng intra-op = `clamp(physical_cores − 1, 1, 8)` (CPU EP), graph optimization level theo ADR-013 (đề xuất); thông tin provider thực tế, số node theo EP, thời gian tạo SHALL được ghi log `debug`. | 07_SEC §1, F03 contract |
| REQ-M02-19 | Event | WHEN bản lock thu hồi một model (`revoked: true`), hệ thống SHALL chặn chạy mới model đó, hiển thị thông báo một lần, nhưng SHALL **không** xóa/làm hỏng chỉnh sửa và mask đã cache của người dùng (vẫn render/export được). | 04_AI §3, Constitution 2 (Q8) |
| REQ-M02-20 | Ubiquitous | `AiResultCache` SHALL lưu kết quả theo khóa `blake3(source_fast_hash ‖ analysis_ctx_hash ‖ model_id@version ‖ file_sha256 ‖ precision ‖ provider_class ‖ task_impl_version ‖ options_hash)` tại `%LOCALAPPDATA%/LiteRAW/cache/ai/`, giới hạn 2 GB LRU mặc định đọc từ `cache.ai_max_mb` (U09 sở hữu, 512–20480; CHG-009), dọn LRU ≤ 90 %, ghi nguyên tử; mất cache → tính lại. | 04_AI §7, FR-177, REQ-P02-12 |
| REQ-M02-21 | Event | WHEN người dùng mở "Giới thiệu → Model AI & giấy phép", hệ thống SHALL liệt kê mọi model `ship: true` với id, phiên bản, kích thước, trạng thái (absent/ready/update/revoked), license code/weights/dataset, attribution; `THIRD_PARTY_NOTICES` SHALL chứa cùng thông tin (sinh tự động). | Constitution 8.4, 04_AI §6.1 #8 |
| REQ-M02-22 | Optional | WHERE `ai.provider = 'cpu'` hoặc người dùng bật "Ép độ chính xác fp32", hệ thống SHALL dùng CPU EP hoặc file fp32 cho mọi model, có hiệu lực ở yêu cầu kế tiếp (không restart). | FR-176, US-100 |
| REQ-M02-23 | Ubiquitous | Mọi lỗi AI trả về UI SHALL là `IpcError` với mã trong `error-codes.json` (SPEC-F04) và `messageKey = common.error.<code_snake>` (DEC-011); không chuỗi hardcode. | DEC-011, Constitution 5.1 |
| REQ-M02-24 | Event | WHEN workflow `model-qa.yml` chạy (nightly và khi `models/**` đổi), hệ thống SHALL: validate lock schema v2, chạy lại chuyển đổi model từ upstream đã ghim, so sánh số học (không so byte) với file trong lock, chạy canary trên CPU + WARP, và fail nếu sai khác vượt `io.canary.tol`. | 04_AI §5, F03 §5 |
| REQ-M02-25 | Ubiquitous | Khi `ai.adapter = follow_pipeline` (mặc định), `ProviderSelector` SHALL dùng adapter của pipeline và SHALL đổi theo khi `gpu.switch` hoàn tất; giá trị khác là id adapter ổn định do người dùng chọn. | CHG-009, DEC-112 |
| REQ-M02-26 | State | WHILE chưa có model loại `face_embed` đạt license gate (RISK-004, Q-15), registry SHALL coi model đó không `ready` và cờ `batch-face-group` SHALL tắt; M02 không tính embedding (M03 REQ-M03-11 giữ nguyên). | CHG-008, DEC-108 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-M02-01** (REQ-M02-01, REQ-M02-02, REQ-M02-03)
  - Given lock có 4 entry: A GREEN ship, B YELLOW ship có `approval`, C YELLOW ship **thiếu** approval, D `dev_only`, When build release khởi tạo `ModelRegistry`, Then A, B nạp được; C bị CI `license-models` chặn từ trước (không vào bundle) và nếu ép đưa vào lock runtime thì `LicenseGate` trả `license_gate`; D không có trong bundle release.
  - Kiểm chứng: TC-UNIT-AIRT-001, TC-INT-AIRT-001
- **AC-M02-02** (REQ-M02-04)
  - Given file model đúng tên nhưng sửa 1 byte, When `ai_model_ensure`, Then `E_MODEL_INTEGRITY`, file bị đổi tên `.quarantine`, không session nào được tạo; file đúng → `ready`.
  - Kiểm chứng: TC-INT-AI-009, TC-INT-AIRT-002
- **AC-M02-03** (REQ-M02-05)
  - Given lock cập nhật (a) chữ ký sai, (b) chữ ký đúng nhưng `lock_seq` nhỏ hơn hiện hành, (c) hợp lệ, When áp dụng, Then (a),(b) bị bỏ, lock hiện hành giữ nguyên, log `warn`; (c) được áp dụng.
  - Kiểm chứng: TC-UNIT-AIRT-002
- **AC-M02-04** (REQ-M02-06, REQ-M02-07)
  - Given model M chưa có, mạng bật, When người dùng bấm "Chọn da (AI)", Then dialog hiện tên/dung lượng/giấy phép/câu riêng tư (vi và en), không có request mạng trước khi bấm "Tải"; sau khi đồng ý, `jobId` trả ≤ 20 ms, progress ≤ 10/s, đúng 1 `job://done`, rồi `ai://model-ready`.
  - Kiểm chứng: TC-E2E-AIRT-001, TC-INT-AIRT-003
- **AC-M02-05** (REQ-M02-07, REQ-M02-08)
  - Given mock CDN cắt kết nối ở 40% và 80%, When tải file 50 MB, Then tải tiếp bằng `Range` (byte nhận thêm ≤ 52 MB tổng), sha256 khớp, file cuối được rename nguyên tử; Given CDN trả nội dung sai, Then sau 1 lần tải lại vẫn sai → `E_MODEL_INTEGRITY`, không còn `.part`.
  - Kiểm chứng: TC-INT-AIRT-004, TC-INT-AIRT-005
- **AC-M02-06** (REQ-M02-09, REQ-M02-10, REQ-M02-17)
  - Given Air-gapped bật và firewall chặn mọi kết nối, When chạy toàn bộ luồng M03+M04 với model bundled/nhập offline, Then kết quả mask giống khi có mạng, 0 kết nối ra ngoài (đếm bằng proxy/ETW), `ai_model_download` → `E_NETWORK_OFF`; gói offline chứa file không có trong lock → bị từ chối.
  - Kiểm chứng: TC-E2E-AIRT-002, TC-INT-AIRT-006
- **AC-M02-07** (REQ-M02-11, REQ-M02-18, REQ-M02-22, REQ-M02-25)
  - Given máy có iGPU + dGPU, When `auto`, Then provider = DirectML trên dGPU (adapter LUID khớp VRAM lớn nhất) — hoặc backend ADR-013 (đề xuất) chọn; When người dùng đổi `cpu`, Then yêu cầu kế tiếp chạy CPU, không restart, `ai_get_runtime` phản ánh; khi `ai.adapter = follow_pipeline` và `gpu.switch` hoàn tất, adapter AI đổi theo pipeline.
  - Kiểm chứng: TC-INT-AIRT-007
- **AC-M02-08** (REQ-M02-12, REQ-M02-13)
  - Given `LITERAW_AI_FAULT=canary_mismatch|run_error|nan|device_lost` (chỉ build test), When chạy model, Then lần lượt: fp32 → CPU, kết quả cuối đúng (parity CPU), `ai://runtime-changed` phát đúng 1 lần, `ai-health.json` ghi cấu hình hỏng, lần khởi động sau không thử lại cấu hình hỏng với cùng driver; không crash.
  - Kiểm chứng: TC-INT-AI-007, TC-INT-AIRT-008
- **AC-M02-09** (REQ-M02-14, REQ-M02-15)
  - Given app mở, chưa dùng AI, When đo RAM và danh sách module nạp, Then `onnxruntime.dll`/`DirectML.dll` chưa nạp, RAM idle không tăng so với build không có AI (± 5 MB); When dùng M03+M04 rồi để idle 60 s, Then session unload, VRAM AI trở về ≤ 20 MB; With VRAM giả lập 2 GB budget, Then `ai_budget` = 800 MB và không quá 2 model resident.
  - Kiểm chứng: TC-INT-AI-008, TC-PERF-AIRT-001
- **AC-M02-10** (REQ-M02-16)
  - Given 1 job denoise nền đang chạy và người dùng yêu cầu mask tương tác, When xếp hàng, Then mask tương tác bắt đầu trước khi job nền nhận tile kế tiếp; hủy job bất kỳ → `job://cancelled` ≤ 200 ms.
  - Kiểm chứng: TC-INT-AIRT-009
- **AC-M02-11** (REQ-M02-19)
  - Given ảnh có mask AI đã cache từ model M, When lock mới đặt M `revoked`, Then mở/ export ảnh đó vẫn thành công dùng mask cache; yêu cầu tạo mask mới bằng M bị chặn với thông báo i18n; không file người dùng nào bị đổi.
  - Kiểm chứng: TC-INT-AIRT-010
- **AC-M02-12** (REQ-M02-20)
  - Given cùng ảnh, cùng model, khác `DevelopParams` (exposure, HSL), When yêu cầu mask, Then cache hit (khóa không phụ thuộc tham số develop); đổi model version/precision/provider class → miss; cache vượt 2 GB → evict LRU.
  - Kiểm chứng: TC-UNIT-AIRT-003
- **AC-M02-13** (REQ-M02-21, REQ-M02-23)
  - Given bản release, When mở About → Model AI, Then mọi model ship hiển thị 3 license + attribution; `THIRD_PARTY_NOTICES` chứa đủ; mọi lỗi M02 có key `common.error.*` vi/en.
  - Kiểm chứng: TC-E2E-AIRT-003, TC-UNIT-AIRT-004
- **AC-M02-14** (REQ-M02-24)
  - Given PR sửa `models/models.lock.json` hoặc `models/scripts/**`, When `model-qa.yml` chạy, Then schema v2 hợp lệ, chuyển đổi tái lập đạt dung sai, canary CPU + WARP đạt; cố ý đổi 1 trọng số → job fail.
  - Kiểm chứng: TC-INT-AIRT-011
- **AC-M02-15** (REQ-M02-26)
  - Given lock chưa có model `face_embed` đạt license gate, When mở Cài đặt/lô, Then `ModelState` của nó ≠ `Ready` và cờ `batch-face-group` tắt; M02 không tạo embedding.
  - Kiểm chứng: TC-UNIT-AIRT-005

## 5. Ngân sách phi chức năng
Tier theo NFR-025. Số liệu là **đề xuất**, chốt sau SPEC-F03 (Q1, Q5). Không tính thời gian tiền/hậu xử lý của M03/M04 (spec riêng).
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| RAM idle tăng do AI (chưa dùng AI) | 0 MB (DLL chưa nạp); ± 5 MB sai số đo | working set, `EnumProcessModules` | TC-INT-AI-008 |
| Khởi tạo runtime lần đầu (nạp DLL + enumerate adapter + blocklist) | ≤ 300 ms Tier A/B; ≤ 600 ms Tier C | `tracing` span | TC-PERF-AIRT-002 |
| Tạo session cold mỗi model Track A (gồm sha256 lần đầu) | ≤ 1,5 s Tier B GPU; ≤ 0,8 s CPU | span | TC-PERF-AIRT-002 |
| Canary mỗi (model, adapter, precision) | ≤ 50 ms; chạy 1 lần/driver version | span | TC-PERF-AIRT-002 |
| sha256 kiểm file | ≥ 400 MB/s (≈ 0,05 s cho 20 MB) | criterion | TC-PERF-AIRT-003 |
| Overhead `InferenceService` (xếp hàng + copy tensor) mỗi `run` | ≤ 2 ms p95 cho tensor 256² × 3 | criterion | TC-PERF-AIRT-003 |
| VRAM AI | ≤ `ai_budget` = min(0,4·Budget, 1,2 GB); Track A resident ≤ 300 MB | DXGI `QueryVideoMemoryInfo` | TC-PERF-AIRT-001 |
| RAM AI (Track A, CPU EP) | ≤ 250 MB tăng thêm | working set | TC-PERF-AIRT-001 |
| Unload idle | session idle > 60 s → giải phóng ≤ 1 s sau mốc | span | TC-INT-AI-008 |
| Hủy | ≤ 200 ms (giữa stage/tile) | IPC test | TC-INT-AIRT-009 |
| Kích thước | Runtime DLL tính vào installer ≤ 150 MB; tổng model tải riêng ≤ 600 MB (NFR-021); Track A bundled ≤ 25 MB (Q4) | artifact CI | TC-PERF-AIRT-004 |
| Tải model | progress ≥ 2 sự kiện/s khi đang tải; resume không tải lại phần đã có | mock CDN | TC-INT-AIRT-004 |
| Riêng tư | 0 byte ảnh/landmark/mask qua mạng; 0 kết nối khi Air-gapped | proxy đếm, ETW | TC-E2E-AIRT-002 |
| Ổn định | 0 panic qua IPC trong 1.000 lần lỗi giả lập | fault-injection | TC-INT-AIRT-008 |

## 6. UX, i18n, tooltip, hướng dẫn
- **Key i18n mới (DEC-007):** `common.settings.ai.{provider,adapter,force_fp32,models,air_gapped}.{label,tooltip_short,tooltip_long,guide_anchor}`; `common.dialog.model_download.{title,body,privacy,license,size,download,cancel,import_offline}`; `common.status.ai.{gpu,cpu,cpu_fallback,downloading,revoked}`; `app.about.models.{title,col_license_code,col_license_weights,col_license_dataset,attribution}`; lỗi: `common.error.model_required|model_integrity|model_download|network_off|ai_failed` (đã có — DEC-011) + tham số `reason` (`license_gate`, `revoked`, `vram`, `provider`).
- **Tooltip (≤ 80 ký tự ngắn, delay 400 ms — DEC-010):** ví dụ `common.settings.ai.provider.tooltip_short` = "Chọn GPU hoặc CPU để chạy AI. Tự động là lựa chọn tốt nhất." — `tooltip_long` nêu: tác dụng, khi nào chọn CPU (driver lỗi, máy nóng), ảnh hưởng tốc độ, không ảnh hưởng chất lượng (trừ sai số fp16 rất nhỏ).
- **Sổ hướng dẫn:** mục mới `12-ai-va-quyen-rieng-tu` (anchor `#mo-hinh-ai`, `#tai-mo-hinh`, `#che-do-ngoai-tuyen`, `#chon-gpu-cho-ai`, `#giay-phep-mo-hinh`). Nội dung: AI chạy cục bộ, model là gì, vì sao cần tải, cách nhập gói offline, xử lý khi "Đang dùng CPU".
- **Thông báo fallback:** toast một lần/phiên "AI đang chạy bằng CPU (chậm hơn) do GPU gặp lỗi." + link guide; badge trạng thái ở thanh dưới (`common.status.ai.*`).
- **Rào chắn thẩm mỹ:** n/a (runtime). **A11y:** dialog tải model điều khiển bằng bàn phím, focus trap, `aria-describedby` cho câu riêng tư; tiến trình có `aria-valuenow`.
- **Tier C:** không tự chạy phân tích AI khi mở ảnh (NFR-025 "AI tắt mặc định") — chỉ chạy khi người dùng bấm (Q7).

## 7. Dữ liệu & hợp đồng
- `contracts/models.lock.v2.schema.delta.json` — các trường thêm vào schema F00 (schema_version 2) qua CHG.
- `contracts/models.lock.m02.example.json` — entry mẫu đầy đủ trường v2 + khối `signature`/`lock_seq`/`revocations`.
- `contracts/ai_runtime.rs` — trait `InferenceBackend`, `Session`, `ModelRegistry`, `LicenseGate`, `ModelFetcher`, `ProviderSelector`, `VramBudgeter`, `InferenceService`, `AiResultCache`, `AiError`.
- `contracts/ipc-ai.md` — command `ai_*`, event, settings keys, mapping lỗi; đối chiếu 05_API_CONTRACTS §9 và SPEC-F04.
- `contracts/cdn-layout.md` — layout URL, header, chữ ký, gói offline, blocklist.
- Settings (`settings.json`, 06_DATA_MODEL): `ai.provider` (`auto|gpu|cpu`), `ai.adapter` (`follow_pipeline` mặc định hoặc id ổn định), `ai.force_fp32`, `privacy.air_gapped`, `cache.ai_max_mb` (mặc định 2048, do U09 sở hữu) — settings schema v2 (CHG-009).

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** SPEC-F03 (ADR-013 (đề xuất) — backend, phiên bản ORT/DML ghim, precision theo tier; DEC-008); SPEC-F00 (schema lock + `license-models`); SPEC-F04 (`job://*`, `IpcError`); SPEC-F05 (i18n/tooltip); SPEC-F06 (log scrub); SPEC-P02 (budget VRAM chung, cache key ctx); hạ tầng CDN (SPEC-D0x/Terraform); Legal (EULA DirectML/WinML tái phân phối — F03 Q4).
- **Rủi ro:** DirectML bảo trì (RISK-005) → giữ trait để đổi backend; `ort` 2.0 RC đổi API (ghim `=`); driver iGPU cũ sai fp16 → canary + blocklist; ORT không hủy được giữa một `run` → chỉ hủy giữa stage/tile (Q10); crash native trong driver không bắt được bằng `catch_unwind` (Q9); dung lượng cache AI trên máy ít ổ.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q1 — Kết quả SPEC-F03 chưa có: backend mặc định (O1 ORT+DML vs O2 WinML), thứ tự fallback, precision theo tier, cặp phiên bản `ort`/ORT/DirectML (DEC-008), có dùng `tract` không. M02 viết theo mặc định tạm "DML → CPU (ORT)"; cập nhật bằng CHG khi ADR-013 (đề xuất) chốt. — Tech Lead + AI Eng — cuối Sprint 0 (D6)
- [ ] Q2 — Schema F00 (`additionalProperties: false`, `schema_version: const 1`) không có chỗ cho `distribution`, `io`, `requirements`, `revoked`, `lock_seq`, `signature`. Đề xuất **CHG vào SPEC-F00** nâng schema lên v2 (`contracts/models.lock.v2.schema.delta.json`), giữ tên file duy nhất (DEC-001); `speclint models` hỗ trợ cả v1 (dev) và v2. Thay thế: file runtime riêng (trái DEC-001 → không khuyến nghị). — Tech Lead + AI Eng — S3
- [ ] Q3 — Mâu thuẫn domain CDN: `07_SECURITY_PRIVACY_ARCH` §2 ghi `models.literaw.app`, `09-devops/04_INFRA_TERRAFORM` ghi `models.literaw.vn` (tên thương mại chưa chốt — BLK-003). Spec dùng placeholder `{MODELS_HOST}`; chốt cùng BLK-003. — PO + QA/Release — trước S9
- [ ] Q4 — Model Track A (face detector + landmarks ≈ 4 MB, Selfie Multiclass ≈ vài MB–16 MB, ghi khi tải) **đóng gói trong installer** (đề xuất: có — retouch là Must, Constitution 1.1) hay tải lười? `04_AI §3` cho bundle ≤ 10 MB/model; installer ≤ 150 MB (NFR-021) trong khi `04_AI §3` ghi "< 200 MB" → theo NFR-021. — PO + AI Eng — S4
- [ ] Q5 — Ngân sách §5 là đề xuất; xác nhận sau số đo F03 trên M-I/M-B/M-A. — AI Eng + QA — S4 tuần 1
- [ ] Q6 — Tổng VRAM: P02 `NodeCache` GPU = min(0,45·VRAM, 1,5 GB) + AI = min(0,4·Budget, 1,2 GB) có thể vượt NFR-018 (≤ 1,5 GB ở 24MP) trên card 4 GB. Đề xuất một `GpuMemoryArbiter` chung (ưu tiên preview > AI tương tác > cache) — cần CHG P02 hoặc spec P11. — Tech Lead — S3
- [ ] Q7 — NFR-025 ghi Tier C "AI tắt mặc định", nhưng retouch da (Must) cần M03/M04. Đề xuất: Tier C chạy AI **theo yêu cầu** (không tự phân tích), ưu tiên CPU. — PO + UX — S4
- [ ] Q8 — Chính sách thu hồi: giữ dùng mask đã cache của model bị thu hồi (đề xuất — Constitution 2, 07_SEC §5 "không khóa dữ liệu") hay buộc tính lại bằng model khác (nếu lý do thu hồi là pháp lý)? — Legal + PO — trước Approved
- [ ] Q9 — Crash native trong driver DML không bắt được bằng `catch_unwind`; IMP-AI-013 (worker process AI) đã dời v1.1. Chấp nhận rủi ro 1.0 + blocklist, hay chạy AI trong tiến trình con như `literaw-decoder` (DEC-018)? — Tech Lead — S4
- [ ] Q10 — `ort` ghim có hỗ trợ `RunOptions::terminate` để hủy giữa một `run` không? Nếu không, hủy chỉ giữa stage/tile (đủ cho model Track A < 50 ms/run). — AI Eng — S4
- [ ] Q11 — Khóa ký model: dùng định dạng minisign (BOM #20) + crate xác minh (`minisign-verify`, ngoài BOM) hay `ed25519-dalek` (ADR-010) với chữ ký thô? Khóa riêng biệt với khóa updater/license (đề xuất), lưu ở GitHub environment `release`. — QA/Release + Tech Lead — S4
- [ ] Q12 — Crate ngoài BOM: HTTP client (`reqwest` + rustls — có thể đã kéo theo `tauri-plugin-updater`), `sha2`, `zstd`, `windows` (DXGI). Cần license gate + cập nhật BOM (DEC-027 nhóm Core utility). — Tech Lead + Legal — S3
- [ ] Q13 — Tên event: 05_API_CONTRACTS §9 có `ai://download-progress`, còn REQ-F04-10 yêu cầu job dài dùng `job://progress` + terminal. Đề xuất: tiến trình tải = `job://progress{kind:'model_download', modelId}`; giữ `ai://model-required`, `ai://model-ready`; thêm `ai://runtime-changed`, `ai://model-state`; bỏ `ai://download-progress` (CHG 05_API_CONTRACTS). `04_AI §3` dùng `model://*` — lỗi thời. — Tech Lead — S3
- [ ] Q14 — 04_AI §2 mẫu registry còn `face-parsing-bisenet-r18` (BLK-008/DEC-004) và trường `license{spdx,commercial_ok}` cũ; cần sửa doc theo lock v2. — AI Eng — S3
