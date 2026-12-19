---
id: CHG-0024
title: Đồng bộ README/DEC sau CHG-0014…0023, chấp nhận ADR-012 (preview sink), thêm webview2-com và windows vào BOM
spec: SPEC-F02 + SPEC-P06..P12 + SPEC-U03
status: Approved
owner: Tech Lead
---
# CHG-0024 — Đồng bộ tài liệu sau các duyệt CHG-0014…0023 và chấp nhận ADR-012

> Duyệt bởi Tech Lead theo ủy quyền của chủ dự án (2026-12-19). Chỉ đổi tài liệu index/quyết định và trạng thái ADR; không đổi spec nội dung, không đổi mã.

## Vì sao
CHG-0015…0022 đã đưa SPEC-P06…P12 và SPEC-U03 sang `Approved` trong spec, nhưng `specs/README.md` còn ghi `Draft`. CHG-0014 (mã spike trên main ở `spikes/`) và CHG-0015…0023 chưa có dòng trong bảng CHG của README. `06_CONSISTENCY_DECISIONS.md` chưa có DEC cho các quyết định này. ADR-012 còn `proposed`, trong khi dữ liệu T-F02-07 đã đủ để chấp nhận (ADR-012 mục 5 là điều kiện đảo quyết định, giữ nguyên).

## Thay đổi
1. **ADR-012** (`docs/04-architecture/adr/ADR-012-preview-sink.md`): `status: proposed → accepted`, ngày 2026-12-19, người quyết định là đại diện chủ dự án (orchestrator). Giữ nguyên nội dung quyết định và điều kiện chấp nhận mục 5. Cập nhật các tham chiếu còn ghi "đề xuất"/"có điều kiện" trong `docs/01-pm/05_RISK_BLOCKER_REGISTER.md`, `docs/04-architecture/adr/ADR-013-ai-inference-backend.md`, `specs/README.md` và `contracts/preview-sink.md` của SPEC-F02 (chỉ các dòng trạng thái/tham chiếu, không đổi hợp đồng).
2. **BOM** (`docs/13-open-source/01_OSS_CATALOG.md` §16): thêm `webview2-com` 0.39.1 (MIT) và `windows` 0.62.2 (MIT OR Apache-2.0) làm dependency sản phẩm cho đường SharedBuffer (Windows), nguồn ADR-012 mục 6. Hai crate được bỏ khỏi dòng "chỉ dev/CI" (dòng 22). `cargo deny check` vẫn là cổng bắt buộc khi thêm vào `Cargo.toml`.
3. **Index `specs/README.md`**: SPEC-P06…P12 và SPEC-U03 chuyển `Draft → Approved` (theo CHG-0015…0022); bổ sung bảng CHG các dòng CHG-0014 (mã spike trên main ở `spikes/`, không có tệp CHG) và CHG-0015…0024.
4. **`docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md`**: thêm Đợt 8 với DEC-165…DEC-176 tóm tắt quyết định của CHG-0015…0023 và việc chấp nhận ADR-012.

## Không thay đổi
- Nội dung quyết định của ADR-012 và điều kiện chấp nhận mục 5.
- Spec `Approved` (`spec.md`, `plan.md`, `tasks.md`) của các SPEC liên quan; trạng thái các spec này đã là `Approved`.
- Mã nguồn trong `crates/` và `spikes/`.

## Kiểm chứng
- `cargo run -q -p speclint -- check specs docs` → 0 lỗi.
- Không có dependency mới được thêm vào `Cargo.toml` trong CHG này.

## Rủi ro còn mở
- Đường SharedBuffer chưa có số đo E2E trên M-B/M-C (ADR-012 mục 5); quyết định có thể đảo theo điều kiện đó.
- CHG-0014 không có tệp CHG riêng trong `specs/changes/`; chỉ ghi nhận trong README và không tạo DEC.
