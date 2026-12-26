# Hợp đồng — Phân giải Context Profile → mặc định retouch (SPEC-R06)

> Nguồn dữ liệu: `docs/06-research/context_profiles.json` (15 id) — sở hữu nội dung: SPEC-L04 / Trend Curator. R06 sở hữu **schema phần retouch/guardrail** dưới đây, logic phân giải, kẹp và ánh xạ sang R01–R05. Loader của L04 chuẩn hóa bản ghi nghiên cứu: `skin_retouch_level` → `retouch_level_default`. Trường chưa có trong nguồn được suy ra theo §2. `none` là giá trị dự phòng, không phải profile thứ 16. Mức level theo DEC-089: business rule thắng (graduation, aodai = 1 — BR-009; prewedding = 2 — BR-010), khớp `context_profiles.json` đã sửa.

## 1. Schema chuẩn hóa (object `retouch` do L04 cung cấp)
```json
{
  "id": "wedding",
  "retouch_level_default": 2,
  "default_smoothing_pct": 35,
  "liquify_max_pct": { "face": 4, "body": 3, "eye": 5 },
  "grain_level": 1,
  "max_delta_L": 8,
  "guard_rules": { "G06": true },
  "guard_overrides": {}
}
```
- `retouch_level_default` ∈ 0..3; `default_smoothing_pct` ∈ 0..70; `liquify_max_pct.*` ∈ 0..face 6, eye 15; body 6 theo DEC-118 (giữ dữ liệu, chưa thi hành v1); `grain_level` ∈ 0..3; `max_delta_L` ∈ 2..12 *(suy ra từ `global_skin_targets`)*; `guard_rules` *(suy ra)*; `guard_overrides` chỉ cho ô ⚙ trong `guardrail-rules.md` §2, ngoài khoảng ⇒ kẹp. G-03 đỏ 12 theo DEC-083, cố định; giá trị 15 trong nguồn nghiên cứu không được nhập. Các luật bật mặc định nếu không có ngoại lệ §2.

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
| none | (từ thao tác; mặc định 1) | trần level | trần level 0/2/4/5 | trần level 0/3/5/6 | 0 | 8 | 0 | G-07/09/10/11 tắt |

G-05 dùng `global_skin_targets.max_delta_L_default` (8) và `max_delta_L_corporate` (4) làm ngưỡng cảnh báo; R03 giữ trần riêng DEC-076. Mặc định `none` lấy từ level hợp lệ của thao tác; giá trị vàng G-03 riêng cho `none` vẫn là 5 %.

## 3. `defaults_for(ctx)` → tham số tự động
| Tính năng | Giá trị |
|---|---|
| R01 mịn da | `level = ctx.level`; `amount = min(ctx.smoothing, trần smoothing level [0, 20, 35, 50])`; level 0 ⇒ không tạo lớp |
| R01 giữ kết cấu | mặc định level (R01 `level_defaults`) |
| R02 mụn / nếp / quầng | mặc định level R02 với `ctx.level` |
| R03 tông | `tone_preset = keep`, `tone_amount` mặc định level R03; `skin_tone` chỉ khi người dùng chọn; trần hiệu ứng `min(6, ctx.max_delta_l)` theo DEC-076, `corporate` tắt tự áp tông |
| R04 mắt/răng | bảng level R04 (L1: 10/25/0, 15; L2: 20/40/15, 25; L3: 30/50/25, 35); `corporate` ⇒ tối đa L1; môi không tự động |
| R05 liquify | luôn 0 (không tự áp — Constitution 7.4); trần cho `limit(sync)` = (ctx.face, ctx.eye) cùng trần nhận diện R05, sau xác nhận |
| L03 grain | chỉ đọc (G-11) |

## 4. Kẹp & dự phòng (REQ-R06-22)
1. Trường thiếu ⇒ giá trị của `none` cho trường đó.
2. Sai kiểu hoặc số không hữu hạn ⇒ dự phòng `none` cho trường đó. Số hữu hạn ngoài khoảng ⇒ kẹp theo §1.
3. id không biết ⇒ `none`.
4. Lỗi dữ liệu: log `warn` với mã trường/lý do tĩnh và số lượng; `info` `common.guard.info_context_invalid` một lần mỗi phiên.

## 5. Ghi đè từ dữ liệu profile
R06 áp `guard_rules` và `guard_overrides` hợp lệ từ dữ liệu hệ thống L04, rồi kẹp theo §4. Giao diện sửa/tắt luật và lưu ghi đè của người dùng hoãn sau v1.
