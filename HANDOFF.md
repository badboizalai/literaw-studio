# HANDOFF — trạng thái dự án (2026-12-17)

Tài liệu ngắn để tiếp tục trên máy local. Chi tiết: `README.md`, `specs/README.md`, `docs/14-spec-driven/`.

## Đã có trên `main`
- Bộ tài liệu dự án đầy đủ: `docs/00`–`docs/14` (PM, BA, requirements, kiến trúc + ADR, UX + tooltip + sổ tay, research trend VN/CN, engineering, QA, devops, legal, chuẩn, open source, spec-driven).
- **43/54 spec ở Draft** (F00–F06, P01–P13, U01–U07, M01–M06, R01–R06, L01–L04), mỗi spec có spec/plan/contracts/tasks/verification. `speclint check specs docs` = 0 lỗi.
- **Change proposal CHG-001…006** (trạng thái Review) — cần duyệt trước khi các spec P02/P03/P13 Approved.
- **Quyết định DEC-001…104** trong `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md`.
- Khung code SPEC-F00 (Cargo workspace, Tauri 2.13.1, Svelte 5, speclint, i18n-check, CI).

## Spike (code ở nhánh riêng, chỉ báo cáo + ADR trên main)
| Spike | Nhánh | Kết quả |
|---|---|---|
| F01 LibRaw | `spike/f01-libraw` | **Go** — Windows MSVC (Actions) 3 route đều 10/10 file, 0 khác biệt Win↔Linux; route B (CMake, DLL) 145 s; bộ cài phải kèm `libraw.dll`, `libz.dll`, `jpeg62.dll`. ADR-011 chờ duyệt |
| F03 AI runtime | `spike/f03-ai-runtime` | CPU + fallback GPU→CPU đã chứng minh trên Windows/Linux; **DirectML chưa đo** (runner không GPU); fp16 trên CPU không dùng (DEC-052). ADR-013 chờ duyệt |
| F02 preview sink | — | Chưa chạy (cần Windows có GPU) |

## Việc tiếp theo (theo thứ tự)
1. **PO Gate G0** — trả lời Q-01…Q-13 trong `docs/12-concepts-standards/01_CONCEPT_CLARITY.md` §7.
2. **Duyệt** CHG-001…006, ADR-011, ADR-013; chuyển spec Sprint 0–1 (F00–F06, P01–P05, P13, U02) từ Draft → Review → Approved.
3. **Trên máy Windows có GPU**: chạy F03 với `--features directml` (`spikes/ai-bench`, nhánh `spike/f03-ai-runtime`) và spike F02 (preview sink) — điền vào `verification.md` tương ứng.
4. **Viết 11 spec còn lại**: U08, U09, R07 (v1.1), L05 (v1.1), D01–D07 (đóng gói NSIS, ký số, auto-update, license, Terraform, telemetry, SBOM).
5. **Tạo các CHG còn đề xuất nhưng chưa có file**: CHG-007 (P02/P08: kiểu Amount mới, `skin_protect_scope`), sửa R06 `context-defaults.md` theo DEC-089, alias `male`→`mens` (R02/R03), `meta.context_id` + cảnh báo đã tắt (gộp CHG-006).
6. **Pháp lý** (blocker): BLK-005 (EULA/dịch ngược, golden Lightroom), BLK-008/Selfie Multiclass (xác nhận license bằng văn bản), BLK-011 (dữ liệu khuôn mặt — Luật 91/2025), **BLK-012** (chưa có model inpainting thương mại sạch), RISK-018 (FTO: guided filter, PatchMatch, Poisson, MLS, Hough).
7. **Dependabot PR** đang mở: comment `@dependabot rebase` để chạy lại CI (quyền CI đã sửa).

## Lệnh nhanh
```bash
cargo build -p speclint --release && ./target/release/speclint check specs docs
pnpm install && pnpm i18n:check && pnpm test
cargo nextest run --workspace
```
Dữ liệu test RAW (10 file CC0, không nằm trong repo): xem `testdata/spike-f01/MANIFEST.json` và `tools/ci/fetch_testdata.py` trên nhánh `spike/f01-libraw`; đặt `LITERAW_TESTDATA`.
