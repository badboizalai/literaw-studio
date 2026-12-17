---
id: SPEC-U07
title: Onboarding — thiết lập lần đầu (ngôn ngữ, thể loại chụp, kiểm tra GPU, chế độ), tour ảnh mẫu và coach mark
status: Draft
version: 0.1
owner: Frontend/UX Engineer (A, R) · UX Lead (R — luồng, nội dung) · Tech Lead (C — GPU self-test) · Trend Curator (C — ánh xạ thể loại) · QA (C)
refs:
  fr: [FR-128, FR-157, FR-172, FR-173, FR-174, FR-175, FR-176, FR-156]
  us: [US-098, US-099, US-019, US-089, US-100]
  nfr: [NFR-009, NFR-023, NFR-046, NFR-047, NFR-051, NFR-052, NFR-055, NFR-058]
  adr: [ADR-003]
---
# SPEC-U07 — Onboarding: thiết lập lần đầu, tour ảnh mẫu, coach mark

> Nguồn: `docs/05-ux/05_ONBOARDING.md` (§1 luồng 5 bước, §2 tour 6 bước, §3 CM-01…07, §4 trạng thái rỗng, §5 KPI, §6 trường hợp biên), `01_UX_PRINCIPLES_IA.md` (tiết lộ dần), `docs/06-research/context_profiles.json` (15 hồ sơ ngữ cảnh). Hiến chương Điều 1, 5, 6, 11, 12.1. Nền tảng: SPEC-U01 (shell, `UiLevel`, `settings.ui`, menu `common.menu.help.tour`, `ShortcutRegistry`), SPEC-F05 (`setLocale`, tooltip), SPEC-U06 (mở guide), SPEC-U05 (tooltip tầng 2 trong tour), SPEC-U02 (thư viện, trạng thái rỗng). Quyết định áp dụng: DEC-007, DEC-010, DEC-011, DEC-028, DEC-030.

## 1. Bối cảnh & mục tiêu
Persona người mới (Lan, social creator) bỏ app nếu 3 phút đầu không ra được ảnh đẹp (NFR-055). Onboarding phải: (1) **thiết lập lần đầu ≤ 60 giây** với tối đa 4 quyết định, mỗi bước có mặc định hợp lý và **bỏ qua được**; (2) cá nhân hóa nhẹ (ngôn ngữ, thể loại chụp → ngữ cảnh/preset gợi ý, chế độ UI theo trình độ); (3) cho biết sớm máy có GPU phù hợp không (NFR-023) mà không làm chậm; (4) tour tùy chọn trên ảnh RAW mẫu đi kèm, người dùng tự làm từng thao tác thật, ≤ 3 phút; (5) mở lại được bất cứ lúc nào; (6) hoàn toàn offline, không thu thập dữ liệu.

## 2. Phạm vi
- Trong phạm vi:
  - Phát hiện lần chạy đầu và trình hướng dẫn thiết lập (`SetupWizard`) 4 bước: **Ngôn ngữ**, **Bạn chụp gì?** (1–3 thể loại), **Kiểm tra GPU** (tự chạy), **Chế độ** (theo trình độ FR-173) → màn kết thúc với 2 lựa chọn "Làm thử với ảnh mẫu" / "Để sau".
  - Ánh xạ 8 thể loại (`common.genre.*`) → hồ sơ ngữ cảnh gợi ý (id trong `context_profiles.json`) + mức retouch gợi ý (`contracts/genre-mapping.json`); ghi vào cài đặt để L04/L01 sắp thứ tự gợi ý.
  - GPU self-test: `app_get_info` + command mới `app_gpu_selftest` (render thử ≤ 2 s) + `ai_get_runtime`; báo Sẵn sàng / Chậm / CPU kèm hướng dẫn driver (link guide nội bộ).
  - Tour ảnh mẫu (`GuidedTour`) 6 bước khai báo bằng dữ liệu (`contracts/tour.json`): mỗi bước có mục tiêu (`data-help-key`), hành động mong đợi (sự kiện ứng dụng), lời nhắc, bỏ qua bước, thoát tour; tự bỏ bước khi module chưa khả dụng.
  - Bộ ảnh RAW mẫu CC0 (3–5 ảnh, ≤ 40 MB, FR-174) đóng gói; mở ảnh mẫu từ tour và từ trạng thái rỗng thư viện (hành động `library.empty.open_sample` của U02 gọi API của spec này).
  - Coach mark CM-01…07: điều kiện kích hoạt, giới hạn ≤ 1 / 2 phút, "Đã hiểu", "Tắt gợi ý", không hiện khi kéo/tour/dialog.
  - Mở lại: Trợ giúp → "Xem lại hướng dẫn nhanh" mở trình khởi chạy (thiết lập lại / bắt đầu tour / bật lại gợi ý).
  - Trạng thái onboarding lưu bền qua `onboarding_get_state` / `onboarding_set_state` (schema mở rộng `contracts/onboarding-state.schema.json`).
  - Điểm mở rộng: danh sách bước wizard có registry để spec khác chèn bước (vd đồng ý telemetry/giấy phép) mà không sửa mã U07.
- **Ngoài phạm vi (Out of scope):**
  - Checklist khởi đầu (FR-175, C, v1); đo KPI onboarding gửi về server (chỉ khi telemetry opt-in — spec telemetry riêng, NFR-047).
  - Chọn GPU/backend thủ công, đổi DX12/Vulkan (FR-176 — U09 Cài đặt); U07 chỉ kiểm tra và báo.
  - Tải model AI trong luồng 60 s — chỉ hiển thị trạng thái và liên kết "Tải sau trong Cài đặt" (M02); không tự tải.
  - Nội dung trạng thái rỗng của từng module (U02, M01, P12… sở hữu); U07 chỉ cung cấp hành động "Mở ảnh mẫu".
  - Nội dung hồ sơ ngữ cảnh/preset (L01, L04); toán xử lý ảnh trong tour (dùng chức năng thật).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-U07-01 | Event | WHEN ứng dụng khởi động và `onboarding.setupVersion` chưa có (hoặc nhỏ hơn phiên bản luồng hiện tại có cờ `reprompt`), hệ thống SHALL hiển thị `SetupWizard` sau khi shell sẵn sàng, ≤ 1 s, trước màn Thư viện. | FR-172, 05_ONB §1 |
| REQ-U07-02 | Event | WHEN ứng dụng được mở lần đầu kèm đường dẫn ảnh (đối số dòng lệnh/kéo-thả), hệ thống SHALL mở ảnh ngay và hiển thị thanh mời "Thiết lập nhanh (1 phút)" không chặn thay cho wizard toàn màn hình. | NFR-055, Điều 6 |
| REQ-U07-03 | Ubiquitous | Wizard SHALL có đúng 4 bước theo thứ tự Ngôn ngữ → Thể loại → GPU → Chế độ, mỗi bước SHALL có lựa chọn mặc định đã chọn sẵn sao cho chỉ cần `Enter`/"Tiếp" để qua, và SHALL hiển thị tiến độ "Bước n/4". | FR-172, FR-173, 05_ONB §1 |
| REQ-U07-04 | Ubiquitous | Thời gian hệ thống của wizard (tổng thời gian chờ không do người dùng: hiển thị, self-test GPU, áp lựa chọn) SHALL ≤ 6 s Tier B và ≤ 10 s Tier C; người dùng mới SHALL hoàn tất wizard trong ≤ 60 s (trung vị, n ≥ 5 usability). | NFR-055, yêu cầu ≤ 60 s |
| REQ-U07-05 | Event | WHEN người dùng chọn "Bỏ qua thiết lập" ở bất kỳ bước nào (hoặc `Esc` rồi xác nhận), hệ thống SHALL áp mặc định cho các bước còn lại (vi, không thể loại, kết quả GPU nếu đã có, `basic`), đánh dấu `skipped=true`, đóng wizard và mở Thư viện; thao tác SHALL không yêu cầu quá 2 lần bấm. | yêu cầu skippable, 05_ONB §1 |
| REQ-U07-06 | Event | WHEN người dùng chọn một ngôn ngữ ở bước 1, hệ thống SHALL gọi `setLocale` ngay (không khởi động lại) và mọi chuỗi wizard SHALL đổi tại chỗ ≤ 200 ms. | FR-156, FR-157, US-089 |
| REQ-U07-07 | Ubiquitous | Bước 1 SHALL chọn sẵn Tiếng Việt (mặc định sản phẩm); nếu ngôn ngữ giao diện OS không phải tiếng Việt, thẻ English SHALL hiển thị nhãn gợi ý `common.onboarding.lang_os_hint` nhưng không tự chọn. | FR-157, REQ-F05-02, 05_ONB §1 (Q-U07-03) |
| REQ-U07-08 | Ubiquitous | Bước 2 SHALL cho chọn 0–3 trong 8 thể loại (`common.genre.*`, thẻ có biểu tượng); chọn thứ 4 SHALL bị chặn với thông báo nhẹ; kết quả SHALL được ánh xạ theo `contracts/genre-mapping.json` thành danh sách hồ sơ ngữ cảnh gợi ý (có thứ tự) và mức retouch gợi ý, lưu vào `onboarding.genres` và `settings.context.suggestedProfiles`. | 05_ONB §1 bước 2, FR-128 |
| REQ-U07-09 | Event | WHEN bước 3 hiển thị, hệ thống SHALL tự chạy kiểm tra: `app_get_info` (GPU, backend, VRAM), `app_gpu_selftest{budgetMs:2000}` và `ai_get_runtime`, hiển thị tiến trình, rồi một trong ba kết quả: **Sẵn sàng** (GPU đạt Tier A/B), **Chạy được nhưng chậm** (Tier C hoặc WARP), **Chạy bằng CPU** (không có GPU DX12 FL 11_0+), kèm trạng thái AI (DirectML/CPU). | FR-176, NFR-023, US-100, 05_ONB §1 bước 3 |
| REQ-U07-10 | If…then | IF self-test vượt 5 s, lỗi, hoặc mất thiết bị, THEN hệ thống SHALL hiển thị kết quả "Không xác định — có thể kiểm tra lại trong Cài đặt", cho phép tiếp tục, ghi log `warn` (không đường dẫn người dùng), và SHALL không crash hay chặn wizard. | Điều 12.1, 05_ONB §6 |
| REQ-U07-11 | Ubiquitous | Kết quả "chậm"/"CPU" SHALL kèm hướng dẫn hành động bằng ngôn ngữ thường (cập nhật driver, cắm sạc laptop, chọn GPU rời) và liên kết `guide://12-cau-hoi-thuong-gap#faq-loi`; kết quả SHALL được lưu vào `onboarding.gpu` để U09 hiển thị lại. | 05_ONB §6, Điều 6 |
| REQ-U07-12 | Ubiquitous | Bước 4 SHALL hỏi trình độ "Mới bắt đầu / Đã chụp ảnh / Chuyên nghiệp" và ánh xạ lần lượt sang `UiLevel` `oneclick` / `basic` / `advanced`, gợi ý sẵn theo thể loại (mặc định `basic`); lựa chọn SHALL ghi `settings.ui.level` qua store U01. | FR-173, US-019, REQ-U01-05 |
| REQ-U07-13 | Event | WHEN wizard kết thúc (hoàn tất hoặc bỏ qua), hệ thống SHALL lưu `onboarding_set_state` một lần (nguyên tử) và SHALL không hiển thị lại wizard ở các lần khởi động sau. | FR-172 |
| REQ-U07-14 | Event | WHEN người dùng chọn Trợ giúp → "Xem lại hướng dẫn nhanh" (`common.menu.help.tour`), hệ thống SHALL mở trình khởi chạy với ba hành động: "Thiết lập lại" (wizard với giá trị hiện tại chọn sẵn), "Bắt đầu tour ảnh mẫu", "Bật lại gợi ý" (đặt lại coach mark đã thấy). | yêu cầu re-openable, 05_ONB §2 |
| REQ-U07-15 | Event | WHEN người dùng bắt đầu tour, hệ thống SHALL sao chép ảnh mẫu tour vào thư mục dữ liệu ứng dụng (lần đầu), mở nó trong module Chỉnh sửa, và chạy các bước theo `tour.json`; mỗi bước SHALL làm nổi bật mục tiêu, hiển thị lời nhắc, và tự chuyển bước khi sự kiện mong đợi xảy ra. | FR-172, FR-174, US-099 |
| REQ-U07-16 | Ubiquitous | Tour SHALL gồm 6 bước (Mở ảnh mẫu, Tự động, Preset + Mức độ, Tooltip + Xem hướng dẫn, Retouch + giữ `\` so sánh, Xuất) — là tập cha của 5 bước FR-172; mỗi bước SHALL có "Bỏ qua bước" và "Thoát tour"; người mới SHALL hoàn thành tour ≤ 3 phút (trung vị). | FR-172, US-098, NFR-055, 05_ONB §2 |
| REQ-U07-17 | State | WHILE tính năng của một bước chưa khả dụng (module chưa có trong bản build, cần model AI chưa tải, không có khuôn mặt), tour SHALL tự bỏ qua bước đó và ghi chú ở màn kết thúc; tour SHALL không yêu cầu mạng. | NFR-046, 05_ONB §6 |
| REQ-U07-18 | Ubiquitous | Lớp phủ tour SHALL không chặn thao tác với mục tiêu hiện tại, SHALL làm tối phần còn lại ≥ 40 % với viền nổi bật không chỉ dựa vào màu, SHALL tự đặt vị trí để không che mục tiêu ở 1366×768 và 200 % DPI. | NFR-058, 05_ONB §6, NFR-051 |
| REQ-U07-19 | Event | WHEN điều kiện kích hoạt một coach mark CM-01…07 xảy ra, hệ thống SHALL hiển thị nó nếu: chưa thấy, gợi ý đang bật, không có tour/dialog/kéo đang diễn ra, và ≥ 2 phút từ coach mark trước; ngược lại SHALL xếp hàng tối đa 1 coach mark chờ. | 05_ONB §3 |
| REQ-U07-20 | Event | WHEN người dùng chọn "Đã hiểu" hoặc "Tắt gợi ý", hệ thống SHALL lưu CM đã thấy hoặc tắt toàn bộ coach mark (`onboarding.coachMarksEnabled=false`), bật lại được từ trình khởi chạy. | 05_ONB §3 |
| REQ-U07-21 | Ubiquitous | Wizard SHALL là dialog modal (`role="dialog"`, `aria-modal`, bẫy focus, tiêu đề bước được đọc), lựa chọn là radio group / checkbox group điều khiển bằng phím, tiến độ thông báo qua `aria-live`; coach mark/tour là dialog không modal có thể đóng bằng `Esc`, focus về mục tiêu; đạt WCAG 2.2 AA. | NFR-051, NFR-052 |
| REQ-U07-22 | Ubiquitous | Mọi chuỗi onboarding/tour/coach mark SHALL qua key i18n (vi trước, en cùng PR); mọi control (thẻ, nút) SHALL có tool-leaf 4 trường. | Điều 5, DEC-007, NFR-057 |
| REQ-U07-23 | Ubiquitous | Onboarding SHALL hoạt động hoàn toàn offline, SHALL không gửi dữ liệu (thể loại, GPU, kết quả) ra mạng và SHALL không ghi tên tệp người dùng vào log. | NFR-046, NFR-047, Điều 1 |
| REQ-U07-24 | Ubiquitous | Bộ ảnh mẫu SHALL gồm 3–5 ảnh RAW CC0 (≥ 1 chân dung có khuôn mặt cho bước Retouch), tổng ≤ 40 MB, kèm `LICENSE`/nguồn trong `resources/samples/`, được kiểm license trong CI. | FR-174, Điều 9 |
| REQ-U07-25 | Ubiquitous | Mã onboarding SHALL tải lười (chunk riêng) để không tăng thời gian khởi động của người dùng đã hoàn tất onboarding quá 5 ms. | NFR-009, Điều 3 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-U07-01** (REQ-U07-01, -03, -13) — Given cài mới (không có state), When khởi động, Then wizard hiện ≤ 1 s sau shell, "Bước 1/4"; bấm `Enter` 4 lần → wizard đóng, Thư viện hiện, `onboarding_set_state` gọi đúng 1 lần với `setupVersion`; khởi động lại → không có wizard.
  - Kiểm chứng: TC-E2E-020, TC-UNIT-ONB-001
- **AC-U07-02** (REQ-U07-02) — Given cài mới, When mở app bằng đối số `sample.CR3`, Then ảnh mở trong Chỉnh sửa, thanh mời "Thiết lập nhanh" hiện, wizard không chặn; bấm thanh mời → wizard mở.
  - Kiểm chứng: TC-E2E-ONB-001
- **AC-U07-03** (REQ-U07-04) — Given máy Tier B và Tier C, When script chạy wizard với mặc định (bỏ thời gian chờ người dùng), Then tổng thời gian hệ thống ≤ 6 s (B) / ≤ 10 s (C); usability n ≥ 5 người mới: trung vị hoàn tất ≤ 60 s.
  - Kiểm chứng: TC-PERF-ONB-001, TC-E2E-ONB-002
- **AC-U07-04** (REQ-U07-05) — Given wizard ở bước 2, When bấm "Bỏ qua thiết lập" và xác nhận, Then ≤ 2 lần bấm, locale vi, `genres=[]`, `level=basic`, `skipped=true`, Thư viện hiện; ở bước 1 nhấn `Esc` → hộp xác nhận bỏ qua.
  - Kiểm chứng: TC-UNIT-ONB-002, TC-E2E-020
- **AC-U07-05** (REQ-U07-06, -07) — Given OS tiếng Anh, When wizard hiện, Then Tiếng Việt được chọn sẵn, thẻ English có nhãn gợi ý; chọn English → toàn bộ wizard đổi en ≤ 200 ms, không reload.
  - Kiểm chứng: TC-UNIT-ONB-003, TC-E2E-ONB-003
- **AC-U07-06** (REQ-U07-08) — Given bước 2, When chọn Cưới, Kỷ yếu, Chân dung rồi thử chọn Du lịch, Then lần 4 bị chặn với thông báo `common.onboarding.genre_max`; khi tiếp tục, `settings.context.suggestedProfiles` = ánh xạ hợp nhất theo `genre-mapping.json` (vd đầu danh sách `wedding`, `graduation`, `beauty_ad`…), không trùng.
  - Kiểm chứng: TC-UNIT-ONB-004
- **AC-U07-07** (REQ-U07-09, -11) — Given mock `app_gpu_selftest` trả Tier B / Tier C / `warp:true` / không GPU, When bước 3 chạy, Then hiển thị lần lượt Sẵn sàng / Chậm (kèm hướng dẫn) / Chậm (WARP) / CPU (kèm hướng dẫn và link guide); `onboarding.gpu` lưu kết quả; trên máy thật Tier B self-test ≤ 2 s.
  - Kiểm chứng: TC-UNIT-ONB-005, TC-INT-ONB-001
- **AC-U07-08** (REQ-U07-10) — Given self-test treo 6 s (mock) hoặc phát `E_GPU_DEVICE_LOST`, When bước 3, Then sau 5 s hiển thị "Không xác định", nút Tiếp hoạt động, log có 1 dòng `warn`, app không crash.
  - Kiểm chứng: TC-UNIT-ONB-006, TC-E2E-012
- **AC-U07-09** (REQ-U07-12) — Given bước 4 chọn "Mới bắt đầu", When hoàn tất, Then `settings.ui.level=oneclick` và module Chỉnh sửa mở ở chế độ Một chạm; mở lại wizard → "Mới bắt đầu" được chọn sẵn.
  - Kiểm chứng: TC-UNIT-ONB-007
- **AC-U07-10** (REQ-U07-14) — Given onboarding đã xong, When Trợ giúp → "Xem lại hướng dẫn nhanh", Then trình khởi chạy có 3 hành động; "Thiết lập lại" mở wizard với giá trị hiện tại; "Bật lại gợi ý" xóa `coachMarksSeen`.
  - Kiểm chứng: TC-E2E-ONB-004
- **AC-U07-11** (REQ-U07-15, -16, -24) — Given bản build đầy đủ, When bắt đầu tour và người kiểm thử làm đúng từng bước, Then 6 bước tự chuyển theo sự kiện (`lib://opened`, `dev://params-changed` từ Tự động, `preset:applied`, `help:open-guide`, `compare:peek`, `job://done{kind:'export'}`), màn kết thúc hiện; ảnh mẫu được sao chép vào thư mục dữ liệu ứng dụng (không ghi vào thư mục cài đặt); "Bỏ qua bước" và "Thoát tour" hoạt động ở mọi bước.
  - Kiểm chứng: TC-E2E-020, TC-E2E-ONB-005, TC-UNIT-ONB-008
- **AC-U07-12** (REQ-U07-17) — Given bản build không có module Retouch (cờ tắt) và mạng bị chặn, When chạy tour, Then bước 5 tự bỏ qua, màn kết thúc ghi chú, không có yêu cầu mạng nào (kiểm proxy).
  - Kiểm chứng: TC-UNIT-ONB-008, TC-E2E-016
- **AC-U07-13** (REQ-U07-18) — Given 1366×768 và 1920×1080 @200 %, When ở từng bước tour, Then lời nhắc không giao mục tiêu (hình chữ nhật không chồng), mục tiêu bấm được, vùng ngoài tối ≥ 40 %, viền nổi bật ≥ 3:1 với nền.
  - Kiểm chứng: TC-E2E-ONB-006, TC-E2E-014
- **AC-U07-14** (REQ-U07-19, -20) — Given đồng hồ giả, When kích hoạt CM-02 rồi CM-03 sau 30 s, Then CM-03 chờ tới mốc 2 phút; đang kéo slider → không hiện; "Tắt gợi ý" → không coach mark nào nữa đến khi bật lại.
  - Kiểm chứng: TC-UNIT-ONB-009
- **AC-U07-15** (REQ-U07-21, -22) — Given NVDA, When đi qua wizard chỉ bằng bàn phím, Then đọc tiêu đề bước, "Bước 2/4", nhóm lựa chọn và trạng thái; focus không thoát dialog; axe 0 vi phạm nghiêm trọng; `i18n:check` + ESLint sạch cho `ui/src/lib/onboarding/**`.
  - Kiểm chứng: TC-E2E-ONB-007, TC-E2E-021, TC-UNIT-ONB-010
- **AC-U07-16** (REQ-U07-23) — Given proxy ghi mọi kết nối, When hoàn tất wizard + tour, Then 0 kết nối mạng; log không chứa đường dẫn trong thư mục người dùng.
  - Kiểm chứng: TC-E2E-016, TC-E2E-ONB-008
- **AC-U07-17** (REQ-U07-24, -25) — Given gói cài đặt, When CI kiểm `resources/samples/`, Then 3–5 tệp RAW, tổng ≤ 40 MB, mỗi tệp có nguồn + CC0 trong `LICENSE`; khởi động với onboarding đã xong không tải chunk onboarding (kiểm network panel của WebView) và thời gian khởi động không tăng > 5 ms.
  - Kiểm chứng: TC-UNIT-ONB-011, TC-PERF-ONB-002

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Wizard hiện sau shell sẵn sàng | ≤ 1 s | E2E timing | TC-E2E-020 |
| Thời gian hệ thống wizard | ≤ 6 s Tier B; ≤ 10 s Tier C | script mặc định | TC-PERF-ONB-001 |
| GPU self-test | ≤ 2 s; timeout 5 s | `app_gpu_selftest.ms` | TC-INT-ONB-001 |
| Người mới hoàn tất wizard | trung vị ≤ 60 s (n ≥ 5) | usability | TC-E2E-ONB-002 |
| Người mới hoàn tất tour | trung vị ≤ 3 phút | usability | TC-E2E-ONB-005 |
| Đổi ngôn ngữ trong wizard | ≤ 200 ms | E2E timing | TC-E2E-ONB-003 |
| Ảnh mẫu | 3–5 RAW, ≤ 40 MB tổng; ảnh tour ≤ 15 MB | CI | TC-UNIT-ONB-011 |
| Ảnh hưởng khởi động sau onboarding | ≤ 5 ms; chunk onboarding không tải | trace | TC-PERF-ONB-002 |
| Độ chính xác màu | Không áp dụng (dùng pipeline thật) | — | — |

## 6. UX, i18n, tooltip, hướng dẫn
- **Tool-leaf mới (4 trường):** `common.onboarding.lang_vi`, `common.onboarding.lang_en`, `common.onboarding.genre_card` (dùng chung cho 8 thẻ, nhãn từ `common.genre.*`), `common.onboarding.gpu_recheck`, `common.onboarding.level_beginner`, `common.onboarding.level_hobbyist`, `common.onboarding.level_pro`, `common.onboarding.next`, `common.onboarding.skip_setup`, `common.onboarding.tour_skip_step`, `common.onboarding.tour_exit`, `common.onboarding.coach_got_it`, `common.onboarding.coach_disable`, `common.onboarding.launcher_setup`, `common.onboarding.launcher_tour`, `common.onboarding.launcher_coach_reset`, `common.onboarding.open_sample`.
- **Chuỗi thường mới:** `common.onboarding.step_progress` (ICU `{n}`, `{total}`), `lang_os_hint`, `genre_max`, `genre_hint`, `gpu_running`, `gpu_slow`, `gpu_cpu`, `gpu_unknown`, `gpu_advice_driver`, `gpu_advice_power`, `ai_directml`, `ai_cpu`, `level_question`, `level_suggested`, `done_title`, `skip_confirm`, `quick_setup_banner`, `launcher_title`; tour: `common.tour.step_<n>.{title,body}` (n = 1…6), `common.tour.finished`, `common.tour.skipped_steps` (ICU plural); coach: `common.coach.cm01…cm07`.
- **Dùng lại:** `common.onboarding.{welcome,choose_language,choose_genre,gpu_check,gpu_ok,tour_start,tour_skip}`, `common.genre.*`, `common.menu.help.tour`, `common.button.{next,back,skip,done}`, `common.settings.language.*`, `edit.mode.*`.
- **Hướng dẫn:** `01-bat-dau-nhanh#{cai-dat,anh-dau-tien,doi-ngon-ngu}`; FAQ GPU `12-cau-hoi-thuong-gap#faq-loi`; anchor đề xuất `01-bat-dau-nhanh#xem-lai-huong-dan-nhanh`.
- **A11y:** REQ-U07-21; tour tôn trọng giảm chuyển động (không animation spotlight).
- **Văn phong:** thân thiện, không đổ lỗi máy người dùng ("Máy của bạn vẫn chạy được, chỉ chậm hơn một chút").

## 7. Dữ liệu & hợp đồng
- `contracts/onboarding-state.schema.json` — trạng thái bền (mở rộng `onboarding_get_state/set_state` từ `{completedSteps[]}`).
- `contracts/genre-mapping.json` — 8 thể loại → hồ sơ ngữ cảnh gợi ý + mức retouch + chế độ gợi ý.
- `contracts/tour.json` (+ `tour.schema.json` mô tả trong `onboarding_types.ts`) — 6 bước tour khai báo.
- `contracts/onboarding_types.ts` — `WizardStep` registry, `TourStep`, `CoachMark`, `GpuCheckResult`.
- `contracts/ipc-onboarding.md` — `onboarding_get_state`, `onboarding_set_state`, **mới** `app_gpu_selftest`, `samples_list`, `samples_open`.
- Cài đặt ghi: `settings.ui.level` (U01), locale (F05), `settings.context.suggestedProfiles` (đề xuất, L04 đọc).

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** U01 (store `settings.ui`, menu, ShortcutRegistry, dialog host), F05 (`setLocale`), U02 (thư viện, mở ảnh), U04 (`compare:peek`), U05/U06 (tooltip tầng 2, guide), L01/L04 (preset "Tone kem", hồ sơ ngữ cảnh), R01 (làm mịn), P12 (xuất), P11/F02 (GPU tier, self-test), M02 (`ai_get_runtime`).
- **Rủi ro:** tour phụ thuộc nhiều module → bước tự bỏ qua (REQ-U07-17) + cờ tính năng; E2E đầy đủ chỉ khi các module Done (S8).
- **Rủi ro:** self-test GPU gây treo driver trên máy cũ → chạy shader nhỏ, timeout 5 s, chạy trên luồng nền core; RISK-002 (đường khung preview) không ảnh hưởng vì không present.
- **Rủi ro:** license ảnh mẫu (người trong ảnh cần model release dù CC0) → Legal duyệt (Q-U07-05).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q-U07-01 — Số bước tour: 05_ONB §2 = 6, FR-172/US-098 = 5, TC-E2E-020 = "tour 3 bước". Spec chọn 6 (tập cha của FR-172) và đề xuất cập nhật TC-E2E-020 + FR-172; đề xuất DEC. — UX Lead + QA — S7
- [ ] Q-U07-02 — 8 thể loại (05_ONB, `common.genre.*`) vs 15 hồ sơ ngữ cảnh (`context_profiles.json`). Spec giữ 8 thể loại cho onboarding và ánh xạ sang hồ sơ bằng `genre-mapping.json`; Trend Curator duyệt bảng ánh xạ; đề xuất DEC. — Trend Curator + UX Lead — S7
- [ ] Q-U07-03 — Ngôn ngữ mặc định: 05_ONB nói "nhận diện theo ngôn ngữ HĐH", REQ-F05-02 mặc định vi. Spec chọn vi chọn sẵn + gợi ý English khi OS không phải vi; đề xuất DEC. — PM + UX Lead — S7
- [ ] Q-U07-04 — Command mới `app_gpu_selftest`, `samples_list`, `samples_open` chưa có trong 05_API_CONTRACTS; schema `onboarding_*` mở rộng. Cần Tech Lead duyệt và chỉ định chủ sở hữu core (F02/P11 cho self-test). — Tech Lead — S7
- [ ] Q-U07-05 — Nguồn ảnh mẫu CC0 có khuôn mặt + model release; kích thước ảnh tour ~15 MB vs tổng ≤ 40 MB (FR-174 cho phép "cài kèm hoặc tải thêm" — spec chọn cài kèm, offline). — PM + Legal — S6
- [ ] Q-U07-06 — Định nghĩa "≤ 60 s": spec tách thời gian hệ thống (≤ 6 s/10 s, đo tự động) và thời gian người dùng (trung vị usability); tour không tính vào 60 s. Cần PM xác nhận. — PM — S7
- [ ] Q-U07-07 — Bước Xuất trong tour ghi tệp ra đĩa: thư mục đích mặc định (`Pictures\LiteRAW\Samples`)? Hay xuất vào thư mục tạm và mở Explorer? — UX Lead — S7
- [ ] Q-U07-08 — Có hỏi lại wizard khi nâng cấp phiên bản lớn (`reprompt`) không; mặc định không. — PM — S8
