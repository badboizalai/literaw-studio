---
id: CHG-003
title: Chuyển highlight reconstruction từ N07 sang cuối node demosaic N04 (giai đoạn H)
spec: SPEC-P02
status: Merged            # Draft|Review|Approved|Merged|Rejected
owner: Tech Lead (A/R) · Imaging Lead (C) · Color Scientist (C)
---
# CHG-003 — Highlight reconstruction ở cuối N04

> Nguồn quyết định: DEC-036 (đặt cuối node demosaic N04 vì cần dữ liệu CFA/clip trước khi trộn kênh). Spec đích: SPEC-P02 v0.1 → v0.2. Đồng bộ với SPEC-P03 (Q-P03-05, giai đoạn H, `DemosaicNode`) và SPEC-P05 (REQ-P05-09: thuật toán `HighlightStage`).

## Vì sao
- SPEC-P02 (`path-to-node.md` §1) ánh xạ `/exposure/hl_reconstruct` → **N07** ("Exposure & HL reconstruct", không gian working, sau N05 WB + N06 camera→working, cache none). Nhưng tái tạo highlight đúng cần **không gian camera**, **cân bằng as-shot** và **mặt nạ clip theo kênh** (kênh A của đầu ra N04 — P03 REQ-P03-02) *trước* khi trộn kênh qua ma trận màu; sau N06 thông tin "kênh nào cháy" đã bị trộn lẫn (hồng/ám màu ở vùng cháy).
- DEC-036 chọn N04. SPEC-P03 (Q-P03-05, `demosaic_types.rs` dòng 86) và SPEC-P05 (REQ-P05-09, in "giai đoạn H cuối N04 qua trait `HighlightStage`") đã giả định điều này và chỉ chờ sửa P02.
- Hệ quả cache: hl_reconstruct là tham số 3 giá trị (`off|clip|opposed`) ít thay đổi; đặt trong node `high` N04 (★★ cache, pyramid dựng sau N04) → kéo exposure không tính lại, nhưng đổi `hl_reconstruct` tính lại N04 (đắt) — cần chốt đánh đổi.

## Ảnh hưởng (FR/NFR/US/TC/contracts/code bị tác động)
- **Spec P02:** `spec.md` §3 (REQ-P02-09, -10, -11, -12, -22), §4 (AC-P02-08, -19), §9 (thêm Q-P02-13); `contracts/path-to-node.md` §1 (hàng N04, N07), §2 (dirty), mục i18n; `contracts/params.schema.json` (`/exposure/hl_reconstruct` → `x-literaw.node: "N04"`); `contracts/graph_types.rs` (sections N04/N07).
- **Spec P03:** `demosaic_types.rs` (key ext), plan §6 (cache key), Q-P03-05 → đóng; REQ-P03-02/-12 (kênh A, ROI halo — halo N04 tính thêm giai đoạn H). **Spec P05:** REQ-P05-09 (tham chiếu), N08 không đổi.
- **FR/NFR:** FR "highlight recovery" (`edit.basic.highlight_recovery`), NFR-004 (kéo exposure không chạm N04), NFR-016/-018 (cache N04), preview vs export ΔE00 p95 ≤ 1,0.
- **Contracts khác:** `params.schema.json` vị trí lá không đổi (`/exposure/hl_reconstruct`), nên **sidecar/preset không đổi** → không bump schema, không migration.
- **TC:** TC-UNIT-PIPE-001/-002 (dirty), TC-INT-PIPE-013 (đếm span), mới: TC-UNIT-PIPE-022 (đổi `hl_reconstruct` → dirty N04 chứ không N07), TC-INT-PIPE-021 (đổi `exposure.ev` → N04 hit); P03/P05 golden ảnh cháy.
- **Code:** `literaw-core::graph::registry` (sections N04/N07, `impl_version`), `literaw-gpu` demosaic (hook H), P05 `HighlightStage`.

## Delta yêu cầu
### ADDED
- REQ-P02-33 (đề xuất) (Ubiquitous): Giai đoạn **H (highlight reconstruction)** SHALL thuộc node **N04**, chạy **sau** thuật toán demosaic và **trước** khi N04 phát output `RGBA16Float` camera-native linear; nó SHALL dùng mặt nạ clip theo kênh (kênh A của N04) và hệ số cân bằng as-shot; thuật toán thuộc SPEC-P05 qua trait `HighlightStage` (P03 gọi), P02 chỉ định nghĩa vị trí, section tham số, và key.
- REQ-P02-34 (đề xuất) (Ubiquitous): N04 SHALL đọc thêm section con `exposure.hl_reconstruct` (một trường), nên `sections(N04)` = `["demosaic", "exposure.hl_reconstruct"]`; **N07** SHALL đọc `exposure.*` **trừ** `hl_reconstruct` (`sections(N07)` = `["exposure"]` với `hl_reconstruct` loại khỏi hash). `params_hash(sections)` của hai node SHALL tính trên tập trường tương ứng (hỗ trợ section con theo path).
- REQ-P02-35 (đề xuất) (Ubiquitous): Cache key N04 SHALL = blake3(`node_id` ‖ `impl_version` ‖ `params_hash(demosaic)` ‖ `hl_mode` (u8: off=0, clip=1, opposed=2) ‖ `HighlightStage.impl_version` ‖ key input ‖ `roi` ‖ `level` ‖ `quality` ‖ `ctx`) — `hl_mode` và `HighlightStage.impl_version` SHALL là một phần "key ext" mà P03 nối vào (`demosaic_types.rs`). Khi `hl_mode = off`, `HighlightStage.impl_version` SHALL **không** vào key (đổi thuật toán `opposed` không làm miss cache khi đang `off`).
- REQ-P02-36 (đề xuất) (Event): WHEN `exposure.hl_reconstruct` đổi, hệ thống SHALL đánh dấu bẩn **N04** (và mọi node hạ nguồn N05…N18), SHALL **không** coi N07 là nguồn bẩn riêng; pyramid dựng sau N04 SHALL được dựng lại. WHEN chỉ `exposure.ev` (hoặc trường khác của `exposure.*`) đổi, N04 SHALL trúng cache (không chạy lại giai đoạn H).
- REQ-P02-37 (đề xuất) (Optional): WHERE chế độ `interactive` và `hl_reconstruct = opposed`, scheduler SHALL được phép dùng bản H "nhanh" ở level thấp (do P05 định nghĩa) với khoá `quality` trong key (REQ-P02-12 đã có `quality`); bản `settled` SHALL dùng bản đầy đủ.

### MODIFIED
- REQ-P02-09 / bảng N-node: trước → `N07 Exposure & HL reconstruct | exposure.* | none | halo 4 | P05` và `N04 Demosaic | demosaic.* (+quality) | high | 16–24 | P03` → sau → `N04 Demosaic + stage H | demosaic.*, exposure.hl_reconstruct (+quality) | high | halo 16–24 (+ halo giai đoạn H theo P05, mặc định 0 với off/clip, ≤ 8 với opposed) | P03/P05`; `N07 Exposure | exposure.* (trừ hl_reconstruct) | none | 0 | P05`. Tên N07 đổi thành "Exposure".
- REQ-P02-10 (`PathToNodeMap`): trước → `/exposure/hl_reconstruct` → N07 → sau → `/exposure/hl_reconstruct` → **N04**; mọi path khác của `exposure.*` → N07. Test "mọi path lá ánh xạ đúng 1 node" SHALL giữ hiệu lực (path vẫn ánh xạ 1 node; chỉ node khác).
- REQ-P02-11 (đề xuất) (dirty): trước → đổi `exposure.hl_reconstruct` → dirty N07 trở xuống → sau → dirty N04 trở xuống (REQ-P02-36).
- REQ-P02-12 (đề xuất) (key): trước → `params_hash(sections của node)` → sau → hỗ trợ section con (REQ-P02-34) và key ext của N04 (REQ-P02-35).
- REQ-P02-22: trước → "trường chỉ-RAW (`exposure.hl_reconstruct`, …) SHALL dùng default RGB và N00–N04 được thay bằng node nạp RGB" → sau → thêm: "khi nguồn là RGB, giai đoạn H không tồn tại (N04 bị thay); `exposure.hl_reconstruct` SHALL bị ẩn khỏi catalog (`dev_param_catalog`) và bỏ qua khi validate patch (giữ default RGB = `off`)".
- AC-P02-08: trước → "đổi `tone.shadows` → N00–N07 hit; đổi `geometry.crop` → không tính lại N04" → sau → thêm: "đổi `exposure.ev` → N00–N06 và N04 hit (span `node{id:"N04"}` cache=hit), chỉ N07 trở xuống chạy; đổi `exposure.hl_reconstruct` → N04 miss rồi mọi node hạ nguồn".
- `contracts/path-to-node.md` §1, ghi chú cache N04: trước → "★★ pyramid dựng sau N04" → sau → "★★ pyramid dựng sau N04 **đã gồm giai đoạn H**" (ảnh hưởng chia trách nhiệm P11: pyramid L1–L4 lấy sau H).

### REMOVED
- Vai trò "HL reconstruct" khỏi tên/phạm vi N07 (REQ-P02 bảng node, `path-to-node.md` §1): lý do — DEC-036, cần dữ liệu CFA/clip trước khi trộn kênh; không xoá tham số (`exposure.hl_reconstruct` giữ nguyên path/giá trị nên sidecar/preset tương thích).

## Rủi ro & phương án lui
- **Đổi `hl_reconstruct` tốn N04 (đắt):** `off|clip|opposed` đổi hiếm; chấp nhận. Giảm: giai đoạn H chạy tile sau demosaic trong cùng pass (P03), cache N04 giữ cả bản trước H nếu ngân sách cho phép (tối ưu tùy chọn, không bắt buộc).
- **Pyramid/preview lệch export:** bảo đảm cả preview (level) và export (tile) cùng chạy H trong N04; golden preview vs export ΔE00 p95 ≤ 1,0 (P03/P05).
- **Halo N04 tăng khi `opposed`:** cập nhật bảng halo (`halo_px_at_l0` nhận params) và test seam tile (P03 REQ-P03-12).
- **Cache cũ không hợp lệ sau merge:** bump `impl_version` N04 và N07 trong registry → cache miss có chủ đích (không cần migration sidecar vì path không đổi).
- **Lui:** nếu H ở N04 gây vấn đề hiệu năng/độ phức tạp, quay lại N07 nhưng khi đó phải truyền mặt nạ clip + ma trận ngược camera→working để làm H "gần đúng" (chất lượng thấp, tránh ám hồng kém) — không khuyến nghị, trái DEC-036.

## Tasks (liên kết tasks.md)
- T-P02-CHG3-01 — Sửa `path-to-node.md` (hàng N04/N07, dirty, ghi chú pyramid) + `params.schema.json` (`x-literaw.node` của `/exposure/hl_reconstruct`) + `graph_types.rs` (sections con, `impl_version` N04/N07). Sonnet, medium.
- T-P02-CHG3-02 — Hỗ trợ `params_hash` theo section con + test TC-UNIT-PIPE-022, TC-INT-PIPE-021 (mở rộng TC-UNIT-PIPE-001/-002/-009).
- T-P03-xx — Hook giai đoạn H trong `DemosaicNode` và key ext (liên kết P03 plan §6, đóng Q-P03-05); T-P05-xx — `HighlightStage` (REQ-P05-09).
- Sau merge: SPEC-P02 → v0.2 (cùng CHG-001); chuyển CHG sang `changes/archive/`.

## Duyệt
PM: ___  Tech Lead: ___
