# HANDOFF — trạng thái dự án (2026-12-18)

Tài liệu ngắn để tiếp tục trên máy local. Chi tiết: `README.md`, `specs/README.md`, `docs/14-spec-driven/`.

## Đã có trên `main`
- Bộ tài liệu dự án đầy đủ: `docs/00`–`docs/14`.
- **55 spec**: **14 Approved** (F00–F06, P01–P05, P13, U02 — 2026-12-18, mọi câu hỏi mở đã chốt, hạng mục cần đo chuyển thành `V-…` trong `verification.md`), 40 Draft, 1 chưa viết (P14 Non-RAW codecs). `speclint` (check/locked/rtm/ci-lint) = 0 lỗi.
- **CHG-001…009 Merged** (đã áp vào spec đích). **DEC-001…161** (`06_CONSISTENCY_DECISIONS.md`, Đợt 7 = đối chiếu sau khi áp CHG).
- **ADR**: 011 Accepted; 012 (preview sink, Mode C mặc định) và 013 (AI backend) Accepted có điều kiện đo GPU; 014 (`literaw-decoder` process) Accepted.
- **Gate G0 đã chốt** (Q-01…Q-22, `01_CONCEPT_CLARITY.md` §7.1).
- Khung code SPEC-F00 (Cargo workspace, Tauri 2.13.1, Svelte 5, speclint, i18n-check, CI). Dependabot được miễn kiểm tra tiêu đề PR (T-F00-14).

## Spike (code ở nhánh riêng)
| Spike | Nhánh | Kết quả |
|---|---|---|
| F01 LibRaw | `spike/f01-libraw` | **Go**, ADR-011 Accepted |
| F03 AI runtime | `spike/f03-ai-runtime` | CPU + fallback OK; **DirectML chưa đo** (điều kiện ADR-013) |
| F02 preview sink | — | Chưa chạy (cần Windows có GPU); ADR-012 mặc định Mode C |

## Việc tiếp theo (theo thứ tự)
1. **Code Sprint 0–1** theo `tasks.md` của các spec Approved (F00 còn lại → F04/F05/F06 → P01/P02/P13 → P03/P04/P05 → U02). Routing: Opus review, Sonnet implement, Haiku test/i18n.
2. **Trên máy Windows có GPU**: F03 `--features directml`, spike F02, các mục `V-…` cần GPU trong `verification.md`.
3. **Pháp lý** (blocker GA): BLK-005, BLK-008/Selfie Multiclass, BLK-011 (Luật 91/2025), BLK-012 (inpainting), RISK-018 (FTO: guided filter, PatchMatch, Poisson, MLS, Hough, synthetic DoF); tên "AdobeRGB-compatible (1998)", dữ liệu phổ X-Rite/BabelColor; viết lại `11-legal/02_PRIVACY_POLICY_DRAFT.md`.
4. Viết **SPEC-P14** (Non-RAW codecs); duyệt các spec Sprint ≥ 2 khi tới lượt.
5. Ngưỡng Q-U08-10 (match exposure/WB) chờ AI/QA; REQ-L02 Tint table còn giá trị ước lượng (chờ REA-02).

## Lệnh nhanh
```bash
cargo build -p speclint --release && ./target/release/speclint check specs docs
pnpm install && pnpm i18n:check && pnpm test
cargo nextest run --workspace
```
Dữ liệu test RAW (10 file CC0, không nằm trong repo): xem `testdata/spike-f01/MANIFEST.json` và `tools/ci/fetch_testdata.py` trên nhánh `spike/f01-libraw`; đặt `LITERAW_TESTDATA`.
