---
id: PLAN-U09
spec: SPEC-U09
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-U09

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | Đạt | Không mạng; `settings.json` không chứa đường dẫn ảnh; log che path (F06). |
| 2 Không phá hủy | Đạt | Xóa cache không chạm sidecar/preset/model; di chuyển = sao chép → xác minh → chuyển → xóa cũ. |
| 3 Hiệu năng | Đạt (cần đo) | Chunk lười; đổi GPU ≤ 5 s; xóa/di chuyển là job nền. |
| 5 i18n | Đạt | Key `common.settings.*`; tìm kiếm vi/en không dấu. |
| 6 Tooltip & hướng dẫn | Đạt | Tool-leaf 4 trường cho mọi control; anchor guide 11/12. |
| 11 A11y | Đạt | Điều hướng mục bằng phím, ghi phím có hướng dẫn SR, IME-safe. |
| 12.1 Không crash | Đạt | Trường lỗi → default; GPU lỗi → rollback; 2 lần khởi động hỏng → về auto/DX12. |
| 13 SDD | Đạt | Schema/contract trước code; command mới đã duyệt (CHG-009, CHG-0053). |

## 2. Thiết kế
### 2.1 Vị trí mã
```
crates/literaw-core/src/settings/          # (IMP-IO-006)
  types.rs        # Settings v2 (serde + schemars) — contracts/settings_types.rs; ui.rs do T-U01-05
  migrate.rs      # v1 → v2, .v1.bak
  store.rs        # load lenient từng trường, ghi nguyên tử, broadcast settings://changed{paths}
crates/literaw-gpu/src/adapters.rs         # liệt kê adapter qua wgpu, id ổn định, tier, blocklist
crates/literaw-app/src/ipc/{settings.rs,gpu.rs,storage.rs}  # đăng ký ở ipc/mod.rs
crates/literaw-app/src/gpu_switch.rs       # job gpu.switch, pending_switch
crates/literaw-app/src/storage/move_dir.rs # paths_move job: copy → verify (size + blake3 mẫu) → switch → delete
ui/src/lib/settings/                       # chunk lười
  SettingsPage.svelte  registry.ts  search.ts
  sections/{General,Hints,Performance,GpuPicker,Storage,Shortcuts}.svelte
  shortcuts/{overrides.ts,io.ts,KeyCapture.svelte}  # luật xung đột dùng lại shell/registry
```
### 2.2 Settings store
Rust là nguồn sự thật; load từng khối với `#[serde(default)]` + validate thủ công từng trường (khoảng, enum) để trường lỗi chỉ reset riêng nó. `settings_set{patch}` áp JSON merge patch, validate, ghi nguyên tử (debounce 200 ms, flush khi thoát), phát `settings://changed{paths[]}`; UI store Svelte phản ánh tại chỗ. Khối thuộc spec khác chỉ được ghi qua cùng API (không có tệp riêng). `gpu.*` và thư mục trong `paths` chỉ đọc với `settings_set` (ipc-settings.md §1). T-U09-16 nối giá trị vào các chỗ đang dùng hằng số (`compute_budget`, `CACHE_MAX_BYTES`, `HISTORY_PERSIST_DEFAULT`, `resolve_logs_dir`).
### 2.3 Đổi GPU nóng
`gpu_select{adapterId, backend}` → job `gpu.switch`: (1) flush sidecar mọi session; (2) dừng render, ngừng nhận job GPU mới (ảnh đang xuất chạy lại theo REQ-P11-21; không dùng `job://paused` vì F04 không có lý do này); (3) drop `GpuContext` cũ, tạo mới trên adapter đích (dùng lại đường khôi phục device-lost P11 T-P11-14); (4) P11 tính lại `MemoryBudget`, M02 tải lại session nếu `follow_pipeline`; (5) render lại ảnh đang mở; timeout 5 s → rollback bước 3 về adapter cũ. Ghi `gpu.pending_switch{at_unix, prev_*, failed_starts}` trước khi đổi và giữ tới khi một lần khởi động sau đó chạy đủ 60 s; 2 lần khởi động hỏng → `auto`/DX12 (REQ-U09-12). Bộ đếm nằm trong cờ nên không phụ thuộc crash ledger F06. Chi tiết: `ipc-settings.md` §3.
### 2.4 Cache & đường dẫn
`cache_stats` tổng hợp `lib_cache_info` (U02) + `ai_cache_info` (M02) + thư mục `temp`; trả ước tính từ bộ đếm trong DB ngay, quét thực ở nền rồi phát cập nhật. Giới hạn đổi → chủ cache nhận `settings://changed` và dọn LRU. `paths_move`: khóa ghi cache trong lúc chuyển (U02/M02 đọc-only), sao chép từng tệp (tmp + rename), so kích thước + blake3 10 % mẫu (`index.db` checkpoint WAL, đóng, băm toàn bộ), cập nhật `paths.*`, xóa đúng các tệp đã chép; hủy → xóa phần đích. Đích phải rỗng. Áp cho `cache`/`models`/`presets`; `logs_dir` khóa ở 1.0 (Q-F06-08).
### 2.5 Phím tắt
`shortcuts.preset ∈ {literaw, lightroom}` chọn lớp nền (`shortcuts.default.json` ⊕ `shortcuts.lightroom.json`), `shortcuts.overrides{actionId: keys[]}` là lớp trên. Dùng lại `applyOverrides`, `findConflicts`, `recordCombo` (IME-safe), `isReserved` của U01 (T-U01-CHG9-01, đã merge). `applyOverrides` báo `unknownActions` cả với hành động của module chưa mở, nên chỉ bỏ ghi đè khi `actionId` không có trong `shortcuts.default.json`; còn lại giữ và áp lại khi hành động đăng ký. Menu, tab, tooltip chuyển từ `DEFAULT_SHORTCUTS` sang bảng hiệu lực.

## 3. Contracts
- `contracts/settings.schema.json`, `settings_types.rs`, `ipc-settings.md`, `settings-sections.md`, `shortcuts.lightroom.json`.
- Thay đổi ngoài spec: 06_DATA_MODEL §7 (schema v2), 05_API_CONTRACTS §3 (command mới), U01 `applyOverrides`, M02 `ai.adapter = follow_pipeline` — qua CHG-009 (đã áp vào 06 §7, 05_API §3, U01/M02; Q-U09-01, -03, -07 đã đóng). CHG-0053 thêm khối `sidecar` (P13), `failed_starts`, `newerVersion`; 06 §7 và 05_API cập nhật ở đợt sync.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit (Rust/TS) | migration, trường lỗi, tìm kiếm, registry, sidecar chỉ đọc + không đường dẫn, overrides/preset, xung đột/phím dành riêng, nhập/xuất | TC-UNIT-SET-001…008 |
| Integration (Rust, Windows) | ghi nguyên tử + kill, liệt kê adapter, đổi GPU + History, rollback, safe mode, chất lượng/luồng, cache stats + LRU, xóa cache, di chuyển dữ liệu | TC-INT-SET-001…009 |
| Perf | đổi GPU ≤ 5 s, preview Thấp Tier C, RAM mở/đóng | TC-PERF-SET-001…003 |
| E2E (Playwright + tauri-driver) | mở/áp ngay, 150 % + pseudo-locale, GPU 2 adapter, cache, phím tắt, xung đột, NVDA/axe, offline, Unicode, DPI | TC-E2E-019, TC-E2E-SET-001…007, TC-E2E-013, TC-E2E-014, TC-E2E-016, TC-E2E-018, TC-E2E-021 |

## 5. Rollout
- S7: settings store v2 + migration (các spec khác đọc qua API mới); trang Cài đặt mục Chung/Gợi ý.
- S8: Hiệu năng & GPU (sau T-P11-14), Bộ nhớ đệm & lưu trữ, Phím tắt; registry cho M02/D0x.
- Người dùng beta với `settings.json` v1 được migrate một lần, giữ `.v1.bak` một phiên bản.

## 6. Rủi ro
- Đổi GPU nóng không ổn định trên driver cũ → rollback + safe mode; nếu tỉ lệ lỗi E2E > 0 trên ma trận GPU, giảm xuống "áp dụng khi khởi động lại" và mở CHG (FR-176 cho phép "khởi động lại pipeline").
- Trường cài đặt phân tán giữa nhiều spec → schema có cột `owner`; test hợp đồng fail khi spec thêm trường không khai.
- Di chuyển cache lớn (50 GB) lâu → cho phép "Không chuyển, bắt đầu cache mới ở vị trí mới" (xóa cũ sau xác nhận).
