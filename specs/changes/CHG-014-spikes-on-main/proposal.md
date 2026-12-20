---
id: CHG-014
title: Code spike nằm trên main trong spikes/<name>/ (thay cho nhánh spike/* không merge)
spec: SPEC-F02
related: SPEC-F01, SPEC-F03, SPEC-U02, SPEC-P05, SPEC-P11, SPEC-P12, SPEC-F04, constitution 13.1 (xem CHG-014-spikes-on-main-f01, -f03)
status: Approved            # Draft|Review|Approved|Merged|Rejected
owner: Tech Lead
---
# CHG-014 — Code spike nằm trên main trong `spikes/<name>/`

> Nguồn quyết định: chủ dự án (project owner), chốt ngày 2026-12-19. Thay thế quy tắc "spike làm trên nhánh `spike/*`, không merge `main`" đang ghi trong `specs/constitution.md` 13.1, `specs/README.md` và các `SPEC-*` có spike. Tham chiếu: CHG-010 (ghi nhận spike cũ trên nhánh `spike/f04-specta`, `spike/f05-paraglide`; giữ nguyên như bản ghi lịch sử).

## Quyết định
1. Code spike được đặt trên `main`, trong thư mục `spikes/<name>/`.
2. Mỗi crate spike có `publish = false` và **không là dependency** của bất kỳ crate/app nào trong `crates/` hoặc `src-tauri/`.
3. Không tạo/không dùng nhánh `spike/*` cho spike mới. Các nhánh `spike/*` đã có không còn là nơi lưu code chính thức.
4. Spike vẫn phải có nhãn spike, time-box, và báo cáo + ma trận quyết định như trước (REQ-F01-01, REQ-F02-01, REQ-F03-01 giữ nguyên về nội dung).

## Vì sao
- PR #76, #78, #87, #90 đã merge `spikes/preview-sink` vào `main`; trên thực tế quy tắc "không merge" đã bị vượt qua.
- CI kiểm tra code spike (fmt/clippy/test/deny/spec-gate) ngay trên `main`, nên spike ngoài `main` không được kiểm tra liên tục.
- Không có crate nào của app phụ thuộc vào `spikes/`, nên đưa spike lên `main` không ảnh hưởng build/bản phát hành, miễn là `publish = false` và không là dependency.

## Ảnh hưởng
- **Tài liệu đã cập nhật (cùng PR này):** `specs/constitution.md` 13.1; `specs/README.md`; các `Files:`/spec/tasks/verification/plan có dòng "không merge" của spike trong `SPEC-F01`, `F02`, `F03`, `F04` (plan), `P04`, `P05`, `P06`, `P07`, `P11`, `P12`, `R05`, `R07`, `L05`, `U01`, `U02`, `U04`. Các dòng này được thay bằng "trên `main` trong `spikes/<name>/` (CHG-014)".
- **Giữ nguyên (bản ghi lịch sử):** `specs/changes/CHG-010-spike-f04-f05/proposal.md`, `SPEC-F04/plan.md` §Spike T-F04-01 (Done, CHG-010), `SPEC-F05/plan.md` §Spike T-F05-01 (Done, CHG-010).
- **Không đổi nội dung kỹ thuật** của spike, số đo, DEC, hay TC.
- Không sửa `specs/features/*/spec.md` ngoài các dòng quy tắc spike nêu trên.

## Delta yêu cầu
### MODIFIED
- `specs/constitution.md` 13.1: "trừ spike có nhãn, timebox, và không merge vào main" → "trừ spike có nhãn, timebox, đặt trong `spikes/<name>/` trên main, không là dependency của app (CHG-014)".
- Mọi spike của `SPEC-F01…F03` và các spike tuning/spike đo khác: "nhánh `spike/*`, không merge `main`" → "`spikes/<name>/` trên `main` (CHG-014)".
- `SPEC-F04` plan (bảng §13): "không merge main" → "nằm trên main trong `spikes/` (CHG-014)".

### ADDED
- Không có REQ/TC mới. Quy định trên là thay đổi quy trình, không phải yêu cầu sản phẩm.
