---
id: VER-L04
spec: SPEC-L04
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-L04 (Context Profiles + trend pack)

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-L04-01 | REQ-L04-01, 02, 03 | TC-UNIT-CTX-001, TC-UNIT-CTX-002 | TC-UNIT-CTX-001, TC-UNIT-CTX-002 đạt (khuyến nghị 3–5 preset chờ pack) | `cargo test -p literaw-io --test context_catalog`: 8 đạt, 0 lỗi. Kiểm 15 ID, schema sinh bởi `gen-contracts`, nguồn research, snapshot R06 (mức 1/1/2, corporate ΔL* = 4), chuẩn hóa alias (`male`/`studio`/`co_phuc`), key vi/en và handoff `retouch` cho R06. Tích hợp selector chờ T-L04-03..06. |
| AC-L04-02 | REQ-L04-04, 05, 06 | TC-INT-CTX-001, TC-INT-CTX-002, TC-GOLD-CTX-001 | TC-INT-CTX-001, TC-INT-CTX-002, TC-GOLD-CTX-001 đạt ở mức phiên và renderer (baseline golden chờ duyệt; chưa có UI gọi, chờ T-L04-06) | `cargo test -p literaw-app --test context_selection` có 3 test đạt. IPC chọn ngữ cảnh giữ nguyên params, hash và History, kể cả với chỉnh sửa đang chờ autosave và khi mở lại. Kiểm mặc định U07, alias, id đã gỡ, xoá lựa chọn và lỗi lô độc lập theo ảnh. `cargo test -p literaw-app --test context_apply`: 9 đạt. Kiểm cộng/kẹp delta, WB từ as-shot (bước 50 K, D65 khi tệp thiếu WB), thứ tự tone → preset → retouch trong một entry, Undo/Redo, mở lại, patch rỗng, rollback khi lỗi và chỉnh sửa xen giữa lúc dựng. `cargo test -p literaw-testkit --test context_golden`: 3 đạt. Danh mục đóng gói chưa có preset khuyến nghị nên kèm preset trả `E_INVALID_STATE` tới khi phát hành pack; test dùng gói fixture có chữ ký. |
| AC-L04-03 | REQ-L04-07, 08, 09 | TC-INT-CTX-003, TC-GOLD-CTX-001 | TC-INT-CTX-003, TC-GOLD-CTX-001 đạt với backend da giả lập; app thật chờ nối phân tích mặt (PR #788) | `cargo test -p literaw-app --test context_apply`: `corporate` chỉ tạo `skin_smooth` 10, không tạo lớp tông/liquify, giữ lớp tay vượt trần; R06 nhận ΔL* = 4, G-07/G-11 bật; `night_neon` tắt G-06; mức 0 giữ nguyên lớp đang có. |
| AC-L04-04 | REQ-L04-10, 23 | TC-UNIT-CTX-003, TC-UNIT-CTX-004, TC-GOLD-CTX-001 | TC-UNIT-CTX-003, TC-UNIT-CTX-004, TC-GOLD-CTX-001 đạt | `cargo test -p literaw-io --test context_catalog`: kiểm kẹp/dự phòng bản ghi lỗi, bỏ id lạ/trùng, log `warn` chỉ mã trường/lý do tĩnh, phân giải id đã gỡ thành `none`, từ chối `schema_version` lạ và đọc `data_version`. `context_golden`: ảnh đã chỉnh render giống từng byte sau khi lưu, đổi ngữ cảnh và đổi dữ liệu danh mục. |
| AC-L04-05 | REQ-L04-11 | TC-INT-CTX-004 | Hoãn sau v1 | |
| AC-L04-06 | REQ-L04-12, 13, 15 | TC-E2E-CTX-001, TC-INT-CTX-005 | TC-INT-CTX-005 đạt. Huy hiệu và toast đã cài (T-L04-06); TC-E2E-CTX-001 đã viết nhưng CHƯA chạy bằng Playwright (máy thiếu libnspr4). | `cargo test -p literaw-app --test context_selection` có 3 test đạt. `preset_list` giữ lọc L01 và xếp ổn định theo metadata cục bộ. Gói fixture có chữ ký dùng id cài đặt khi trùng id, bỏ mục thiếu hoặc không đủ bảo vệ da và trả danh sách khuyến nghị rỗng khi vắng gói. UI: `ui/e2e/context/context.spec.ts` (chạy ở job shell E2E hằng đêm); tại máy kiểm thứ tự, huy hiệu, toast và axe bằng test jsdom tạm (2 đạt, không commit). |
| AC-L04-07 | REQ-L04-14 | TC-UNIT-CTX-005 | Hoãn sau v1 | |
| AC-L04-08 | REQ-L04-16, 17 | TC-UNIT-TRD-001 | TC-UNIT-TRD-001 đạt cho 40 ứng viên (đóng gói/chữ ký pack chờ T-L04-09..11) | `cargo test -p pack-build`: 3 đạt, 0 lỗi. Chuyển đổi 21 VN + 10 CN + 9 nội bộ/bảng thành 40 tệp `content/trend/presets/*.literaw-preset.json`; kiểm schema L01/P02 (`load_preset` + JSON Schema 2020-12), `wb.relative` (−3 mired), `dropped_fields`, `grading.mids`, `skin_protect` theo ngữ cảnh, `retouch_recipe` R03 opt-in, luật `corporate`/level 0 và giấy phép LUT. Chưa đóng gói pack cho tới khi qua cổng máy + BAP (T-L04-09..11). |
| AC-L04-09 | REQ-L04-18 | TC-GOLD-TRD-001 | Một phần: logic cổng đạt trên ảnh tổng hợp; chưa ứng viên nào được đo trên TRD-SET | `cargo test -p literaw-testkit --test trend_golden`: 8 đạt, 0 lỗi. Kiểm ngưỡng hue/ΔL\*/clip/NaN, `intentional_cast`, hai Amount, chênh nhóm Monk và thiếu phép đo thì `pending`, qua `DevelopExecutor` CPU với đầu ra sRGB. `testdata/trend/gate_report.json` ghi fingerprint của 40 ứng viên, tất cả `pending` vì BLK-002; 3 ứng viên có recipe và `vn_film_am_01` (halation) còn bị chặn ở renderer. Chưa có golden trên 10 ảnh chuẩn. |
| AC-L04-10 | REQ-L04-19 | TC-E2E-TRD-001 | Chờ BLK-002 và panel BAP | |
| AC-L04-11 | REQ-L04-20, 21 | TC-UNIT-CTX-006, TC-E2E-CTX-002, TC-GOLD-TRD-001 | TC-UNIT-CTX-006 đạt; TC-E2E-CTX-002 đã viết, chưa chạy; TC-GOLD-TRD-001 một phần (xem AC-L04-09) | `cargo test -p pack-build` + `pnpm i18n:check` (0 lỗi): quét từ cấm vi/en/zh cho toàn bộ 40 ứng viên và mục `context.*`/`preset.builtin.*`/`common.preset.*` (cho phép "đen trắng"), kiểm parity vi/en, label ≤ 28 và tooltip ngắn ≤ 80 ký tự, anchor `09-preset-va-ngu-canh#goi-preset`. TC-E2E-CTX-002 (+40 % độ dài, bàn phím, focus, opt-in mặc định tắt) chờ lần chạy Playwright đầu tiên; golden chờ TRD-SET (BLK-002). |
| AC-L04-12 | REQ-L04-22 | TC-E2E-CTX-003 | Chưa chạy | |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Nạp 15 profile | ≤ 10 ms | | | |
| Đổi ngữ cảnh → thứ tự preset | ≤ 100 ms p95 | | | |
| Cổng máy / preset | ≤ 5 phút CI | chưa đo (thiếu TRD-SET) | | |
| Người mới mở → xuất | ≤ 3 phút trung vị | | | |

## 3. Trend pack
| Chỉ số | Mục tiêu | Thực tế |
|---|---|---|
| Ứng viên | 40 | 40 |
| Qua cổng máy | — | 0 (40 `pending`, chờ TRD-SET) |
| Qua BAP rút gọn | ≥ 30 | |
| Đổi tên theo DEC-076/9.3 | 100 % | 100 % (40/40 sạch từ cấm) |

## 4. i18n / Tooltip / Guide / A11y
- [ ] `context.*`, `preset.builtin.*`, `common.context.*`, `common.preset.*` vi/en  - [ ] quét từ cấm  - [ ] guide `09-preset-va-ngu-canh#ngu-canh`  - [ ] bàn phím/NVDA

## 5. Hiến chương
- [ ] Điều 1, 2, 5, 6, 7, 8, 9.3, 11, 12

## 6. Vấn đề tồn đọng & ngoại lệ
- Gate S1/S2 ghi quyết định tại CHG-0099; dữ liệu, công cụ, đo thực nghiệm và kiểm chứng v1 vẫn đang chờ triển khai.
- Pack chờ bộ ảnh có đồng ý (BLK-002), renderer đủ bước, ≥ 30 kết quả pass/pass và khóa nhà phát hành L01. Cần đo golden cho hệ số warmth −6 và kiểm công bằng theo nhóm Monk.
- Câu hỏi mở (T-L04-09): 29 ứng viên có nhóm `wb`, L01 mặc định không chọn nhóm này. Giao thức chỉ bắt buộc đo thêm đường opt-in của recipe, nên cổng chưa đo khi người dùng tích WB. Imaging cần quyết định có thêm đường này không.
- Profile tùy chỉnh và gợi ý theo nội dung ảnh hoãn sau v1.

## 7. Ký duyệt
QA: ___  Trend Curator: ___  UX: ___  Tech Lead: ___  PM: ___
