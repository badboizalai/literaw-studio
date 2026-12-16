# 01 — Phương pháp Spec-Driven Development cho LiteRAW Studio

| Mục | Nội dung |
|---|---|
| Mục đích | Quy trình biến yêu cầu (FR/US/NFR) thành code kiểm chứng được, có agent AI tham gia |
| Chủ sở hữu | Tech Lead (quy trình), PM (cổng duyệt) |
| Trạng thái | Draft v0.1 |
| Liên quan | 02_TOOL_COMPARISON.md, 03_REPO_LAYOUT_FOR_SPECS.md, ../03-requirements/04_RTM.md, ../07-engineering/04_IMPLEMENTATION_PLAN.md, /specs/constitution.md |

## 1. Nguyên tắc
1. **Spec là nguồn sự thật**; code và test là hiện thực của spec. Lệch → sửa spec bằng delta hoặc sửa code, không để lệch ngầm.
2. **Không viết lại SRS**: spec tính năng chỉ *tham chiếu* FR/US/NFR và chi tiết hóa hành vi (EARS) + tiêu chí chấp nhận.
3. **Thực thi được**: mỗi yêu cầu có kiểm chứng tự động (unit, property, golden image, benchmark, E2E) hoặc lý do bằng văn bản.
4. **Contract-first** ở các ranh giới: Rust↔UI (tauri-specta), file (JSON Schema/schemars), CPU↔GPU (struct WGSL), i18n (key).
5. **Nhỏ, tăng dần**: 1 spec ≈ 1–3 tuần người; 1 task ≈ ≤ 1 ngày agent, ≤ 400 dòng diff.
6. **Người duyệt quyết định, agent soạn thảo**. Agent không tự duyệt spec của chính nó.
7. **Docs-as-code + trunk-based**: mọi thứ trong Git; nhánh ngắn (< 2 ngày), PR nhỏ, feature flag cho tính năng dở dang.
8. Ghi quyết định kiến trúc bằng ADR (MADR); sơ đồ bằng C4 (Mermaid/Structurizr) trong `docs/04-architecture`.

## 2. Phân cấp artifact
```
Constitution (specs/constitution.md)         — bất biến, ít đổi
  └ PRD/SRS/NFR/US/RTM (docs/02,03)          — "cái gì & vì sao" ở mức sản phẩm
      └ Feature Spec  spec.md                — EARS + Given/When/Then + budget
          └ Technical Plan plan.md (+ADR,C4) — "như thế nào"
              └ Contracts contracts/         — JSON Schema, IPC types, WGSL params, i18n keys
                  └ Tasks tasks.md           — đơn vị giao cho agent, có routing & DoD
                      └ Code + Tests         — TC-UNIT/INT/E2E/PERF/GOLD
                          └ verification.md  — bằng chứng, cập nhật RTM
```
Mối liên hệ ID: `FR/NFR ← US ← SPEC-nnn.REQ-xx ← AC-xx ← T-xx ← TC-*`. RTM (04_RTM.md) có thêm cột `SPEC` (đề xuất) và được `speclint` đối chiếu.

## 3. Cú pháp yêu cầu & chấp nhận
- **EARS** (https://alistairmavin.com/ears/): Ubiquitous "Hệ thống SHALL…"; Event "WHEN <sự kiện> THE hệ thống SHALL…"; State "WHILE…"; Unwanted "IF <điều kiện lỗi> THEN…"; Optional "WHERE <tính năng>…"; có thể kết hợp.
- **Given/When/Then** cho AC; ánh xạ sang `cucumber-rs` chỉ cho luồng E2E/nghiệp vụ quan trọng (import → edit → export); phần còn lại dùng test Rust thông thường để tránh chi phí BDD.
- Mọi AC đo được có số: ví dụ "mở RAW 24MP, preview ≤ 1.5 s trên máy chuẩn" thay vì "nhanh".

## 4. Vòng đời trạng thái
`Draft → Review → Approved → Implementing → Verified → Done` (+ `Superseded`).
| Chuyển | Điều kiện (gate) | Người duyệt |
|---|---|---|
| Draft→Review | spec đủ mục template, ID hợp lệ, speclint xanh, câu hỏi mở có owner | Tác giả (spec-writer + người) |
| Review→Approved | reviewer (Opus) không còn lỗi chặn; PM/BA xác nhận phạm vi; Tech Lead xác nhận khả thi; constitution check đạt | PM + Tech Lead (+ Color Scientist nếu đụng màu; UX nếu đụng giao diện/“đẹp”) |
| Approved→Implementing | plan.md + contracts + tasks.md xong; ADR cần thiết đã duyệt | Tech Lead |
| Implementing→Verified | mọi task Done; test bắt buộc xanh; benchmark trong budget; golden được duyệt; i18n đủ vi/en; tooltip/guide có | QA + reviewer |
| Verified→Done | verification.md ký; RTM cập nhật; ghi changelog; merge | PM |
Spec ở trạng thái từ Approved trở đi **chỉ sửa qua change proposal**.

## 5. Quản lý thay đổi (kiểu OpenSpec)
- Thay đổi tạo `specs/changes/CHG-nnnn-<tên>/` gồm `proposal.md` (vì sao, ảnh hưởng, rủi ro, FR/NFR bị tác động), delta (`ADDED/MODIFIED/REMOVED` REQ), `tasks.md`.
- Duyệt như Review→Approved nhưng nhẹ hơn. Khi hoàn tất: merge delta vào `spec.md`, tăng version, chuyển CHG vào `changes/archive/`.
- Đổi kiến trúc → ADR mới (superseding ADR cũ). Đổi PROJECT_BRIEF → bắt buộc ADR.
- Bug: viết test tái hiện (gắn `TC-*`), sửa; nếu bug do spec sai/thiếu → CHG.

## 6. Executable acceptance cho phần ảnh
| Loại | Cách dùng làm "spec chạy được" | Công cụ |
|---|---|---|
| Golden image | ảnh tham chiếu + tham số → đầu ra phải ΔE2000 ≤ ngưỡng (mean/p99) và SSIM ≥ ngưỡng; cập nhật golden cần PR riêng + reviewer Color Scientist | `image`, `insta`, tool so sánh nội bộ |
| Property test | bất biến: pipeline neutral = identity trong sai số; thứ tự thao tác commutative khi lẽ ra phải; round-trip sidecar/serde; không NaN/Inf; clamp gamut | `proptest` |
| Differential | GPU vs CPU reference (WGSL vs Rust) sai khác ≤ ε | test tích hợp wgpu (WARP/llvmpipe trên CI) |
| Benchmark | NFR ngân sách (thời gian, RAM, VRAM) thành test Criterion; hồi quy > 10% → fail | `criterion` |
| Beauty guardrail | preset/retouch có "tham số trần" (vd. smooth ≤ x, liquify ≤ y%) được test; không "phi thực tế" mặc định | test tham số + review thẩm mỹ |
| Contract | schema/ipc/WGSL struct sinh lại, diff = 0 | schemars, tauri-specta, bytemuck |
Quy tắc: mọi AC liên quan hình ảnh phải trỏ tới ít nhất 1 `TC-GOLD` hoặc `TC-PERF`.

## 7. Dùng agent AI
### 7.1 Vai trò
- **Opus** (planner/reviewer): viết/duyệt spec, plan, tasks, ADR, review PR, phân tích lỗi khó.
- **Sonnet** (implementer): hiện thực task Rust/WGSL/Svelte đã có spec & DoD.
- **Haiku**: boilerplate test, dịch i18n, tài liệu mẫu, đổi tên/refactor cơ học, tổng hợp log.
- Người: duyệt gate, quyết định thẩm mỹ, duyệt golden, phát hành.

### 7.2 Bảng routing model/effort
| Loại việc | Model | Effort | Ghi chú |
|---|---|---|---|
| Spec, plan, ADR, phân rã task | Opus | high | người duyệt |
| Review PR theo spec/constitution | Opus | high | read-only |
| Thuật toán màu, demosaic, WGSL phức tạp, concurrency | Sonnet | high (Opus nếu fail 2 lần) | test trước |
| CRUD Rust/IPC/sidecar/UI component | Sonnet | medium | |
| Viết test từ AC, snapshot, Vitest | Haiku | low–medium | không sửa code sản phẩm |
| i18n vi↔en, tooltip/guide text | Haiku | low | Opus review thuật ngữ & văn phong |
| Refactor cơ học, format, đổi tên | Haiku | low | |
| Debug khó/hiệu năng/GPU | Opus | high–xhigh | |
| Tổng hợp verification.md | Sonnet | low | |
Leo thang: task fail 2 lần ở model nhỏ → chuyển lên một bậc kèm log.

### 7.3 Guardrails
1. Agent **không sửa spec Approved** trừ khi có CHG được duyệt.
2. Mỗi task kết thúc: `cargo fmt`, `clippy -D warnings`, test liên quan xanh, cập nhật `tasks.md` + RTM + verification (phần của task).
3. Task chỉ chạm file trong phạm vi `Files:` đã khai; thêm file ngoài phạm vi → hỏi.
4. Không thêm dependency khi chưa qua license gate (cargo-deny) và ADR nếu là lõi.
5. Không hardcode chuỗi UI; không network ngoài các endpoint tùy chọn đã duyệt.
6. Không sinh/sửa golden image để "làm test xanh" — cập nhật golden cần reviewer người.
7. Không dùng/đọc mã nguồn không tương thích license (chính sách clean-room, xem constitution).
8. Context ngắn: agent đọc CLAUDE.md + spec/plan/task liên quan, không đọc cả docs.

## 8. Quy trình mỗi feature (tóm tắt)
1. `/spec-new` (Opus) từ FR/US → `spec.md` Draft → người sửa → Review.
2. Reviewer + constitution check → Approved.
3. `/spec-plan` → `plan.md`, contracts, ADR; `/spec-tasks` → `tasks.md`; `/spec-analyze`.
4. Task chạy theo đồ thị phụ thuộc; mỗi task = 1 PR nhỏ; reviewer Opus + người.
5. `/spec-verify` → `verification.md` (kết quả test, benchmark, ảnh before/after, ảnh chụp UI vi/en).
6. Demo cho PM → Done.
Ước lượng chi phí agent: ghi token/ thời gian mỗi task trong tasks.md để hiệu chỉnh routing.

## 9. Thực thi bằng CI (`speclint` + job spec-gate)
- Front-matter hợp lệ (id, status, owner, links, version).
- ID tồn tại: mọi FR/US/NFR/TC/IMP/ADR/AC được trích dẫn phải có trong docs; link tương đối không gãy.
- **RTM coverage**: mỗi FR MVP có ≥1 SPEC; mỗi SPEC Verified+ có test cho từng AC; mỗi TC trong RTM tồn tại trong code (tag `// TC-UNIT-IMP-001`).
- **Trạng thái**: PR sửa `spec.md` Approved+ mà không có CHG → fail.
- **i18n**: `vi.json` ⊇ key dùng trong code; `en.json` cùng tập key; không chuỗi hardcode trong `.svelte` (lint rule); mọi control có key `tooltip.*`.
- **Contracts**: sinh lại schema/bindings, diff = 0.
- **Template**: spec đủ mục bắt buộc (EARS, AC, budget, out-of-scope, open questions rỗng trước Approved).
- **License gate**: cargo-deny + manifest license model AI.

## 10. Rủi ro & giảm thiểu
| Rủi ro | Giảm thiểu |
|---|---|
| Spec quá nặng nghi thức | Template tối giản; spec "mini" cho việc < 3 ngày (chỉ spec.md ngắn + tasks) |
| Agent sinh code lệch spec | Task có DoD + test trước; reviewer Opus; speclint |
| Tài liệu trôi | Spec là nguồn duy nhất; CI chặn lệch RTM/contract |
| Golden bị "sửa cho xanh" | Quyền duyệt golden thuộc người; PR riêng |
| Chi phí token | Routing bảng 7.2; context nhỏ; Haiku cho việc cơ học |
