---
id: VER-U08
spec: SPEC-U08
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-U08

> Skeleton — điền khi các task Done.

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-U08-01 | REQ-U08-01, -02 | TC-UNIT-BAT-001, TC-INT-BAT-001 | Đạt (lõi) | T-U08-01 và T-U08-02 đạt 7/7 với `PROPTEST_CASES=1024 cargo test -p literaw-app --test batch_groups --test batch_plan`. Kiểm tra phân nhóm, giữ nguyên byte chuẩn ngoài nhóm, patch rỗng, hoàn tác, trộn mask và bỏ riêng nhóm khi vượt 32 mask hoặc khác hướng. T-U08-05 kiểm tra lưu lựa chọn qua IPC. T-U08-06 kiểm tra nhóm mặc định, mở từ menu ngữ cảnh, nhớ lựa chọn trong phiên và báo số mặt nạ bị bỏ; xem `ui/tests/batch/library.test.ts`. |
| AC-U08-02 | REQ-U08-03, -05 | TC-INT-BAT-002, TC-UNIT-BAT-002 | Đạt (lõi) | T-U08-03 đạt 2/2 với `cargo test -p literaw-app --test batch_apply`: 8 ảnh đổi với đúng 1 entry History cùng `batchId`, 2 ảnh bị bỏ qua (`readonly`, `newer_schema`), hash ảnh gốc không đổi, lỗi ghi ở ảnh đang mở được hoàn lại, báo cáo cắt ở 100 mục. Ảnh đang mở đã xếp yêu cầu render mới; chưa đo mốc ≤ 100 ms trong cửa sổ thật. |
| AC-U08-03 | REQ-U08-04 | TC-PERF-BAT-001, TC-E2E-005 | Một phần | `cargo bench -p literaw-app --bench batch_sync` (WSL2, không phải Tier B): 5 lần × 200 sidecar, `ok=200` mỗi lần, p95 2,83 s. Còn thiếu đo trên Windows Tier B, job `batch.sync` (T-U08-05), cuộn lưới và TC-E2E-005. |
| AC-U08-04 | REQ-U08-06 | TC-INT-BAT-003 | Đạt (lõi) | `cargo test -p literaw-app --test batch_undo -- --nocapture`: 2/2 đạt. 199/200 ảnh về byte tham số chuẩn trước lô; ảnh #7 giữ chỉnh sửa mới và báo `edited_after_batch`. Ảnh đang mở cập nhật History và yêu cầu render. Ảnh không đổi giữ nguyên; ảnh bị khóa hoàn tác được khi thử lại. |
| AC-U08-05 | REQ-U08-07 | TC-INT-BAT-004 | Đạt (tích hợp) | T-U08-08 (`CHG-0109`): `cargo test -p literaw-app --test batch_retouch` đạt 3/3 qua Tauri mock, với `FaceSet` M03 giả lập nạp vào `RetouchAnalysisStore`. Chọn lớp từ mặt chính ảnh chủ, áp cho mọi mặt hợp lệ (lọc `too_small`), kẹp `skin_smooth` 60 → 20 theo ngữ cảnh `graduation` (cùng trần R06 mức 1), báo `limitedCount = 1` và `limited = [target]`, xóa `maskset_hash`, giữ nguyên `lip_color`/lớp vẽ tay/lớp dùng mask riêng ở ảnh đích, đồng bộ lặp là no-op và hoàn tác lô khôi phục nguyên bản. Kiểm tra thêm đủ 7 loại R01–R04 ngoài `blemish` theo ngữ cảnh `corporate` và báo `face_analysis_unavailable` khi ảnh chưa có kết quả phân tích mặt. |
| AC-U08-06 | REQ-U08-08 | TC-INT-BAT-005, TC-E2E-BAT-001 | Đạt tích hợp và UI mô phỏng | `cargo test -p literaw-app --test batch_liquify` đạt 4/4 qua Tauri mock với `FaceSet` giả lập. Chưa xác nhận trả `E_INVALID_ARG` kèm 4 ảnh / 4 mặt và mức 15/100, giữ nguyên sidecar. Sau xác nhận, cả 6 ảnh nhận `tone`, 4 lớp gắn đúng mặt đích, 2 ảnh còn lại báo `no_face` và `ambiguous_face` cho nhóm `liquify`. Kiểm tra trần R05/R06 khi Dán, giữ lớp cọ tay, đồng bộ lặp, hoàn tác và ảnh chủ thiếu lớp chỉnh dáng mặt hoặc có lớp trên nhiều mặt. `ui/tests/batch/liquify.test.ts` đạt 2/2 trong `pnpm test` với IPC giả lập, kiểm tra Hủy/Đồng ý, lý do bỏ qua và giao diện vi/en. Chưa chạy WebView2 với M03 thật. Ứng dụng còn phụ thuộc đường nạp kết quả M03 vào `RetouchAnalysisStore` như T-U08-08. |
| AC-U08-07 | REQ-U08-09, -10 | TC-PERF-BAT-002, TC-INT-BAT-006 | Đạt tích hợp; chờ Tier B | `cargo test -p literaw-app --test autosync -- --nocapture`: 1/1 đạt trên WSL2 với Tauri mock. Một job `batch.autosync` ghi 49 sidecar trong 525 ms từ lần sửa cuối. Kiểm debounce 300 ms, cổng ưu tiên preview, giá trị tuyệt đối theo path, reset về mặc định, giữ crop/mask, Undo/Redo và hủy lô chờ khi chỉ còn ảnh chủ. `ui/tests/batch/autosync.test.ts` kiểm công tắc, chỉ báo, phím tắt, đổi ảnh chủ và tự tắt khi đổi thư mục. |
| AC-U08-08 | REQ-U08-11 | TC-E2E-BAT-002 | Đạt phần UI (jsdom) | `ui/tests/batch/library.test.ts`: Alt+bấm và Ctrl+phím mũi tên rồi Alt+Enter đổi ảnh chủ trong 20 ảnh đã chọn, giữ đủ lựa chọn và nhãn truy cập của ô. Còn kiểm NVDA và viền trong WebView2. |
| AC-U08-09 | REQ-U08-12 | TC-UNIT-BAT-003, TC-E2E-BAT-003 | Đạt phần UI và bề mặt IPC (v1) | `ui/tests/batch/library.test.ts`: ẩn mục nhóm người, binding thiếu command nhóm người; chép/dán/đồng bộ và hoàn tác qua IPC giả lập. Còn kiểm tệp faces.db trong phiên bản chạy thật. |
| AC-U08-10 | REQ-U08-13, -14 | TC-INT-BAT-007, TC-E2E-BAT-004, TC-E2E-016 | Hoãn v1.x | CHG-0065 |
| AC-U08-11 | REQ-U08-15 | TC-INT-BAT-008 | Hoãn v1.x | CHG-0065 |
| AC-U08-12 | REQ-U08-16 | TC-INT-BAT-009, TC-PERF-BAT-003 | Hoãn v1.x | CHG-0065 |
| AC-U08-13 | REQ-U08-17 | TC-UNIT-BAT-004 | Hoãn v1.x | CHG-0065 |
| AC-U08-14 | REQ-U08-18 | TC-PERF-BAT-004, TC-INT-BAT-010 | Một phần (đạt TC-INT-BAT-010; chờ Tier B cho TC-PERF-BAT-004) | T-U08-08 (`CHG-0109`): `cargo test -p literaw-app --test batch_retouch` kiểm tra `retouchScale` ngoài `0..=1.5` trả `E_INVALID_ARG{path:"retouchScale"}`, đi qua `batch_sync` và `batch_paste` ở 0/80/100/120/150 %, không sao chép tọa độ hay `src` của `blemish` mà giữ lớp đích và báo `blemish_unsupported`, ảnh không có mặt chỉ bỏ nhóm `retouch` (`no_face`) và vẫn áp `tone`. `ui/tests/batch/retouch.test.ts` (2/2 đạt, vi/en) kiểm tra ghi nhớ nhóm `retouch`, thông báo loại trừ màu môi, thanh trượt Amount 0–150 %, truyền `retouchScale` qua `BatchControls` và hiển thị lý do `blemish_unsupported`/`face_analysis_unavailable`. Còn chờ `TC-PERF-BAT-004` trên Windows Tier B khi model M03 qua license gate và đường dò R02 cho ảnh đích được nối. |
| AC-U08-15 | REQ-U08-19, -25 | TC-UNIT-BAT-005, TC-E2E-BAT-005 | Một phần | TC-UNIT-BAT-005 đạt (T-U08-13, `cargo test -p literaw-app --test job_queue`): qua Tauri mock, 1 job xuất chạy, các job sau ở `queued` với `position` 0, 1, 2; `batch.sync` không chờ và không chiếm vị trí; đổi thứ tự, hủy job đang chờ, thử lại ảnh lỗi với `seq` cũ. Renderer tiêm vào, encoder PNG thật. Chờ UI ở T-U08-14 (TC-E2E-BAT-005). T-U08-14: `pnpm -C ui exec vitest run tests/batch/queue.test.ts` đạt: danh sách, vị trí, đổi thứ tự bằng Alt+↑/↓ và kéo, thanh trạng thái “3 · 57/600”, thông báo tiến độ ≤ 1 lần/5 s (TC-E2E-BAT-005 ở mức component với IPC giả, chưa chạy trên WebView2). |
| AC-U08-16 | REQ-U08-20, -21 | TC-INT-BAT-011, TC-E2E-005 | Một phần | TC-INT-BAT-011 đạt (T-U08-13, `cargo test -p literaw-app --test job_queue`): 200 ảnh, tạm dừng ở ảnh 57 và hủy ở ảnh 120 đều ≤ 2 s, không còn tệp tạm, tiếp tục đủ 200 tệp không trùng, ở cả RAM thấp và cao; số ảnh đã xong khớp số tệp. Chưa đo p95 ≤ 200 ms; chưa chạy với renderer Develop thật trên Windows. |
| AC-U08-17 | REQ-U08-22, -23 | TC-INT-BAT-012, TC-E2E-BAT-006 | Một phần | TC-INT-BAT-012 đạt (T-U08-13, `cargo test -p literaw-app --test job_queue`): tiến trình con thoát đột ngột giữa ảnh thứ 5/12; `queue.json` hợp lệ schema, không có tên tệp nguồn; mở lại thì job ở `paused`, không tự chạy; tiếp tục chỉ xuất ảnh còn lại theo bản chụp dù sidecar đã sửa, giữ `seq`; ảnh không còn trong thư viện → `E_NOT_FOUND`; tệp hỏng → `.corrupt-<ts>`; tệp phiên bản mới hơn giữ nguyên. Chờ hộp thoại ở T-U08-14 (TC-E2E-BAT-006). T-U08-14: TC-E2E-BAT-006 đạt ở mức component (`ui/tests/batch/queue.test.ts`, IPC giả): hộp “Còn N tác vụ chưa xong” vi/en, không tự chạy; Tiếp tục, Xem, Bỏ. Chưa thử kill tiến trình rồi mở app thật. |
| AC-U08-18 | REQ-U08-24 | TC-PERF-BAT-005, TC-E2E-005 | Chưa chạy | |
| AC-U08-19 | REQ-U08-26 | TC-E2E-BAT-007, TC-E2E-021, TC-UNIT-BAT-006, TC-E2E-BAT-008 | Đạt phần UI qua jsdom | `ui/tests/batch/library.test.ts`: vi/en, nhóm có ToolKey, axe 0 lỗi serious/critical trong hộp thoại (jsdom), Ctrl+Shift+C/V/S và Ctrl+Z. T-U08-17: `ui/tests/batch/match.test.ts` kiểm tra ToolKey và axe (0 lỗi serious/critical, không đo tương phản) cho hộp thoại khớp ở cả vi/en. ESLint phạm vi task và `pnpm i18n:check` không có lỗi. Còn NVDA, tương phản trong WebView2 và luồng hàng đợi của T-U08-14. T-U08-14: hàng đợi và hộp khôi phục thao tác được bằng bàn phím, axe 0 vi phạm nghiêm trọng trong jsdom (không gồm tương phản màu); chưa thử NVDA. |
| AC-U08-20 | REQ-U08-27 | TC-INT-BAT-013, TC-E2E-018 | Một phần | T-U08-05: `cargo test -p literaw-app --test batch_ipc` đạt 1/1. Chép, dán, đồng bộ và hoàn tác qua Tauri mock; 0 khớp đường dẫn/tên ảnh Unicode trong log và sự kiện, 0 mã ảnh trong log. T-U08-17: `cargo test -p literaw-app` chạy `batch_match_ipc` đạt 1/1 qua Tauri mock với DNG tổng hợp. 0 khớp đường dẫn/tên ảnh Unicode trong log và sự kiện, 0 mã ảnh trong log khi khớp và hoàn tác. Gói chẩn đoán và TC-E2E-018 còn chờ. |
| AC-U08-21 | REQ-U08-28, -29, -31 | TC-UNIT-BAT-007, TC-INT-BAT-014 | Đạt trên dữ liệu tổng hợp | `cargo test -p literaw-app --test batch_match -- --nocapture` đạt 4/4. Kiểm đơn điệu EV, cắt hai đuôi và trọng số tâm. 20 biến thể RAW tổng hợp cho sai lệch cực đại Δmean L* = 0,0478 và ΔE00 = 0,3992. EV/temp/tint giống từng bit với 1 hoặc 8 luồng xử lý ảnh. BATCH-MATCH-20 và đối chiếu máy có/không GPU còn mở. |
| AC-U08-22 | REQ-U08-30, -31 | TC-INT-BAT-015, TC-PERF-BAT-006, TC-E2E-BAT-008 | Một phần | TC-INT-BAT-015 kiểm tra ba lý do bỏ qua, sidecar giữ nguyên byte, tham chiếu cháy/đơn sắc bị từ chối, đúng một entry History cùng batchId cho ảnh đã áp và hoàn tác về tham số ban đầu. T-U08-17: `batch_match_ipc` qua Tauri mock xác nhận ảnh tham chiếu cháy trả E_INVALID_ARG trước khi ghi, đích cháy bị bỏ qua, đích tối được khớp và hoàn tác. TC-E2E-BAT-008 trong `match.test.ts` đạt luồng vi/en với IPC giả lập (đổi ảnh tham chiếu, chọn phơi sáng/WB, xem ảnh bỏ qua, hoàn tác). TC-PERF-BAT-006 đạt 7,772 s với 4 luồng ảnh trên WSL2 (dữ liệu tổng hợp). E2E trong ứng dụng thật và đo trên Windows Tier B còn mở. |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-BAT-001…007, TC-INT-BAT-001…015, TC-PERF-BAT-001…006, TC-E2E-BAT-001…008; cập nhật TC-E2E-005 (thêm bước tạm dừng/tiếp tục và hoàn tác lô).

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Đồng bộ 200 sidecar | < 3 s | 2,73–2,83 s (p95 2,83 s, 5 lần) | WSL2 (chưa đo Tier B SSD) | Chưa kết luận: sát ngưỡng, cần đo Tier B |
| Hoàn tác lô 200 | < 3 s | 93 ms (1 lần, 200 sidecar thử nghiệm) | WSL2 | Chưa đo trên Windows Tier B SSD |
| Tự đồng bộ — p95 ảnh chủ | ≤ 33 ms, tăng ≤ 2 ms | Chưa có trace input→present | Windows Tier B / WebView2 | Chờ máy đo và luồng preview thực của T-P11-15. `python3 tools/bench/batch/autosync.test.py` đạt với trace tổng hợp, xác nhận phép tính p95 và hai ngưỡng. |
| Nhóm theo người 300 ảnh (v1.x) | ≤ 3 phút (B), ≤ 12 phút (CPU) | | | |
| BCubed F1 / chênh Monk (v1.x) | ≥ 0,90 / ≤ 0,05 | | | |
| Retouch 100 ảnh → xuất | ≤ 15 phút | | Tier B | |
| Xuất 100 × 24MP + RAM | ≤ 6 phút; ≤ 2,5 GB | | Tier B | |
| Khớp phơi sáng/WB — chênh mean L\* | ≤ 2 (FR-136) | Tối đa 0,0478 | 20 RAW tổng hợp trên WSL2 | Đạt trên bộ tổng hợp. Chờ BATCH-MATCH-20. |
| Khớp phơi sáng/WB 200 ảnh | ≤ 20 s | 7,772 s (4 luồng ảnh); 25,625 s (1 luồng ảnh) | DNG tổng hợp 24MP không nén, một tệp đọc 200 lần, WSL2 32 luồng CPU | Đạt trên WSL2 khi chạy 4 luồng ảnh; 1 luồng vượt ngân sách, nên job T-U08-17 phải chạy song song theo ảnh. Chờ BATCH-200 trên Tier B SSD. |
| Tạm dừng / hủy | ≤ 2 s / p95 ≤ 200 ms | | Tier B | |

## 3. Riêng tư dữ liệu khuôn mặt
- [ ] v1: `faces.db` không được tạo, không command `face_*` nào được đăng ký

Từ v1.x:
- [ ] Đồng ý trước khi tính  - [ ] `faces.db` mã hóa DPAPI  - [ ] 0 vector/ảnh cắt trong sidecar, tệp xuất, log, gói chẩn đoán  - [ ] Xóa ≤ 2 s  - [ ] 0 kết nối mạng  - [ ] Legal ký (Q-14)

## 4. i18n / A11y
- [ ] vi/en đủ  - [ ] NVDA chép/dán/hàng đợi  - [ ] bàn phím thay kéo-thả  - [ ] axe 0 nghiêm trọng

## 5. Hiến chương
- [ ] Điều 1, 2, 3, 5, 6, 7.1, 7.4, 8.3, 11, 12.1

## 6. Vấn đề tồn đọng & ngoại lệ
- Câu hỏi mở đã đóng ở CHG-0065. Nhóm theo người (FR-137) phát hành ở trạng thái cờ tắt, hoãn v1.x.
- T-U08-16 còn thiếu bộ BATCH-MATCH-20/BATCH-200 trong worktree. Harness nhận danh sách tệp qua `LITERAW_BATCH_MATCH_20` hoặc `LITERAW_BATCH_200`. Chưa chạy trên Windows Tier B.
- T-U08-13: ghi `queue.json` sau mỗi ảnh: 799 ảnh, mỗi ảnh một bản chụp riêng (tệp 220 KB), hết 0,84 s cho cả job gồm cả encode PNG 4×4, tức ≤ 1,1 ms/ảnh (WSL2, ext4, chạy `save_cost_of_800_images` với `--ignored`); chưa đo trên Windows. Mất điện hoặc kill đúng giữa lúc đổi tên tệp xuất và lúc ghi `queue.json` thì ảnh đó được xuất lại khi tiếp tục.
- T-U08-13: `queue.json` hỏng hoặc thuộc phiên bản mới hơn hiện chỉ được ghi log; plan §5 yêu cầu báo người dùng nhưng contract IPC chưa có trường nào cho việc này. T-U08-14 (chỉ UI) không giải quyết được: cần CHG thêm trường vào hợp đồng IPC.
- T-U08-14: JS khởi động đo theo cách của TC-PERF-SHELL-004 là 253 332 byte gzip (trần 250 000); trước task đã là 250 051. Phần tăng khoảng 3,3 KB chủ yếu là chuỗi vi/en nằm trong entry.
- T-U08-13: job tạm dừng vẫn giữ lượt nên job sau tiếp tục chờ; job xuất 1 ảnh cũng xếp hàng nhưng không được lưu qua crash (schema chỉ nhận `export.batch`). Đổi thư mục khi đĩa đầy không được lưu: sau crash job dùng lại thư mục ban đầu.
- Chưa đo: đồng bộ 200 sidecar qua đường U08 trên Tier B (T-U08-03). T-U08-07 còn cần trace 10 giây kéo Exposure trên 50 ảnh, lần lượt tắt và bật Tự đồng bộ; chấm bằng `python3 tools/bench/batch/autosync.py off.csv on.csv` sau khi T-P11-15 nối preview thực.
- T-U08-08 (`CHG-0109`): `main.rs` nối `BatchState` với `RetouchAnalysisStore` dùng chung cho preview và xuất ảnh. Chưa có mã sản phẩm nào ghi kết quả phân tích vào kho này (chỉ test ghi) và hai model M03 vẫn ở `ship: false`, nên trong ứng dụng thật nhóm `retouch` hiện luôn báo `face_analysis_unavailable`; các nhóm khác vẫn áp. Đường dò điểm mụn tự động R02 cho ảnh đích chưa được nối ở tầng app nên lớp `blemish` ở ảnh đích được giữ nguyên, không bao giờ sao chép tọa độ từ ảnh chủ, và kết quả lô báo `blemish_unsupported`.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  UX Lead: ___  AI/Retouch: ___  Legal (dữ liệu khuôn mặt, v1.x): ___
