# 05 — Implementation Master Plan (Spec-Driven, chi tiết)

| Mục | Nội dung |
|---|---|
| Mục đích | Kế hoạch implement **chi tiết nhất**: chu trình spec, cổng duyệt, kế hoạch từng sprint, ngày-theo-ngày cho Sprint 0, định tuyến agent AI, chỉ số theo dõi |
| Chủ sở hữu | Tech Lead (A), PM (R) |
| Liên quan | `01_SDD_METHODOLOGY.md` (phương pháp), `03_REPO_LAYOUT_FOR_SPECS.md`, `04_SPEC_MAP.md` (54 spec), `12-concepts-standards/01_CONCEPT_CLARITY.md`, `13-open-source/01_OSS_CATALOG.md` (BOM) |

---

## 1. Chu trình một spec (Spec lifecycle) — áp dụng cho cả 54 spec

```mermaid
flowchart LR
  A[Draft<br/>Opus soạn từ FR/US + BOM] --> B{Gate S1<br/>Spec review}
  B -- sửa --> A
  B -- duyệt --> C[Approved spec.md]
  C --> D[plan.md + contracts/<br/>Opus/TL]
  D --> E{Gate S2<br/>Design review}
  E -- duyệt --> F[tasks.md<br/>chia task ≤ 1 ngày]
  F --> G[Implementing<br/>Sonnet/dev: test trước → code]
  G --> H{Gate S3<br/>PR: CI xanh + review}
  H --> I[Verified<br/>verification.md: exec-spec đạt]
  I --> J{Gate S4<br/>Acceptance PO/IMG}
  J --> K[Done + RTM cập nhật]
  G -. phát hiện sai spec .-> X[Change proposal<br/>specs/changes/] --> B
```

| Gate | Ai duyệt | Điều kiện bắt buộc |
|---|---|---|
| **S1 Spec review** | TL + BA (+ IMG nếu màu/retouch, + UX nếu UI) | Yêu cầu viết bằng EARS; mỗi yêu cầu có AC Given/When/Then; liên kết FR/US/NFR; budget hiệu năng; out-of-scope; câu hỏi mở = 0 hoặc có owner |
| **S2 Design review** | TL + 1 dev | plan.md nêu thuật toán + nguồn (paper/OSS, license), contracts (JSON Schema/IPC types/WGSL struct), test plan; ADR nếu quyết định kiến trúc |
| **S3 PR** | CI + 1 reviewer (người hoặc Opus reviewer agent + người ký) | fmt/clippy/eslint, test xanh, coverage không giảm, i18n key parity, license gate, không đổi spec Approved ngoài change proposal |
| **S4 Acceptance** | PO hoặc IMG (màu/retouch), UX (UI) | Exec-spec đạt ngưỡng; demo; BAP nếu là thẩm mỹ |

**Definition of Ready (spec → implement):** S1+S2 đạt; dữ liệu test sẵn (golden refs/ảnh RAW); task ≤ 1 ngày-người; phụ thuộc Done hoặc có mock contract.
**Definition of Done (spec):** mọi task Done; verification.md có số đo thật; RTM cập nhật; tooltip+guide (nếu UI) vi/en; CHANGELOG entry.

---

## 2. Định tuyến agent AI (model × effort) — "Opus chia việc, model nhỏ làm vừa sức"

| Loại việc | Model | Effort | Lý do / ràng buộc |
|---|---|---|---|
| Soạn spec, plan, ADR, review kiến trúc, chia task | **Opus** | high | Cần suy luận tổng thể, phát hiện mâu thuẫn |
| Review PR quan trọng (màu, GPU, crypto, FFI unsafe) | **Opus** | high | Rủi ro cao |
| Implement task Rust/WGSL/Svelte theo tasks.md | **Sonnet** | medium | Task ≤ 1 ngày, có spec + contract rõ |
| Viết test từ AC (unit/property/contract), fixtures | **Sonnet** | low–medium | |
| Boilerplate: test table-driven, i18n key, dịch chuỗi vi↔en, tooltip draft, docs format | **Haiku** | low | Lặp lại, kiểm tra được tự động |
| Research OSS/paper, license check | **Sonnet** | medium | Kết quả phải có link, Opus kiểm |
| Đánh giá thẩm mỹ (BAP) | **Con người** | — | Không giao AI |

**Quy tắc agent (đưa vào CLAUDE.md):** (1) chỉ làm task có ID trong tasks.md; (2) test trước (TDD) với toán màu/pipeline; (3) không sửa spec Approved — tạo change proposal; (4) mỗi task kết thúc: test xanh + cập nhật tasks.md checkbox + RTM; (5) không thêm dependency ngoài BOM khi chưa qua license gate; (6) mọi chuỗi UI qua key i18n.

**Nhịp điệu 1 ngày với agent:** sáng — TL chọn 3–6 task Ready → giao Sonnet (song song, mỗi agent một worktree) → chiều — Opus reviewer + người review PR → merge trunk → nightly golden/perf.

---

## 3. Kế hoạch theo sprint (gắn spec)

### Sprint 0 (tuần 1–2) — "Nền móng & giảm rủi ro"
**Sprint goal:** có repo + CI + 3 spike trả lời 3 rủi ro đỏ; constitution & 7 spec F được Approved.

| Ngày | Việc | Output | Owner |
|---|---|---|---|
| D1 | Kick-off; duyệt `01_CONCEPT_CLARITY` (Gate G0: Q-01..Q-05) | Biên bản G0 | PO/PM |
| D1 | Tạo GitHub org/repo, branch protection, Projects board | Repo | TL |
| D1–D2 | SPEC-F00 Draft→Approved; scaffold Cargo workspace + pnpm + Tauri v2 + Svelte 5 | Skeleton chạy `pnpm tauri dev` | TL + Sonnet |
| D2 | CI PR job: fmt, clippy, nextest, vitest, cargo-deny, spec-lint, i18n-parity | CI xanh | QA + Sonnet |
| D2–D3 | Viết SPEC-F01/F02/F03 (spike spec ngắn: câu hỏi, tiêu chí quyết định, time-box 3 ngày) | 3 spec Approved | Opus + TL |
| D3–D6 | **Spike F01** LibRaw: vcpkg/CMake trên windows-latest + `-sys` crate bindgen; WSL build Linux | Decode 5 RAW trên Win & WSL; ADR cập nhật | TL |
| D3–D6 | **Spike F02** preview sink: 3 phương án, đo latency 24MP/61MP | Bảng số + ADR-005 Accepted | FE/TL |
| D3–D6 | **Spike F03** ort+DirectML: chạy MediaPipe landmark + 1 segmentation trên Intel iGPU/GTX1650/RTX3060 | Latency/VRAM; ADR | AI |
| D4–D8 | Research song song: phỏng vấn 5 photographer, mở khảo sát, Trend Curator thu thập thủ công | Ghi chú phỏng vấn, link trend | BA/TC |
| D5–D7 | SPEC-F04 (IPC typed), F05 (i18n+tooltip skeleton), F06 (logging/crash) Draft→Approved | 3 spec | Opus/TL |
| D7–D9 | Implement F04, F05, F06 | PR merged | Sonnet |
| D8–D9 | Thu ảnh test: raw.pixls.us (xác minh license) + lịch chụp test có model release | `testdata/` manifest | QA |
| D9 | Giải BLK-008: chọn model face/skin parsing theo `13-open-source/02_AI_MODEL_LICENSE_MATRIX.md` | Quyết định + ADR | AI/PO |
| D10 | Review + demo: decode RAW → hiển thị trong app; đổi vi↔en; tooltip hover mẫu | Demo; retro | Team |

**Exit S0:** 3 spike có quyết định; CI đầy đủ; F00–F06 Done/Approved; BLK-008 có hướng.

### Sprint 1–11 (tóm tắt theo spec; chi tiết task nằm trong tasks.md mỗi spec)
| Sprint | Spec vào Implementing | Spec phải Verified cuối sprint | Spec cần viết trước (Draft→Approved) cho sprint sau | Demo |
|---|---|---|---|---|
| S1 | P01, P02, P13(phần 1), U01 | F04, F05, F06, P01 | P03, P04, P05, U02 | Duyệt thư mục RAW, thumbnail |
| S2 | P03, P04, P05, U02, P13 | P02, P03, U01 | P06–P12, U03 | Chỉnh WB/tone, export thử |
| S3 | P06–P12, U03 | P04, P05, P13, U02 | M01–M05, U04, U05 | **M2 First light**: đủ develop |
| S4 | M01–M05, U04, U05 | P06–P12, U03 | M06, R01, R02 | Mask AI 1 click |
| S5 | M06, R01, R02 | M01–M05, U04 | R03–R06 | Da mịn giữ texture (TRS) |
| S6 | R03–R06 | M06, R01, R02 | L01–L04 | **M4 Retouch alpha** + BAP vòng 1 |
| S7 | L01–L04 | R03–R06 | U06–U09, D01, D04, D05 | Áp ngữ cảnh "Kỷ yếu" end-to-end |
| S8 | U06–U09, D01, D04, D05 | L01–L04, U05 | D02, D03, D06, D07 | Batch 200 ảnh, guide, onboarding |
| S9 | D02, D03, D06 | U06–U09, D01, D04, D05 | — | **Beta** ký số + auto-update |
| S10 | D07, bug fix, perf | D02, D03, D06, D07 | — | BAP vòng 2 (beta), SUS |
| S11 | RC/GA | tất cả Must | — | **GA 1.0** |

---

## 4. Chiến lược test gắn với spec (exec-spec)
| Loại spec | Exec-spec chính | Ngưỡng mặc định |
|---|---|---|
| Toán màu/tone | Property test (`proptest`): đơn điệu, identity khi tham số 0, đối xứng | 10k case/CI |
| Pipeline/GPU | Golden image (ΔE00 mean/p95, SSIM) CPU ref vs GPU | p95 ≤ 0.5 (CPU≈GPU), ≤ 1.0 (preview≈export) |
| Parser RAW/XMP/cube | Fuzz (`cargo-fuzz`) nightly + corpus | 0 crash 1h/target |
| IPC | Contract test (schema TS sinh từ Rust) | 100% command |
| AI | Accuracy set (mIoU/NME) + **bias theo tông da** | ngưỡng trong spec, chênh nhóm ≤ 5% |
| Retouch | TRS, displacement %, guardrail unit | §4.2 Concept |
| UI | Vitest component + Playwright E2E + axe | 0 lỗi axe nghiêm trọng |
| Hiệu năng | criterion + bench app (RAM, latency) | NFR |
| Thẩm mỹ | BAP (con người) | §4.3 Concept |

---

## 5. Công cụ & tự động hoá hỗ trợ SDD
- **Spec lint (CI):** kiểm header, trạng thái hợp lệ, ID FR/US/NFR tồn tại, mỗi yêu cầu EARS có AC, link không gãy.
- **RTM generator:** script quét `specs/**/spec.md` + test name `TC-*` → sinh `04_RTM.md` → CI fail nếu FR Must không có spec/test.
- **i18n parity & no-hardcoded-string lint**.
- **License gate:** cargo-deny + `models/models.lock.json` (weights + dataset license) + SBOM.
- **Golden job nightly** + báo cáo HTML diff.
- **Claude Code:** `.claude/agents/` (spec-writer=Opus, implementer-rust=Sonnet, implementer-ui=Sonnet, test-writer=Sonnet/Haiku, i18n-translator=Haiku, reviewer=Opus), hooks chạy `cargo nextest` + `pnpm test` khi agent dừng; mỗi agent một git worktree.

---

## 6. Chỉ số theo dõi (dashboard PM)
| Chỉ số | Mục tiêu |
|---|---|
| Spec throughput (Approved/sprint, Verified/sprint) | theo bảng §3 |
| Spec churn (change proposal / spec) | ≤ 1 trung bình |
| Lead time task (Ready→Done) | ≤ 2 ngày |
| % FR Must có spec Verified | 100% trước RC |
| Golden pass rate | 100% trên trunk |
| Perf budget vi phạm | 0 trên trunk |
| Tỉ lệ PR do agent tạo được merge không sửa lớn | theo dõi (mục tiêu ≥ 60%) |
| Bug S1/S2 mở | 0 trước RC |
