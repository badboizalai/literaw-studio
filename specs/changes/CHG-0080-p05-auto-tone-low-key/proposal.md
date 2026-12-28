---
id: CHG-0080
title: Ngưỡng "low-key không bị kéo > +1 EV" của auto tone v0 (T-P05-22) không đạt được trên SYN-EXP
spec: SPEC-P05
status: Approved
date: 2026-12-28
owner: Imaging Lead
---

## Vấn đề
`tasks.md` T-P05-22 (Test trước TC-INT-TONE-003) yêu cầu đồng thời trên SYN-EXP:
1. cảnh lệch phơi sáng −3…+2 EV trở về `|ℓ_key| ≤ 0,5 EV` (AC-P05-13), và
2. "low-key cố ý không bị kéo > +1 EV".

`tools/golden-gen/src/syn_exp.rs` (T-P05-02) sinh cảnh low-key cố ý (key −2,5 và −2,0) bằng **cùng một hàm** với cảnh
bị thiếu sáng: ảnh xám trung tính, không highlight, không mặt. Hai nhóm có cùng phân bố thống kê, chỉ khác seed
nhiễu. Cảnh thiếu sáng −2 EV cần `ev ≥ +1,5`; cảnh low-key −2 EV cần `ev ≤ +1`. Không thuật toán thống kê ảnh nào
thoả cả hai.

## Số đo
Công thức `plan.md` §8 nguyên văn (`cargo test -p literaw-core --test auto_tone -- --nocapture`, seed 1):

| scene | key (EV) | cố ý low-key | `exposure.ev` đề xuất |
|---|---|---|---|
| 0 | −3 | không | +2,55 |
| 0 | −2 | không | +1,70 |
| 1 | −2 | không | **+1,75** |
| 10 | −2,5 | có | **+2,10** |
| 11 | −2 | có | **+1,75** |

Vế 1 đạt trên cả 60 cảnh lệch phơi sáng.

Khoá bảo vệ của §8 (`p99 + ev > 4`) không kích hoạt ở đây. Kể cả thêm highlight, để `ev ≤ +1` cần
`p99 ≥ ev₀ + 2` (`ev₀ = −0,85·ℓ_key`), tức `p99 ≥ 3,7` với key −2. Trắng cảm biến chưa nhân base EV chỉ ở
`ℓ ≈ 2,44`, nên khoá này không giữ được ngưỡng +1 với low-key thường gặp.

## Phương án
- **A (khuyến nghị):** giữ công thức §8. Bỏ "low-key cố ý không bị kéo > +1 EV" khỏi Test trước của T-P05-22; low-key
  được đánh giá thủ công trên AUTO-SET (AC-P05-13 và `golden-manifest.json` đã quy định vậy, gate máy không có ngưỡng này).
- **B:** đổi công thức §8 để nhận ra low-key bằng tín hiệu ngoài thống kê ảnh (độ sáng cảnh từ EXIF: tốc độ, khẩu, ISO),
  và cho SYN-EXP mang tín hiệu đó. Đổi hợp đồng `auto_tone`; chưa đo.

## Trạng thái nhánh `feat/T-P05-22`
- Đã có: `stats/auto_tone.rs` (công thức §8) + test; test low-key để `#[ignore = "CHG-0080…"]`.
- Chờ duyệt CHG: IPC `dev_auto_tone` (`develop/auto_commands.rs`, bindings, permission, API_VERSION), trạng thái
  task, `verification.md`, PR.

## Phê duyệt

Tech Lead (chủ dự án ủy quyền), 2026-12-28.

- Phương án A: giữ công thức plan §8, bỏ điều kiện "low-key cố ý không bị kéo > +1 EV" khỏi Test trước của T-P05-22. AC-P05-13 không đổi.
- Lý do: trong SYN-EXP, cảnh low-key cố ý và cảnh thiếu sáng cùng key có cùng thống kê, nên hai điều kiện loại trừ nhau.
- Test low-key đang `#[ignore]` thì xóa, không để lại. Low-key vẫn được chấm thủ công trên AUTO-SET.
