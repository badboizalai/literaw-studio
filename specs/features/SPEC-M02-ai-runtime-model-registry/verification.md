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
| `ort` / ONNX Runtime / DirectML (DEC-008) | … / … / … |
| Backend mặc định & thứ tự fallback (ADR-013) | … |
| Lock `schema_version` / `lock_seq` | … / … |
| `{MODELS_HOST}` (Q3) | … |

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-M02-01 | 01, 02, 03 | TC-UNIT-AIRT-001, TC-INT-AIRT-001 | Một phần: UNIT-001 đạt; INT-001 chưa làm | `cargo test -p literaw-core --test ai_gate` (T-M02-03) |
| AC-M02-02 | 04 | TC-INT-AI-009, TC-INT-AIRT-002 | Một phần: registry đạt; `ai_model_ensure` chưa làm | `cargo test -p literaw-ai --test registry` (T-M02-04) |
| AC-M02-03 | 05 | TC-UNIT-AIRT-002 | Đạt (khóa test; khóa thật chưa nhúng) | `cargo test -p literaw-ai --test registry` (T-M02-04) |
| AC-M02-04 | 06, 07 | TC-E2E-AIRT-001, TC-INT-AIRT-003 | … | … |
| AC-M02-05 | 07, 08 | TC-INT-AIRT-004, TC-INT-AIRT-005 | … | … |
| AC-M02-06 | 09, 10, 17 | TC-E2E-AIRT-002, TC-INT-AIRT-006 | … | … |
| AC-M02-07 | 11, 22 | TC-INT-AIRT-007 | … | … |
| AC-M02-08 | 12, 13 | TC-INT-AI-007, TC-INT-AIRT-008 | Một phần: fallback runtime đạt với backend giả; canary, `ai-health.json` và GPU thật chờ T-M02-06 | `cargo test -p literaw-ai --test fallback` (T-M02-07) |
| AC-M02-09 | 14, 15 | TC-INT-AI-008, TC-PERF-AIRT-001 | Một phần: INT-008 đạt với backend, đồng hồ và VRAM giả; danh sách DLL thật chờ `OrtBackend` (T-M02-06), PERF-001 (VRAM/RAM thật) chờ T-M02-16 | `cargo test -p literaw-ai --test pool` (T-M02-08) |
| AC-M02-10 | 16 | TC-INT-AIRT-009 | … | … |
| AC-M02-11 | 19 | TC-INT-AIRT-010 | Một phần: chặn chạy mới, không đụng file mask; mở/export với `AiResultCache` chờ T-M02-10 | `cargo test -p literaw-ai --test registry` (T-M02-04) |
| AC-M02-12 | 20 | TC-UNIT-AIRT-003 | … | … |
| AC-M02-13 | 21, 23 | TC-E2E-AIRT-003, TC-UNIT-AIRT-004 | Một phần: UNIT-004 đạt; E2E-003 chưa làm | `cargo test -p literaw-core --test ai_gate` (T-M02-03) |
| AC-M02-14 | 24 | TC-INT-AIRT-011 | … | … |
| AC-M02-15 | 26 | TC-UNIT-AIRT-009 | Một phần: `ModelState` ≠ `Ready`; cờ `batch-face-group` chưa làm | `cargo test -p literaw-ai --test registry` (T-M02-04) |
| (unit) | — | TC-UNIT-AIRT-005…008 | … | … |
| (perf) | — | TC-PERF-AIRT-001…004 (§2) | … | … |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| RAM idle tăng (AI chưa dùng) | 0 MB (± 5) | … | M-B | … |
| Khởi tạo runtime | ≤ 300 ms (A/B), ≤ 600 ms (C) | … | M-A/M-B/M-I | … |
| Session cold Track A | ≤ 1,5 s GPU B; ≤ 0,8 s CPU | … | M-B | … |
| Canary | ≤ 50 ms | … | M-B | … |
| sha256 | ≥ 400 MB/s | … | M-B | … |
| Overhead run | ≤ 2 ms p95 | … | M-B | … |
| VRAM AI / Track A resident | ≤ ai_budget / ≤ 300 MB | … | M-B | … |
| RAM AI CPU (Track A) | ≤ 250 MB | … | M-B | … |
| Hủy | ≤ 200 ms | … | CI | … |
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

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key (`common.settings.ai.*`, `common.dialog.model_download.*`, `common.status.ai.*`, `common.settings.about.models.*`)  - [ ] tooltip ≤ 80 ký tự  - [ ] guide `13-ai-va-quyen-rieng-tu`  - [ ] dialog bàn phím/aria/tương phản

## 5. Hiến chương
- [ ] 1 offline/không gửi dữ liệu khuôn mặt  - [ ] 2 thu hồi không phá dữ liệu  - [ ] 3 RAM idle/VRAM  - [ ] 8 gate CI + runtime, notices  - [ ] 12 ký lock, sha256, không panic  - [ ] 13 ADR-013 tham chiếu, CHG schema v2 duyệt

## 6. Vấn đề tồn đọng & ngoại lệ
- Q1–Q14 → đã đóng ở CHG-0029 (spec §9); hạng mục đo (Q5, gate DirectML — DEC-052) ghi ở §2–3.
- **Câu hỏi mở (T-M02-03):** theo đúng chữ REQ-M02-02, entry YELLOW không có `approval` bị chặn cả khi `dev_only` + `dev-models`. Hai entry F03 trong `models/models.lock.json` thuộc dạng này, nên build dev sẽ không nạp được chúng. → Quyết định 2026-12-22: giữ nguyên REQ-M02-02, không miễn trừ `dev_only`; test dùng lock giả.
- **Câu hỏi mở (T-M02-03):** `literaw-core` đang phụ thuộc `literaw-ai` (chưa dùng), còn T-M02-04 cần `literaw-ai` dùng kiểu của `literaw-core::ai`. Phải gỡ cạnh `core → ai` (và kiểm `retouch → ai`) trước T-M02-04, nếu không sẽ thành vòng. → Đã giải quyết bằng CHG-0037: kiểu nằm ở `literaw-ai::runtime`, `literaw-ai` không phụ thuộc `literaw-core`.
- **Tồn đọng bảo mật (review #247, ghi ở T-M02-07):** `ModelStore` băm file rồi trả về đường dẫn; ORT sẽ mở lại đường dẫn đó, nên file có thể bị thay giữa hai bước. Chưa có mã ORT nào dùng `ResolvedModel.path`. T-M02-06 cần đọc file một lần, băm và tạo session từ chính các byte đó; việc này đổi `ResolvedModel` trong `contracts/ai_runtime.rs` nên có thể cần CHG.
- **Câu hỏi mở (T-M02-08):** REQ-M02-14 cho "model kém ưu tiên" chạy CPU, còn plan §2.6 chỉ định nghĩa LRU. `SessionPool` đang theo LRU: giải phóng session không bận cũ nhất rồi mới chuyển model sang CPU, nên job nền có thể đẩy model tương tác đang rảnh khỏi GPU. `Priority` chưa có mã (T-M02-09); cần quyết định ở đó có giữ chỗ cho model tương tác không.
- **Tồn đọng (T-M02-08):** app chưa có `SessionPool`, nên `VramBudgeter::resident_mb()` (MB thập phân) chưa được gán vào `MachineInfo.ai_resident_vram` (byte). Task nối `SessionPool` vào app phải làm việc này.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  AI Eng: ___  Legal: ___
