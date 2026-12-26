---
id: PLAN-R06
spec: SPEC-R06
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-R06 (Engine rào chắn thẩm mỹ + mặc định ngữ cảnh)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Đánh giá cục bộ, log chỉ mã luật/mức (REQ-R06-27) |
| 2 Không phá hủy | ✔ | Hành động là bước lịch sử trên tham số; "Bỏ qua" chỉ trong bộ nhớ EditSession |
| 3 Hiệu năng | ✔ | Hàm thuần ≤ 1 ms, không chạy trong frame preview |
| 4 Chính xác | ✔ | Ngưỡng cố định trong hợp đồng, unit biên ngưỡng + trễ |
| 5–6 i18n/Tooltip | ✔ | `retouch.guard.*` 4 trường + message ICU vi/en ở `common.warning`; History theo `common.history.*` |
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
- `literaw-core` nối số đo R01–R05 từ N15, mask `face_skin` của M04 (A03/A04) và grain N16 từ P02. R06 dùng frame quan sát sRGB sau P04/P11, ở ngoài đường tới hạn; không thêm node hay section tham số.
- `crates/literaw-app/src/ipc/retouch_guardrails.rs` — `guard_list`, `guard_action`, `guard_dismiss`, `guard_apply_full`; app truy cập lõi retouch qua `literaw-core` theo đồ thị crate.
- `ui/src/lib/panels/retouch/guard/` — `GuardPanel.svelte`, `GuardToast.svelte`, `MeterBars.svelte`, `LimitNotice.svelte`.
### 2.2 Luồng
1. R01–R05 cập nhật tham số → render → số đo (debounce 150 ms) → `evaluate` áp trễ → `dev://guard-meter` và `dev://guard-changed`; UI hoãn hiện/ẩn tới sau khi thả control.
2. Nguồn tự động → `limit(source)` trước khi ghi tham số → `LimitReport` → `dev://guard-limit`.
3. Hành động → `guard_action(preview)` → diff → xác nhận → một bước lịch sử → đánh giá lại. So `paramsVersion` trong lần ghi để loại diff cũ.
4. Khi lô áp xong, đánh giá G-10 từ số ảnh đích đủ điều kiện; thông báo kết quả dùng cùng id lô U08.
### 2.3 Chi tiết
- Bảng luật là dữ liệu tĩnh (`const RULES: [RuleDef; 13]`) với hàm điều kiện thuần; ngưỡng ⚙ đọc từ `ResolvedContext.overrides` lấy từ dữ liệu hệ thống L04. G-12/G-13 chỉ mức vàng; G-13 dùng hình học theo DEC-081.
- Trễ: `GuardState.active`; tắt theo biên trễ hoặc khi mất số đo (§2 guardrail-rules). Dismiss theo (luật, faceId, mức), xóa khi đóng EditSession.
- `skin_line_dev_deg` tính trên preview đã giảm cỡ (không trên ảnh linear) vì luật vectorscope là chuẩn hiển thị.
- `limit` dùng `scale_to_caps` của R05 và `level_defaults`/`AUTO_CAP` của R01/R04; không tái cài đặt toán của chúng. L01 đưa `retouch_recipe` sau Amount; U08 đưa tham số đã xác nhận theo ngữ cảnh đích. Ghi P02 qua `EditSession` vào `/retouch/layers` bằng một thay đổi đã kiểm, History P13 tự ghi RFC 6902. Không thêm trường sidecar.
### 2.4 Phương án đã cân nhắc
- Engine luật cấu hình bằng DSL/JSON: loại — khó kiểm thử, rủi ro bảo mật; giữ luật trong code, chỉ ngưỡng cấu hình.
- Auto-limit cả chỉnh tay: loại — trái BR-014 và Concept §2 (cảnh báo không chặn).
- Cảnh báo khi đang kéo: loại vì dễ nhấp nháy; trong lúc kéo chỉ cập nhật panel.

## 3. Contracts
- `contracts/guardrail-rules.md`, `contracts/context-defaults.md`, `contracts/ipc-guardrails.md`, `contracts/guardrail_types.rs`.

## 4. Chiến lược kiểm thử
- Unit: bảng biên mỗi luật (dưới/đúng/trên ngưỡng, trễ, thiếu số đo), xác định (proptest hoán vị đầu vào), `plastic`, vectorscope (màu tổng hợp với góc biết trước), phân giải ngữ cảnh (snapshot 16 dòng), kẹp dữ liệu hỏng.
- Integration: `limit` với R01/R04/R05 thật, hành động một bước lịch sử, dismiss theo phiên và đối chiếu sidecar không đổi, G-10 batch, mạng 0 byte.
- E2E (Playwright + NVDA thủ công): toast sau khi thả, xem trước diff, Áp đủ mức, aria-live.
- Golden: bias Monk (tỉ lệ cảnh báo), BAP mặc định ngữ cảnh ≥ 95 % không vàng/đỏ.
- Perf: criterion `evaluate` 16 mặt, độ trễ thả → toast.

## 5. Rollout
- `retouch_guardrails_v1` mặc định bật khi retouch v1 phát hành và đạt gate Monk/BAP; G-12/G-13 bật mức vàng trong bộ luật. Khi thiếu số đo, bỏ qua luật tương ứng.
- L04 sở hữu dữ liệu 15 profile; dùng phân giải nội bộ R06. Hạng mục hoãn và lý do nằm ở spec §2/§9; thay ngưỡng đã khóa cần CHG.

## 6. Rủi ro & spike
- Đo G-06 và độ chênh các nhóm Monk, BAP và p95 ở T-R06-10; thiếu ảnh có release không tính đạt.
- Gộp toast để giảm quá tải cảnh báo. Mọi số đo và đánh giá trong phiên ở cục bộ.
