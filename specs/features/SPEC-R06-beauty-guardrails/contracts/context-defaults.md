# Hợp đồng — Phân giải Context Profile → mặc định retouch (SPEC-R06)

> Nguồn dữ liệu: `docs/06-research/context_profiles.json` (15 id) — sở hữu nội dung: SPEC-L04 / Trend Curator. R06 sở hữu **schema phần retouch/guardrail** dưới đây, logic phân giải, kẹp và ánh xạ sang R01–R05. Trường đánh dấu *(suy ra)* chưa có trong JSON (Q9 spec). Mức level theo DEC-089: business rule thắng (graduation, aodai = 1 — BR-009; prewedding = 2 — BR-010), khớp `context_profiles.json` đã sửa.

## 1. Schema (phần R06 đọc)
```json
{
  "id": "wedding",
  "retouch_level_default": 2,
  "default_smoothing_pct": 35,
  "liquify_max_pct": { "face": 4, "body": 3, "eye": 5 },
  "grain_level": 1,
  "max_delta_L": 8,
  "guard_rules": { "G06": true, "G07": false },
  "guard_overrides": { "G03.red": 12 }
}
```
- `retouch_level_default` ∈ 0..3; `default_smoothing_pct` ∈ 0..70; `liquify_max_pct.*` ∈ 0..trần tuyệt đối R05 (face 6, eye 15, body 10); `grain_level` ∈ 0..3; `max_delta_L` ∈ 2..12 *(suy ra từ `global_skin_targets`)*; `guard_rules` *(suy ra)*; `guard_overrides` chỉ cho ô ⚙ trong `guardrail-rules.md` §2, ngoài khoảng ⇒ kẹp.

## 2. Bảng phân giải (snapshot TC-UNIT-GRD-008)
| id | level | smoothing | face | eye | body | max_dL | grain | luật đặc thù |
|---|---|---|---|---|---|---|---|---|
| wedding | 2 | 35 | 4 | 5 | 3 | 8 | 1 | — |
| prewedding | 2 | 45 | 5 | 6 | 4 | 8 | 1 | — |
| graduation | 1 | 25 | 3 | 4 | 2 | 8 | 1 | G-10 |
| corporate | 1 | 10 | 0 | 0 | 0 | 4 | 0 | G-07, G-11 |
| beauty_ad | 3 | 50 | 4 | 5 | 0 | 8 | 0 | G-09 |
| fashion | 2 | 30 | 5 | 6 | 5 | 8 | 2 | G-09 |
| street | 0 | 0 | 0 | 0 | 0 | 8 | 2 | — |
| travel | 1 | 10 | 0 | 0 | 0 | 8 | 1 | — |
| food | 0 | 0 | 0 | 0 | 0 | 8 | 0 | luật mặt chỉ chạy nếu có mặt |
| product | 0 | 0 | 0 | 0 | 0 | 8 | 0 | như food |
| newborn | 1 | 20 | 0 | 0 | 0 | 8 | 1 | — |
| elderly | 1 | 15 | 2 | 0 | 0 | 8 | 1 | — |
| mens | 1 | 15 | 3 | 3 | 0 | 8 | 1 | — |
| aodai | 1 | 30 | 3 | 4 | 3 | 8 | 1 | — |
| night_neon | 1 | 20 | 2 | 3 | 0 | 8 | 2 | G-06 tắt |
| none | (từ thao tác; mặc định 1) | trần level | trần level 0/2/4/5 | 5 | — | 8 | — | G-07/09/10/11 tắt |

## 3. `defaults_for(ctx)` → tham số tự động
| Tính năng | Giá trị |
|---|---|
| R01 mịn da | `level = ctx.level`; `amount = min(ctx.smoothing, trần smoothing level [0, 20, 35, 50])`; level 0 ⇒ không tạo lớp |
| R01 giữ kết cấu | mặc định level (R01 `level_defaults`) |
| R02 mụn / nếp / quầng | mặc định level R02 với `ctx.level` |
| R03 tông | `tone_preset = keep`, `tone_amount` mặc định level R03; `max_delta_L` = ctx.max_dL dùng làm trần `auto` |
| R04 mắt/răng | bảng level R04 (L1: 10/25/0, 15; L2: 20/40/15, 25; L3: 30/50/25, 35); `corporate` ⇒ tối đa L1; môi không tự động |
| R05 liquify | luôn 0 (không tự áp — Constitution 7.4); trần cho `limit(preset/sync)` = (ctx.face, ctx.eye) |
| L03 grain | chỉ đọc (G-11) |

## 4. Kẹp & dự phòng (REQ-R06-22)
1. Trường thiếu ⇒ giá trị của `none` cho trường đó.
2. Sai kiểu/ngoài khoảng ⇒ kẹp về §1; `liquify_max_pct` > trần tuyệt đối ⇒ trần tuyệt đối.
3. id không biết ⇒ `none`.
4. Mỗi lỗi: log `warn` `{ctx_id, field, reason}`; `info` `retouch.guard.info_context_invalid` một lần mỗi phiên.

## 5. Ghi đè người dùng
`disable_for_context` và chỉnh ngưỡng (nâng cao, U09) ghi vào ghi đè ngữ cảnh do L04 lưu; R06 hợp nhất: dữ liệu gốc ⊕ ghi đè ⇒ kẹp §4.
