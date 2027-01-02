---
id: VER-R06
spec: SPEC-R06
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-R06 (Engine rào chắn thẩm mỹ + mặc định ngữ cảnh)

> Gate S1/S2 duyệt đặc tả qua CHG-0073. Bảng dưới ghi kế hoạch kiểm chứng triển khai; kết quả và chữ ký sẽ ghi sau khi chạy.

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-R06-01 | REQ-R06-01, REQ-R06-02 | TC-UNIT-GRD-001 | Đạt ở mức engine thuần (T-R06-04); chưa có mã sản phẩm gọi | `crates/literaw-retouch/tests/guard_engine.rs` (`cargo test -p literaw-retouch --test guard_engine`) |
| AC-R06-02 | REQ-R06-03, REQ-R06-04 | TC-UNIT-GRD-002 | Đạt ở mức hàm thuần (T-R06-02); chưa có mã sản phẩm gọi | `crates/literaw-retouch/tests/guard_rules_face.rs` (`cargo test -p literaw-retouch --test guard_rules_face`) |
| AC-R06-03 | REQ-R06-05, REQ-R06-06 | TC-UNIT-GRD-003 | Đạt ở mức hàm thuần (T-R06-02); chưa có mã sản phẩm gọi | `crates/literaw-retouch/tests/guard_rules_face.rs` (`cargo test -p literaw-retouch --test guard_rules_face`) |
| AC-R06-04 | REQ-R06-07, REQ-R06-08 | TC-UNIT-GRD-004 | Đạt ở mức hàm thuần (T-R06-02); chưa có mã sản phẩm gọi | `crates/literaw-retouch/tests/guard_rules_face.rs` (`cargo test -p literaw-retouch --test guard_rules_face`) |
| AC-R06-05 | REQ-R06-09, REQ-R06-10, REQ-R06-11, REQ-R06-13 | TC-UNIT-GRD-005 | Đạt ở mức hàm thuần (T-R06-03); chưa có mã sản phẩm gọi | `crates/literaw-retouch/tests/guard_rules_image.rs` (`cargo test -p literaw-retouch --test guard_rules_image`) |
| AC-R06-06 | REQ-R06-12 | TC-INT-GRD-001 | Đạt (T-R06-07): G-10 đếm ảnh graduation kết thúc ở level ≥ 2, phát một lần mỗi lô sync | `crates/literaw-app/tests/guard_ipc.rs` (`cargo test -p literaw-app --test guard_ipc`) |
| AC-R06-07 | REQ-R06-14 | TC-UNIT-GRD-006 | Đạt ở mức hàm thuần (T-R06-03); chưa có mã sản phẩm gọi | `crates/literaw-retouch/tests/guard_rules_image.rs` (`cargo test -p literaw-retouch --test guard_rules_image`) |
| AC-R06-08 | REQ-R06-15, REQ-R06-17 | TC-INT-GRD-002, TC-E2E-GRD-001 | TC-INT-GRD-002 đạt (T-R06-06); E2E còn T-R06-08; chưa có mã sản phẩm gọi | `crates/literaw-app/tests/guard_history.rs`, `crates/literaw-retouch/tests/guard_actions.rs` (`cargo test -p literaw-app --test guard_history`; `cargo test -p literaw-retouch --test guard_actions`) |
| AC-R06-09 | REQ-R06-16, REQ-R06-26 | TC-E2E-GRD-002, TC-UNIT-GRD-007 | TC-UNIT-GRD-007 đạt (T-R06-09); E2E còn T-R06-08 | `pnpm i18n:check` (0 lỗi, 178 cảnh báo có sẵn); `pnpm guide:lint` (0 lỗi) |
| AC-R06-10 | REQ-R06-18, REQ-R06-24 | TC-E2E-GRD-003, TC-PERF-GRD-001 | Một phần (T-R06-04: trễ + bench `evaluate` 16 mặt và `skin_line_dev_deg` đạt trên WSL; E2E toast/drag và đo Tier B thuộc T-R06-08/T-R06-10) | `crates/literaw-retouch/tests/guard_engine.rs`, `crates/literaw-retouch/benches/guard.rs` (`cargo test --release -p literaw-retouch --bench guard -- --ignored --nocapture`) |
| AC-R06-11 | REQ-R06-19 | TC-INT-GRD-003 | TC-INT-GRD-003 đạt (T-R06-06); chưa có mã sản phẩm gọi | `crates/literaw-app/tests/guard_history.rs`, `crates/literaw-retouch/tests/guard_actions.rs` (`cargo test -p literaw-app --test guard_history`; `cargo test -p literaw-retouch --test guard_actions`) |
| AC-R06-12 | REQ-R06-20 | TC-INT-GRD-004, TC-E2E-GRD-004 | TC-INT-GRD-004 đạt ở lõi (T-R06-05); chưa có mã sản phẩm gọi. Preset sau Amount, sync đã xác nhận trên fixture graduation, báo cáo từng tham số và manual đều đã kiểm. Nối producer/IPC thuộc T-U08-08 và T-R06-07, luồng “Áp đủ mức” thuộc TC-E2E-GRD-004. | `crates/literaw-retouch/tests/guard_limit.rs` (`cargo test -p literaw-retouch --test guard_limit`, 7 test đạt) |
| AC-R06-13 | REQ-R06-21, REQ-R06-22 | TC-UNIT-GRD-008, TC-UNIT-GRD-009 | Đạt ở mức hàm thuần (T-R06-01); thông báo `info` một lần và G-07/G-11 thật chưa kiểm; chưa có mã sản phẩm gọi | `crates/literaw-retouch/tests/guard_context.rs` (5 test, `cargo test -p literaw-retouch --test guard_context`) |
| AC-R06-14 | REQ-R06-23 | TC-UNIT-GRD-010 | Đạt ở mức engine thuần (T-R06-04); `ret_get_metrics` đã nối `plastic`/`level` (T-R06-07) | `crates/literaw-retouch/tests/guard_engine.rs` (`cargo test -p literaw-retouch --test guard_engine`) |
| AC-R06-15 | REQ-R06-25 | TC-GOLD-GRD-001 | Chưa chạy | |
| AC-R06-16 | REQ-R06-27 | TC-INT-GRD-005 | Đạt (T-R06-07): thiếu phiên, version/báo cáo hết hiệu lực, log sạch; chưa kiểm trên app thật | `crates/literaw-app/tests/guard_ipc.rs` (`cargo test -p literaw-app --test guard_ipc`) |
| AC-R06-17 | REQ-R06-28 | TC-GOLD-GRD-002 | Chưa chạy | |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| `evaluate` 16 mặt | ≤ 1 ms Tier B | p50 0,031 ms / p95 0,055 ms (500 mẫu release) | WSL local (chưa đo Tier B) | Đạt sơ bộ |
| Thả control → cảnh báo | ≤ 300 ms | | | |
| Ảnh hưởng frame preview (p95) | ≤ 0,5 ms | | | |
| `skin_line_dev_deg`/mặt | ≤ 0,5 ms | p50 0,061 ms / p95 0,103 ms (512×341, 200 mẫu release) | WSL local (chưa đo Tier B) | Đạt sơ bộ |
| RAM | ≤ 2 MB | | | |
| Bias tỉ lệ G-01/02/05/12 | ≤ 5 điểm % (mục tiêu 3) | | | |
| Tỉ lệ G-06 ảnh gốc | ≤ 5 %, chênh ≤ 5 điểm % | | | |
| BAP mặc định ngữ cảnh không vàng/đỏ | ≥ 95 % | | | |

## 3. Golden/Ảnh
- Bộ eval Monk (≥ 30 mặt/nhóm): ___
- Báo cáo BAP 6 ngữ cảnh: ___
- Spike G-06 vectorscope: ___

## 4. i18n / Tooltip / Guide / A11y
- [x] vi/en đủ tool-leaf `retouch.guard.*` và message `common.warning.guard_*`  - [x] tooltip ≤ 80 ký tự  - [x] guide `09-preset-va-ngu-canh#canh-bao-lam-dep`  - [ ] aria-live, bàn phím (T-R06-08), không chỉ màu

## 5. Hiến chương
- [ ] Điều 1, 2, 3, 4, 5, 6, 7.1, 7.2, 7.3, 7.4, 9, 10, 11, 12 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- T-R06-01: `resolve()` trả `invalid_fields`; phiên hiển thị `common.guard.info_context_invalid` một lần là việc của task nối phiên/UI.
- Câu hỏi mở (T-R06-01): `context-defaults.md` §1 chỉ nêu khóa `G10.min_images` và không nêu miền của `guard_overrides`. Mã đang chọn `G01.smoothing_pct` 0–70, `G03.eye_pct` 0,5–10, `G05.max_delta_l` 2–12, `G06.dev_deg` 1–180, `G10.min_images` 1–10000, `G11.grain_amount` 0–100; T-R06-02 đã đọc bốn khóa G01, G03, G05, G06 (thay thẳng ngưỡng vàng); danh mục hiện chưa dùng khóa nào. Cần chốt bằng CHG trước khi L04 thêm ghi đè.
- T-R06-02: `face_rules` chỉ có điều kiện bật; trễ thuộc T-R06-04. `skin_line_dev_deg` nhận ảnh preview đã giảm về cạnh dài 512 và chưa đo thời gian. Hợp đồng không nêu số đo nào được báo khi cả hai vế của G-01 hoặc G-05 cùng đúng: mã chọn TRS và ΔL*.
- T-R06-03: `image_rules` (G-07..G-11) và `feature_identity_rules` (G-12..G-13) chỉ có điều kiện bật; trễ và lọc `seen_g09` theo phiên thuộc T-R06-04; luồng batch U08 cho G-10 (TC-INT-GRD-001) thuộc T-R06-07. G-10 chỉ mang hành động `why` (sự kiện lô, không dismiss trong phiên).
- T-R06-04: `DefaultGuardrailEngine` (`evaluate`, trễ toàn bộ luật, lọc dismiss, `meter`/`plastic_score`/`effective_level`) đạt unit test, proptest hoán vị và bench release cục bộ; chưa nối vào `EditSession`/IPC (T-R06-06/07) hay UI giữ cảnh báo khi kéo (T-R06-08). Quyết định biên: `seen_g09` được đặt `true` ngay khi G-09 bật và vẫn giữ G-09 khi đang liên tục nằm trong `state.active` (tránh mất cảnh báo giữa lúc kéo), sau khi tắt sẽ không bật lại trong cùng phiên; thanh Da kẹp tỷ số khi `TRS = 0` về hằng hữu hạn `100.0` (vùng quá tay) và thanh Màu dùng `mean_dlab[0]` (Lab D50) đồng bộ với G-05.
- T-R06-05: `limit()` cho các nguồn `auto`/`preset`/`sync`/`natural`/`manual` kèm `LimitReport` và re-export `literaw_core::guard` đạt kiểm thử lõi (TC-INT-GRD-004); chưa có mã sản phẩm gọi (nối vào U08 ở T-U08-08 và producer/IPC ở T-R06-07). Chuỗi i18n `common.guard.limit.reason_*` thuộc T-R06-09.
- T-R06-06: xem trước, áp một bước History và bỏ qua trong phiên đã có trong EditSession, nhưng chưa có mã sản phẩm gọi; số đo render (`update_guard`, đo thử ứng viên) và IPC nối ở T-R06-07.
- T-R06-07: `guard_*`, `dev://guard-*` và G-10 đã nối. Preset chưa áp `retouch_recipe` trong app (bị skip ở `preset/plan.rs`) nên chưa có gì để giới hạn ở đường đó. G-06 chưa có `skin_line_dev_deg` từ backend. Chưa kiểm trên cửa sổ app thật; app thật chưa cài `SkinBackend` sản phẩm nên chưa có số đo mặt.
- Q1–Q11 đã chốt. T-R06-10 đo Tier B, kiểm tỉ lệ G-06 trên ảnh gốc cân trắng đúng, chênh Monk và BAP mặc định. Không đủ ảnh có release (BLK-002) hoặc chưa đạt ngưỡng thì chưa qua gate phát hành.
- T-R06-09 thêm anchor `09-preset-va-ngu-canh#canh-bao-lam-dep` trong cả hai chương vi/en. T-R06-07 kiểm nối producer R01–R05, R05 dùng đơn vị `disp_max_pct` theo DEC-080.
- Bỏ qua bền vững chờ CHG P13 sau v1. Xem danh sách hoãn ở spec §2.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
