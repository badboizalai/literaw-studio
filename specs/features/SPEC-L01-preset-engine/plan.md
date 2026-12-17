---
id: PLAN-L01
spec: SPEC-L01
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-L01 (Preset engine)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Không mạng; preset không chứa path/EXIF/khuôn mặt (REQ-L01-26) |
| 2 Không phá hủy | ✔ | Áp preset = patch params + 1 entry History; xóa preset qua Thùng rác; ghi nguyên tử |
| 3 Hiệu năng | ✔ | P(t) ≤ 0,5 ms; hover ≤ 150 ms bằng level ≤ L3; thumbnail ưu tiên thấp |
| 4 Chính xác màu | ✔ | Engine chỉ nội suy tham số; ảnh do node P05–P10/L03 (golden riêng) |
| 5 i18n | ✔ | Preset hệ thống qua key; user/pack là nội dung (Q6) |
| 6 Tooltip | ✔ | Key 4 trường cho mọi control browser/thẻ |
| 7 Rào chắn | ✔ | Amount mặc định ≤ 100, cảnh báo > 130 %, không ngoại suy retouch/skin_protect, nhóm WB/retouch opt-in |
| 8 License | ✔ | Pack: asset có `license`; LUT người dùng không tự nhúng |
| 9 Clean-room | ✔ | Định dạng riêng; Amount theo mô tả hành vi công khai |
| 10 Test-first | ✔ | Proptest Amount, fuzz parser/pack trước code |
| 11 A11y | ✔ | Listbox bàn phím, nhãn chữ cho trạng thái tin cậy |
| 12 Ổn định | ✔ | Giới hạn kích thước, zip an toàn, thiếu asset ⇒ bỏ qua phần đó |

## 2. Thiết kế
### 2.1 Vị trí
- `crates/literaw-io/src/preset/` — `file.rs` (serde + validate + migrate), `resolve.rs` (Amount engine thuần), `library.rs` (index, tìm kiếm, thứ tự), `pack.rs` (zip an toàn + manifest + ed25519 — `ed25519-dalek` BSD-3 có trong OSS catalog (dùng cho license D04); crate `zip` cần thêm vào BOM qua `cargo deny check` (DEC-053 kiểu bổ sung)), `report.rs`.
- `crates/literaw-app/src/preset/commands.rs` — IPC tauri-specta; `ApplyPlan` sống trong `EditSession` (P02).
- `ui/src/lib/preset/` — `PresetBrowser.svelte`, `PresetCard.svelte`, `GroupPicker.svelte`, `SavePresetDialog.svelte`; store theo `paramsVersion`.
- Dùng lại: `curve::lerp` (P06), `grading::lerp_wheel` (P07), `wb::mired` (P05), thư viện LUT (P08), `render_thumbnail`/level selector (P11), `History`/`migrate_params_vN` (P13).

### 2.2 Luồng áp preset
```mermaid
sequenceDiagram
  participant UI
  participant Cmd as preset_apply
  participant Ses as EditSession (P02)
  participant Res as resolve()
  participant Hist as History (P13)
  UI->>Cmd: presetId, amount, groups
  Cmd->>Cmd: load + validate + migrate (cache theo hash)
  Cmd->>Ses: snapshot A (path của overlay ∩ groups)
  Cmd->>Cmd: B = A ⊕ overlay (wb tương đối → tuyệt đối; LUT asset → lut_id)
  Cmd->>Res: P(t)
  Res-->>Cmd: merge patch
  Cmd->>Ses: apply_patch(source=preset)
  Ses->>Hist: entry preset_apply {label_params}
  Ses-->>UI: dev://params-changed + frame
```
- Chỉnh Amount: `preset_set_amount` → `resolve(plan, t)` → `EditSession::replace_last_entry` nếu ≤ 3 s và entry cuối là entry preset (BR-004), ngược lại entry `preset_amount`.
- Mở lại ảnh: `preset_amount_state` quét History từ cuối: entry preset gần nhất; mọi entry sau nó không chạm path của nó ⇒ `active` và A = `old` của patch; preset_hash phải khớp tệp preset hiện có (nếu preset bị xóa/sửa ⇒ dùng B từ `value` của patch, vẫn chỉnh được Amount).

### 2.3 Amount engine
Hàm thuần `resolve(plan, t, meta)`; bảng loại từ `ParamMetaTable` (catalog P02 + `x-literaw.preset/group`); tính theo path sắp xếp (tất định). Wheel: gom `h`,`s` cùng zone thành cặp trước khi tính. Kẹp theo schema; làm tròn half-away-from-zero theo `step`.

### 2.4 Preview hover
`preset_preview` dựng params tạm (không qua `ParamStore`), gửi tới `RenderScheduler` với `slot = preview_overlay`, level ≤ L3 (≤ 1024 px cạnh dài) và chất lượng interactive; `preset_preview_end` hủy và phát lại frame thật. Debounce hover 60 ms phía UI.

### 2.5 Thumbnail
`preset_thumb` tạo job ưu tiên thấp; mỗi thumbnail render từ L4/L3 cache ảnh hiện tại qua `render_thumbnail` (P11) với params P(amount); cache LRU 64 MB đĩa tạm theo khóa (§REQ-L01-19).

### 2.6 Pack
Giải nén vào `packs/.tmp-<uuid>/` với kiểm tra từng mục (đường dẫn chuẩn hóa, không `..`, không symlink, đếm bytes thực khi giải nén để chặn zip bomb), xác minh sha256 từng tệp với `pack.json`, xác minh `pack.sig` (ed25519 trên bytes `pack.json`), rồi rename thành `packs/<id>/`. Pack trùng id ⇒ hỏi thay thế (giữ bản cũ tới khi bản mới hoàn tất).

### 2.7 Phương án đã cân nhắc
| Vấn đề | Lựa chọn | Lý do |
|---|---|---|
| Gốc Amount | A (trạng thái trước) | FR-119/BR-003 "0 = trạng thái trước"; công thức từ neutral ghi đè chỉnh của người dùng (DEC đề xuất L-1) |
| Ngữ nghĩa overlay | vắng = không chạm | Preset một phần, tương thích preset `.xmp` (LR chỉ ghi nhóm được chọn) |
| Lưu Amount để chỉnh lại | Tái dựng từ History `old` | Không thêm section sidecar; P13 đã lưu `old` |
| Retouch trong preset | `retouch_recipe` (level) | Lớp retouch phụ thuộc mặt/ảnh; tránh preset làm retouch quá tay |
| WB nghiên cứu | tương đối theo mired | Preset dùng cho mọi ảnh; nhiệt độ tuyệt đối sai với ảnh khác ánh sáng |

## 3. Contracts
- JSON Schema: `contracts/preset.schema.json` (sinh; CI diff). Rust: `contracts/preset_types.rs`. Bảng lớp/nhóm/Amount: `contracts/amount-rules.md`. IPC: `contracts/ipc-preset.md`. WGSL: không. i18n: spec §6.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | round-trip, snapshot, Amount 0/100/200, nội suy theo loại, thiếu field, trường lạ, phân lớp lá, nhóm, skin_protect, không ngoại suy, WB tương đối, parse lỗi, pack độc, i18n tên | TC-UNIT-PRESET-001…006, TC-UNIT-PRESET-020…028 |
| Golden | preset đủ chuỗi G3/G7 (R05_preset ở Amount 50/100/150), skin_protect với LUT mạnh, preset kèm LUT | TC-GOLD-PRESET-001, TC-GOLD-PRESET-002 |
| Integration | gộp History 3 s, tái dựng A, lưu preset, thư viện, hover/thumbnail, asset LUT, pack | TC-INT-PRESET-001…007 |
| E2E | áp một phần, cảnh báo > 130 %, bàn phím/NVDA/i18n | TC-E2E-PRESET-001…003 |
| Perf | tìm kiếm, hover/thumbnail, kéo Amount | TC-PERF-PRESET-001…003 |
| Fuzz | `preset_parse`, `pack_parse` 1 h | TC-UNIT-PRESET-020, TC-UNIT-PRESET-027 |

## 5. Rollout
- Cờ `preset-pack` cho cài pack bên thứ ba (pack hệ thống luôn bật). Không đổi schema sidecar. `PRESET_SCHEMA_VERSION = 1`; tăng version ⇒ migration riêng của preset (dùng lại `migrate_params_vN` cho phần `params`).
- CHG-007 (loại Amount mới, `look.skin_protect_scope` — P02; công thức `color_stack` — P08); còn đề xuất: P02 `x-literaw.preset`, `x-literaw.group` (chưa có CHG).

## 6. Rủi ro & spike
- Spike S-L01-1 (0,5 ngày): đo chi phí tái dựng A từ History 200 entry + kiểm tra cắt History 16 MB.
- Spike S-L01-2 (0,5 ngày): hover preview ≤ 150 ms trên Tier B với chuỗi preset nặng (LUT 65³ + glow) — nếu vượt, hover dùng L4.
- Rủi ro mapping màu do node thay đổi `impl_version` ⇒ golden preset đổi; quy trình duyệt golden 04_GOLDEN §5.
