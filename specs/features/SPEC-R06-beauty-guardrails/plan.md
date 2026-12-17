---
id: PLAN-R06
spec: SPEC-R06
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-R06 (Engine rào chắn thẩm mỹ + mặc định ngữ cảnh)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Đánh giá cục bộ, log chỉ mã luật/mức (REQ-R06-27) |
| 2 Không phá hủy | ✔ | Hành động là bước lịch sử trên tham số; "Bỏ qua" chỉ metadata |
| 3 Hiệu năng | ✔ | Hàm thuần ≤ 1 ms, không chạy trong frame preview |
| 4 Chính xác | ✔ | Ngưỡng cố định trong hợp đồng, unit biên ngưỡng + trễ |
| 5–6 i18n/Tooltip | ✔ | `retouch.guard.*` 4 trường + message ICU vi/en |
| 7.1 Rào chắn | ✔ | Đây là triển khai chính; không chặn; mặc định không vượt (REQ-R06-28) |
| 7.2 Ngữ cảnh | ✔ | Phân giải 15 profile + `none` |
| 7.3 Trước/sau | ✔ | Xem trước diff trước khi áp hành động |
| 7.4 Không tự động đổi mặt | ✔ | R05 không có mặc định tự động; `limit` chỉ giảm, không tăng |
| 9 Clean-room | ✔ | Luật từ tài liệu nội bộ 09_BEAUTY/BR/DEC |
| 10 Test-first | ✔ | Bảng test biên cho từng luật viết trước |
| 11 A11y | ✔ | aria-live, không chỉ màu, bàn phím |
| 12 Ổn định | ✔ | Dữ liệu ngữ cảnh hỏng → kẹp/`none`, không panic |

## 2. Thiết kế
### 2.1 Vị trí
- `literaw-retouch::guard::{rules, engine, hysteresis, limit, context, meter, vectorscope}` — thuần CPU, không phụ thuộc GPU.
- `src-tauri::commands::guard` — `guard_list`, `guard_action`, `guard_dismiss`, `guard_apply_full`, `ctx_resolve`.
- `ui/src/lib/retouch/guard/` — `GuardPanel.svelte`, `GuardToast.svelte`, `MeterBars.svelte`, `LimitNotice.svelte`.
### 2.2 Luồng
1. R01–R05 cập nhật tham số → render → số đo (debounce 150 ms) → `evaluate` → `dev://guard-meter`; khi thả control → áp trễ → `dev://guard-changed`.
2. Nguồn tự động → `limit(source)` trước khi ghi tham số → `LimitReport` → `dev://guard-limit`.
3. Hành động → `guard_action(preview)` → diff → xác nhận → một bước lịch sử → đánh giá lại.
### 2.3 Chi tiết
- Bảng luật là dữ liệu tĩnh (`const RULES: [RuleDef; 13]`) với hàm điều kiện thuần; ngưỡng ⚙ đọc từ `ResolvedContext.overrides`.
- Trễ: `GuardState.active`; tắt chỉ khi qua biên trễ (§2 guardrail-rules).
- `skin_line_dev_deg` tính trên preview đã giảm cỡ (không trên ảnh linear) vì luật vectorscope là chuẩn hiển thị.
- `limit` dùng `scale_to_caps` của R05 và `level_defaults`/`AUTO_CAP` của R01/R04; không tái cài đặt toán của chúng.
### 2.4 Phương án đã cân nhắc
- Engine luật cấu hình bằng DSL/JSON: loại — khó kiểm thử, rủi ro bảo mật; giữ luật trong code, chỉ ngưỡng cấu hình.
- Auto-limit cả chỉnh tay: loại — trái BR-014 và Concept §2 (cảnh báo không chặn).
- Cảnh báo khi đang kéo: loại — nhấp nháy, mù cảnh báo; chỉ cập nhật panel.

## 3. Contracts
- `contracts/guardrail-rules.md`, `contracts/context-defaults.md`, `contracts/ipc-guardrails.md`, `contracts/guardrail_types.rs`.

## 4. Chiến lược kiểm thử
- Unit: bảng biên mỗi luật (dưới/đúng/trên ngưỡng, trễ, thiếu số đo), xác định (proptest hoán vị đầu vào), `plastic`, vectorscope (màu tổng hợp với góc biết trước), phân giải ngữ cảnh (snapshot 16 dòng), kẹp dữ liệu hỏng.
- Integration: `limit` với R01/R04/R05 thật, hành động một bước lịch sử, dismiss + sidecar, G-10 batch, mạng 0 byte.
- E2E (Playwright + NVDA thủ công): toast sau khi thả, xem trước diff, Áp đủ mức, aria-live.
- Golden: bias Monk (tỉ lệ cảnh báo), BAP mặc định ngữ cảnh ≥ 95 % không vàng/đỏ.
- Perf: criterion `evaluate` 16 mặt, độ trễ thả → toast.

## 5. Rollout
- Cờ `retouch_guardrails_v1` (mặc định bật khi R01 phát hành); `guard_g12`, `guard_g13` mặc định tắt tới khi có DEC.
- Ngưỡng ⚙ hiệu chỉnh qua dữ liệu ngữ cảnh (L04), không cần bản build mới.

## 6. Rủi ro & spike
- Spike 1 ngày: tỉ lệ G-06 trên bộ chân dung Monk (vectorscope) trước khi bật mặc định.
- Rủi ro mù cảnh báo: đo số toast/phiên trong beta (cục bộ, opt-in).
- Phụ thuộc song song L04: hợp đồng `context-defaults.md` §1 cần chốt với L04 (Q6).
