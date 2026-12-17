---
id: PLAN-L04
spec: SPEC-L04
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-L04 (Context Profiles + trend pack)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Dữ liệu cục bộ; gợi ý không lưu đặc trưng da/mặt; pack cài từ tệp |
| 2 Không phá hủy | ✔ | Chọn ngữ cảnh không đổi params; "Áp ngữ cảnh" = 1 entry History |
| 3 Hiệu năng | ✔ | Nạp ≤ 10 ms; gợi ý ≤ 50 ms |
| 4 Chính xác màu | ✔ | Cổng máy đo Δh/ΔL\* da; golden preset đạt |
| 5 i18n | ✔ | Mọi tên/lý do qua key |
| 6 Tooltip | ✔ | 4 trường cho profile, preset, nút |
| 7 Rào chắn | ✔ | Mặc định nhẹ, ô "kèm làm đẹp" tắt, BR-014 không chặn, tên trung tính (DEC-076) |
| 8 License | ✔ | Asset pack chỉ CC0/nội bộ; LUT tự tạo |
| 9 Clean-room / 9.3 | ✔ | Không thương hiệu/tên người; tham số từ research công khai |
| 10 Test-first | ✔ | Schema/snapshot/cổng máy trước dữ liệu |
| 11 A11y | ✔ | Dropdown bàn phím, huy hiệu bằng chữ |
| 12 Ổn định | ✔ | Kẹp/dự phòng, profile thiếu ⇒ `none` |

## 2. Thiết kế
### 2.1 Vị trí
- `resources/context/profiles.v1.json` (dữ liệu, Trend Curator sở hữu), `resources/presets/trend-2026-1.literaw-pack` (build từ `content/trend/` bằng `tools/pack-build`).
- `crates/literaw-io/src/context/` — `file.rs` (serde + validate + alias), `custom.rs` (profile người dùng), `suggest.rs` (luật thuần), `order.rs` (thứ tự preset theo ngữ cảnh).
- `crates/literaw-app/src/context/commands.rs` — IPC `ctx_*`; "Áp ngữ cảnh" dựng patch: tone delta + (tùy chọn) `ApplyPlan` L01 + (tùy chọn) `ret_apply_auto` R01..R04 → gộp **một** entry History (P13 `compound`).
- R06: L04 cung cấp `ContextProvider` trả `RetouchDefaults` + ghi đè người dùng; R06 `resolve` đọc qua trait (không phụ thuộc vòng).
- `tools/trend-gate/` — CLI chạy cổng máy (render headless P11 + đo M04/R06 SkinMetrics) xuất `gate_report.json`; `tools/pack-build/` — chuyển research JSON → preset L01, kiểm §4.4, đóng gói.
- `ui/src/lib/context/{ContextSelector,ContextCard,ApplyContextDialog,CustomProfileEditor,Onboarding}.svelte`, `ui/src/lib/preset/SuggestStrip.svelte`.

### 2.2 Luồng "Áp ngữ cảnh"
```mermaid
sequenceDiagram
  participant UI
  participant App as literaw-app ctx_apply
  participant L01 as preset engine
  participant R as retouch (R01–R04, R06)
  participant H as History (P13)
  UI->>App: ctx_apply(session, {with_preset, with_retouch})
  App->>App: patch tone delta (+ WB tương đối)
  opt with_preset
    App->>L01: ApplyPlan(recommended[0], amount_default)
  end
  opt with_retouch và level > 0
    App->>R: ret_apply_auto(defaults_for(ctx))
  end
  App->>H: một entry compound label=history.context_apply
  App-->>UI: HistoryEntryId
```

### 2.3 Gợi ý (v1)
- Đặc trưng: CCT as-shot (P05 `dev_wb_info`), Y trung vị ở L3, số mặt + L\* da trung vị (M03/M04, khi có) — tính khi mở ảnh, giữ trong bộ nhớ phiên.
- Điểm: `score = 2·[preset ∈ recommended] + 1·[context khớp] + Σ luật (+1 indoor_warm nếu tag warm và CCT < 4500, +1 night nếu tag intentional_cast/grain và Y < 0,05, −∞ nếu avoid_context hoặc avoid_tags khớp, −∞ nếu preset có tag `pink` và skin_l_median thấp… theo bảng luật trong code dữ liệu `suggest_rules.toml`)`; sắp ổn định theo (score, order); lấy 3–5.

### 2.4 Pack build & cổng
1. `pack-build convert`: research JSON → `content/trend/presets/*.json` theo bảng chuyển đổi L01; điền `context` (id profile) từ `trend-pack-manifest.md`.
2. `trend-gate run`: TRD-SET × Amount {default, 150} → `gate_report.json`; CI fail nếu preset trong pack không `machine: pass`.
3. BAP rút gọn thủ công (UX research) → cập nhật `bap` trong report.
4. `pack-build build`: chỉ preset pass/pass (hoặc `experimental` khi PO duyệt), ký ed25519 (L01).

### 2.5 Phương án đã loại
| Phương án | Lý do loại |
|---|---|
| Chọn ngữ cảnh tự áp chỉnh sửa | Vi phạm BR-014/không phá hủy kỳ vọng; khó hoàn tác lô |
| Hardcode 15 profile trong Rust | RISK-011 (cập nhật bằng dữ liệu) |
| Gợi ý bằng ML phân loại cảnh | Chưa có mô hình license sạch; luật đủ cho v1 |
| Preset tông da bằng LUT | DEC-076: phải qua R03 có trần |

## 3. Contracts
- `contracts/context_profile.schema.json`, `contracts/context_profile_types.rs`, `contracts/profiles-catalog.md`, `contracts/trend-pack-manifest.md`, `contracts/bap-lite-protocol.md`, `contracts/i18n-keys.md`.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit | schema + snapshot 15 profile, alias, kẹp/dự phòng, luật gợi ý, i18n + từ cấm, kiểm pack §4.4 | TC-UNIT-CTX-001…006, TC-UNIT-TRD-001 |
| Integration | chọn ngữ cảnh không đổi params, áp ngữ cảnh 1 entry, corporate/night_neon, profile tùy chỉnh, gợi ý tất định | TC-INT-CTX-001…005 |
| Golden | cổng máy + ảnh preset đạt | TC-GOLD-TRD-001 |
| E2E | thứ tự/huy hiệu preset, pseudo-locale, onboarding usability, BAP | TC-E2E-CTX-001…003, TC-E2E-TRD-001 |

## 5. Rollout
- S7: dữ liệu 15 profile + selector + "Áp ngữ cảnh" (FR-128) sau cờ `context-profiles`; pack chạy cổng máy.
- v1: gợi ý (FR-132), profile tùy chỉnh (FR-131), pack phát hành khi ≥ 30 preset qua BAP (nếu BLK-002 chưa gỡ ⇒ Q7).
- CHG đề xuất: SPEC-P13 (`meta.context_id`), SPEC-R02/R03 (id `male → mens`), SPEC-R06 (graduation/aodai level, `auto_skin_tone`, tag `intentional_cast`).

## 6. Rủi ro
| Rủi ro | Giảm thiểu |
|---|---|
| < 30 preset qua BAP | 40 ứng viên; Curator chỉnh và chạy lại; phát hành "Thử nghiệm" cho phần còn lại (PO) |
| Lệch dữ liệu với R06 | R06 sở hữu schema retouch; test snapshot chung (TC-UNIT-CTX-001 dùng cùng bảng R06 §2 + ngoại lệ) |
| Tên/nhãn gây tranh cãi | Quét từ cấm + duyệt Content/Legal |
| Gợi ý "đánh giá ngoại hình" | Lý do chỉ nói về preset; duyệt Content |
