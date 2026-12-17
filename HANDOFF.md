# HANDOFF — trạng thái dự án (2026-12-17)

Tài liệu ngắn để tiếp tục trên máy local. Chi tiết: `README.md`, `specs/README.md`, `docs/14-spec-driven/`.

## Đã có trên `main`
- Bộ tài liệu dự án đầy đủ: `docs/00`–`docs/14` (PM, BA, requirements, kiến trúc + ADR, UX + tooltip + sổ tay, research trend VN/CN, engineering, QA, devops, legal, chuẩn, open source, spec-driven).
- **54/54 spec ở Draft**, mỗi spec có spec/plan/contracts/tasks/verification. `speclint check specs docs` = **0 lỗi trên cả 54 spec** (2026-12-17, Rust 1.97.0).
- **Change proposal CHG-001…009** (trạng thái Review) — cần duyệt trước khi các spec P02/P03/P08/P12/P13/U01 Approved. CHG-008 (U08: P12/P13/API/data model), CHG-009 (U09: settings v2, U01 shortcut overrides); số REQ mới trong CHG là tạm, Tech Lead xác nhận.
- **Quyết định DEC-001…149** trong `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md`.
- Khung code SPEC-F00 (Cargo workspace, Tauri 2.13.1, Svelte 5, speclint, i18n-check, CI).

## Spike (code ở nhánh riêng, chỉ báo cáo + ADR trên main)
| Spike | Nhánh | Kết quả |
|---|---|---|
| F01 LibRaw | `spike/f01-libraw` | **Go** — Windows MSVC (Actions) 3 route đều 10/10 file, 0 khác biệt Win↔Linux; route B (CMake, DLL) 145 s; bộ cài phải kèm `libraw.dll`, `libz.dll`, `jpeg62.dll`. ADR-011 chờ duyệt |
| F03 AI runtime | `spike/f03-ai-runtime` | CPU + fallback GPU→CPU đã chứng minh trên Windows/Linux; **DirectML chưa đo** (runner không GPU); fp16 trên CPU không dùng (DEC-052). ADR-013 chờ duyệt |
| F02 preview sink | — | Chưa chạy (cần Windows có GPU) |

## Việc tiếp theo (theo thứ tự)
1. ~~**PO Gate G0**~~ — **đã chốt 2026-12-17**: Q-01…Q-22 theo "Đề xuất" (`01_CONCEPT_CLARITY.md` §7.1); phần pháp lý Q-09/14/16/17/21 chờ Legal; cập nhật NFR-009/PERF-08, FR-006, FR-106/107/116 theo hệ quả.
2. **Duyệt** CHG-001…009, ADR-011, ADR-013; chuyển spec Sprint 0–1 (F00–F06, P01–P05, P13, U02) từ Draft → Review → Approved.
3. **Trên máy Windows có GPU**: chạy F03 với `--features directml` (`spikes/ai-bench`, nhánh `spike/f03-ai-runtime`) và spike F02 (preview sink) — điền vào `verification.md` tương ứng.
4. ~~Chạy speclint đợt cuối~~ — xong, 0 lỗi; FR-136 đã gộp vào U08 (DEC-150).
5. **Rà nốt tài liệu theo DEC đợt 6**: `03_LICENSING` §5–7, `07_SEC` §3/§7, `04_INFRA` §8/§10 (bộ env mới); viết lại `11-legal/02_PRIVACY_POLICY_DRAFT.md` theo Luật 91/2025 (cần luật sư). FR-136 đã gộp vào SPEC-U08 (DEC-150); ngưỡng trong Q-U08-10 chờ AI/QA chốt.
   Sửa tài liệu: TC-INT-UPD-009 bỏ "grace offline N ngày" (DEC-140); trích dẫn NĐ 13/2023 trong NFR-050, 05_OBS §7, 04_INFRA §7 thay theo DEC-026; căn chỉnh 03_LICENSING §2, 07_SEC §2/§5, 04_INFRA §2–3, 05_API_CONTRACTS §12, 11-legal/01 §4.
6. **Pháp lý** (blocker): BLK-005 (EULA/dịch ngược, golden Lightroom), BLK-008/Selfie Multiclass (xác nhận license bằng văn bản), BLK-011 (dữ liệu khuôn mặt — Luật 91/2025), **BLK-012** (chưa có model inpainting thương mại sạch), RISK-018 (FTO: guided filter, PatchMatch, Poisson, MLS, Hough).
7. **Dependabot PR** đang mở: comment `@dependabot rebase` để chạy lại CI (quyền CI đã sửa).

## Lệnh nhanh
```bash
cargo build -p speclint --release && ./target/release/speclint check specs docs
pnpm install && pnpm i18n:check && pnpm test
cargo nextest run --workspace
```
Dữ liệu test RAW (10 file CC0, không nằm trong repo): xem `testdata/spike-f01/MANIFEST.json` và `tools/ci/fetch_testdata.py` trên nhánh `spike/f01-libraw`; đặt `LITERAW_TESTDATA`.
