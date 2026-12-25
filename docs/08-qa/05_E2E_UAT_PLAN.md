# 05 — Kế hoạch E2E & UAT — LiteRAW Studio

- **Mục đích:** Định nghĩa kịch bản E2E tự động/thủ công (TC-E2E-xxx) và kế hoạch UAT với photographer beta.
- **Phạm vi:** App Windows build thật (Tauri + WebView2) qua Playwright + `tauri-driver`; UAT closed beta VN.
- **Chủ sở hữu:** QA/Release Engineer, PM
- **Trạng thái:** Draft
- **Liên kết:** `01_TEST_STRATEGY.md`, `06_PERFORMANCE_TEST_PLAN.md`, `08_QA_CHECKLISTS.md`

---

## Phần A — E2E

### A1. Thiết lập
- Chạy: `tauri-driver` (WebDriver) + Playwright (qua `webdriverio` hoặc Playwright connect CDP tới WebView2 `--remote-debugging-port`). Build `debug` có flag `e2e` (cho phép đặt thư mục dữ liệu tạm, tắt telemetry, cố định seed AI).
- Dữ liệu: bộ `testdata/e2e/` (10 RAW nhỏ + folder 200 ảnh JPEG/RAW nhỏ sinh tự động bằng script nhân bản có đổi EXIF).
- Mỗi test chạy trong `userDataDir` riêng, dọn sau test; chụp video + trace khi fail.
- Selector ổn định: `data-testid`; không dựa text (vì i18n).
- Chạy: nightly trên ENV-CI-WIN (WARP) và trước RC trên ENV-GPU.

### A2. Kịch bản

| ID | Tên | Các bước chính | Kết quả mong đợi | Tự động | Pri |
|---|---|---|---|---|---|
| TC-E2E-001 | **Luồng vàng**: import → preset "Tone kem" → mịn da → export | 1) Mở app lần đầu (UI Tiếng Việt). 2) "Mở thư mục" chọn folder 10 RAF. 3) Chọn ảnh chân dung. 4) Tầng One-click: áp preset **Tone kem** Amount 100. 5) Bật "Làm mịn da" mức 40. 6) Xuất JPEG 2048px sRGB chất lượng 90 vào thư mục tạm. | Ảnh hiển thị < 1.5s; histogram đổi; sidecar `.literaw.json` tạo; JPEG tồn tại, kích thước đúng, so sánh với golden export (ΔE mean <= 0.5 trên adapter chạy); RAF gốc hash không đổi | Có | H |
| TC-E2E-002 | **Chuyển ngôn ngữ vi↔en tức thì** | 1) App mặc định vi. 2) Mở Cài đặt → Ngôn ngữ → English. 3) Không restart; kiểm menu, panel, nút, dialog, thông báo, tên preset (mô tả). 4) Đổi lại vi. 5) Đóng/mở app: ngôn ngữ được nhớ. | Mọi chuỗi đổi < 300ms không reload; không còn chuỗi vi lẫn trong en (quét DOM theo regex dấu tiếng Việt, loại trừ tên riêng/preset); `lang` đổi; trạng thái chỉnh sửa/zoom/selection giữ nguyên | Có | H |
| TC-E2E-003 | **Tooltip hiển thị ở cả 2 ngôn ngữ** | Lặp qua toàn bộ tool trong `toolRegistry` (Basic, Curve, HSL, Grading, Mask, Heal, Crop, Smooth, Export…): hover 500ms → tooltip. Làm ở vi, rồi đổi en và lặp lại. | Mỗi tool hiện tooltip có tiêu đề + mô tả (+ phím tắt + liên kết "Xem hướng dẫn"); tooltip không bị cắt khỏi cửa sổ, không che slider đang kéo; tắt khi rời; mở được bằng focus bàn phím | Có | H |
| TC-E2E-004 | **Sổ hướng dẫn** | Mở bằng F1 / menu Trợ giúp / nút "?" trên tooltip → nhảy đúng mục; tìm "tuong phan" (không dấu); chuyển en; liên kết mục lục | Mở đúng anchor; tìm được; offline (không cần mạng); nội dung đúng ngôn ngữ | Có | H |
| TC-E2E-005 | **Batch 200 ảnh** | 1) Mở folder 200 ảnh (`BATCH-200`). 2) Chọn tất cả, copy settings từ ảnh #1 (preset Tone kem), dán/sync, thử **hoàn tác lô** rồi sync lại. 3) Export tất cả JPEG 2048px. 4) Theo dõi RAM, thanh tiến trình, **tạm dừng/tiếp tục**, hủy giữa chừng rồi chạy lại. | Hoàn tất 200/200; đồng bộ & hoàn tác lô < 3 s; thumbnail không treo UI (frame ≥ 30fps khi cuộn); peak RAM ≤ 2,5 GB (xuất 100×24MP theo `06`); tạm dừng/hủy ≤ 2s, file dở được dọn; không lỗi; thời gian trong ngân sách | Có | H |
| TC-E2E-006 | **Crash recovery** | 1) Chỉnh 5 ảnh (chưa lưu thủ công). 2) Kill process app giữa lúc kéo slider. 3) Mở lại. | Hộp thoại "Khôi phục phiên"; edit gần nhất (<= 1s trước crash) còn lại; sidecar không hỏng; crash report hỏi opt-in (mặc định không gửi), nếu đồng ý payload không có đường dẫn cá nhân | Có | H |
| TC-E2E-007 | **Crash recovery khi export** | Kill khi đang export | File JPEG dở không bị để lại như file hợp lệ (ghi tmp+rename); mở lại cho phép "Tiếp tục export" | Có | M |
| TC-E2E-008 | **Non-destructive & Undo** | Chỉnh nhiều bước, Undo ×N, Redo ×N, đóng/mở lại, "Về ảnh gốc" | Trạng thái đúng; hash RAW không đổi | Có | H |
| TC-E2E-009 | **3 tầng UI** | One-click → Cơ bản → Chuyên sâu; thay đổi ở tầng này phản ánh tầng khác; nhớ tầng đã chọn | Đúng, không mất tham số | Có | H |
| TC-E2E-010 | **Import preset .xmp Lightroom** | Kéo-thả `.xmp` → xem xét báo cáo "tham số không hỗ trợ" → áp dụng | Preset xuất hiện; báo cáo hiển thị; áp dụng ra look gần LR (so với ảnh tham chiếu tay: ΔE mean <= 3 — ghi nhận, không gate cứng) | Có | M |
| TC-E2E-011 | **Mask AI + local adjust** | Tạo mask da (face parsing), giảm saturation cam −10, làm sáng; xem overlay mask | Mask hiển thị < 2s; chỉnh đúng vùng; xóa mask OK; không có mặt → hướng dẫn | Có | H |
| TC-E2E-012 | **Mất GPU/DirectML** | Chạy với `LITERAW_FORCE_CPU=1` hoặc VM không GPU | Dùng CPU, báo "Chế độ tương thích", vẫn hoàn tất luồng vàng (chậm) | Có | H |
| TC-E2E-013 | **Phím tắt & bàn phím-only** | Điều hướng toàn bộ bằng phím: mở, chọn, điều chỉnh slider, export | Thực hiện được; focus ring thấy rõ | Có | M |
| TC-E2E-014 | **DPI/Scale** | Chạy 100/125/150/200% và 2 màn hình khác DPI | Không vỡ layout; ảnh nét | Một phần | M |
| TC-E2E-015 | **Cập nhật** | Mock server báo bản mới; chấp nhận; cài; mở lại phiên bản mới giữ cài đặt | Thành công, giữ sidecar/preset/cài đặt | Một phần | H |
| TC-E2E-016 | **Offline hoàn toàn** | Chặn mạng; toàn bộ luồng vàng + hướng dẫn | Hoạt động; không có hộp thoại lỗi mạng; license hợp lệ offline vô hạn, không kiểm tra lại bắt buộc (DEC-140) | Có | H |
| TC-E2E-017 | **Định dạng**: mở lần lượt RAF/ARW/CR3/NEF/DNG/JPEG/TIFF/PNG/HEIC/WebP | Hiển thị đúng; ảnh không hỗ trợ báo lỗi thân thiện (vi/en) | Có | H |
| TC-E2E-018 | **Đường dẫn Unicode** `D:\Ảnh cưới\Chị Hạnh & Anh Minh\IMG 001.RAF` | Mở, chỉnh, export | Có | H |
| TC-E2E-019 | **Cài đặt/Preferences**: đổi đơn vị, thư mục cache, xóa cache, telemetry opt-in/out | Hiệu lực & lưu | Có | M |
| TC-E2E-020 | **Onboarding lần đầu**: wizard 4 bước + tour 6 bước (DEC-103, CHG-0067), ảnh mẫu đi kèm, bỏ qua được | Hiển thị ≤ 1 s; không bắt buộc mạng | Có | M |
| TC-E2E-021 | **A11y scan** (axe) mọi màn hình chính trong vi & en | 0 vi phạm serious/critical | Có | H |
| TC-E2E-022 | **So sánh trước/sau (before/after)**, split view, phím `\` | Đúng | Có | M |
| TC-E2E-023 | **Soak 4h**: chỉnh ngẫu nhiên (script) trên 50 ảnh | RAM tăng < 10% so với 30 phút đầu; không crash | Có (weekly) | H |

```ts
// e2e/golden-flow.spec.ts  (TC-E2E-001) — rút gọn
import { test, expect } from './fixtures/tauriApp';

test('golden flow: import → Tone kem → smooth → export', async ({ app, tmpDir, fixtures }) => {
  await app.waitForTestId('welcome');
  await app.click('[data-testid="open-folder"]');
  await app.pickFolder(fixtures.fuji10);
  await app.click('[data-testid="thumb-0"]');
  await expect(app.locator('[data-testid="canvas-ready"]')).toBeVisible({ timeout: 1500 });
  await app.click('[data-testid="tier-oneclick"]');
  await app.click('[data-testid="preset-tone-kem"]');
  await app.setSlider('smooth-amount', 40);
  await app.click('[data-testid="export-open"]');
  await app.fill('[data-testid="export-dir"]', tmpDir);
  await app.click('[data-testid="export-start"]');
  await expect(app.locator('[data-testid="export-done"]')).toBeVisible({ timeout: 30000 });
  const out = await app.firstFile(tmpDir, '.jpg');
  expect(await compareToGolden(out, 'e2e/golden_flow_001.png')).toMatchObject({ deMean: expect.any(Number) });
  expect(await sha256(fixtures.fuji10 + '/DSCF0001.RAF')).toBe(fixtures.hash('DSCF0001.RAF'));
});

// TC-E2E-003 — tooltips in both languages
for (const lang of ['vi', 'en'] as const) {
  test(`tooltips present (${lang})`, async ({ app }) => {
    await app.setLanguage(lang);
    for (const id of await app.allToolIds()) {
      await app.hover(`[data-testid="tool-${id}"]`);
      const tip = app.locator('[role="tooltip"]');
      await expect(tip, id).toBeVisible({ timeout: 1200 });
      await expect(tip.locator('[data-part="title"]'), id).not.toBeEmpty();
      await expect(tip.locator('[data-part="desc"]'), id).not.toBeEmpty();
      await app.mouse.move(0, 0);
      await expect(tip, id).toBeHidden();
    }
  });
}
```

### A3. Ánh xạ E2E ↔ yêu cầu
Giá trị cốt lõi → E2E: nhẹ (005, 023, perf `06`); dễ dùng (001, 003, 004, 009, 020); đẹp chuẩn Á (001, 011 + golden/UAT); offline (016); VI/EN (002, 003, 004).

---

## Phần B — UAT với Beta Photographers

### B1. Mục tiêu
1. Xác nhận ứng dụng hữu dụng, dễ dùng với photographer VN thật trong công việc thật.
2. Đánh giá thẩm mỹ preset/retouch "chuẩn Á" (Tone kem, da tự nhiên…).
3. Thu thập lỗi trên đa dạng phần cứng/camera/workflow.
4. Đo SUS, NPS, tỷ lệ hoàn thành task, thời gian task.

### B2. Tuyển chọn (Recruitment)
- **Quy mô:** 30–50 người; mục tiêu duy trì >= 25 người hoàn thành toàn bộ 3 vòng.
- **Cơ cấu mục tiêu:**

| Nhóm | Số lượng | Tiêu chí |
|---|---|---|
| Chân dung/ảnh viện/studio | 10–12 | Chỉnh >= 200 ảnh/tuần, Lightroom/PixCake/Photoshop |
| Cưới/sự kiện | 8–10 | Batch lớn, giao ảnh nhanh |
| Kỷ yếu/freelancer | 6–8 | Nhạy giá, máy cấu hình thấp |
| Du lịch/đường phố/creator | 6–8 | Chỉnh xã hội, preset |
| Người mới (<1 năm) | 4–6 | Kiểm tra độ dễ dùng tầng One-click |
| Người dùng screen reader/khuyết tật nhìn màu (tự nguyện) | 1–2 | A11y |

  Camera: >= 8 Fuji (X-Trans), >= 8 Sony, >= 8 Canon, >= 6 Nikon, >= 3 DNG/điện thoại. Phần cứng: >= 8 máy iGPU/8GB RAM, >= 10 GTX/RTX tầm trung, >= 5 RTX cao cấp. Vùng: Hà Nội, TP.HCM, Đà Nẵng, tỉnh.
- **Kênh:** nhóm Facebook photographer VN, câu lạc bộ ảnh, trường/khóa học nhiếp ảnh, Zalo, Instagram/TikTok; form đăng ký (Google Forms/Tally) kèm sàng lọc.
- **Sàng lọc:** kinh nghiệm, phần mềm đang dùng, camera, cấu hình máy, cam kết 3–5 giờ/tuần × 3 tuần, đồng ý NDA & điều khoản dữ liệu.
- **Khuyến khích:** giấy phép trọn đời/giảm giá founder, tên trong credit (tùy chọn), quà nhỏ; không trả tiền để tránh thiên lệch (có thể voucher).
- **Pháp lý:** Beta Agreement (NDA nhẹ, quyền dùng feedback, chính sách dữ liệu), đồng ý riêng (opt-in) nếu cho phép dùng ảnh làm test data — xem `07`. Không thu ảnh khách hàng của tester trừ khi họ gửi chủ động có sự đồng ý của người trong ảnh.

### B3. Cấu trúc 3 vòng (Phase 6, 3 tuần)

| Vòng | Tuần | Nội dung | Thu thập |
|---|---|---|---|
| Vòng 1 — Onboarding & Task có hướng dẫn | 1 | Cài đặt, tour, 8 task có kịch bản, quay màn hình tùy chọn | Task success, time, lỗi cài đặt, khảo sát SUS-1 |
| Vòng 2 — Workflow thật | 2 | Dùng để chỉnh 1 buổi chụp thật (>= 100 ảnh), so với công cụ hiện tại | Nhật ký (diary) hằng ngày, bug, so sánh thời gian |
| Vòng 3 — Đánh giá thẩm mỹ & Hoàn thiện | 3 | Chấm preset/retouch, so A/B trước-sau, phỏng vấn | SUS-2, NPS, chấm thẩm mỹ, phỏng vấn 30 phút (10 người) |

### B4. Task UAT (mỗi task có thang hoàn thành: 0 = không làm được, 1 = có trợ giúp, 2 = tự làm xong; ghi thời gian)

| Task | Mô tả | Chỉ tiêu |
|---|---|---|
| UAT-01 | Cài đặt & mở ảnh RAW đầu tiên | 100% < 5 phút |
| UAT-02 | Nhập 1 folder, chọn/đánh sao 10 ảnh | >= 90% tự làm |
| UAT-03 | Áp preset "Tone kem" và chỉnh Amount | >= 90% |
| UAT-04 | Chỉnh WB + Exposure + HSL cơ bản không xem hướng dẫn | >= 80% |
| UAT-05 | Làm mịn da chân dung tự nhiên (không bệt) | >= 75% hài lòng >= 4/5 |
| UAT-06 | Sao chép chỉnh sửa sang 50 ảnh và export | >= 85% |
| UAT-07 | Chuyển Tiếng Việt ↔ English và dùng tooltip tìm hiểu 1 tool lạ | >= 90%; tooltip hữu ích >= 4/5 |
| UAT-08 | Import preset .xmp Lightroom đang có | >= 80% |
| UAT-09 | Tìm trong Sổ hướng dẫn cách làm 1 việc cụ thể | >= 80% tìm được < 2 phút |
| UAT-10 | Workflow thật: 1 buổi chụp từ import đến giao ảnh | Đạt theo diary |

### B5. Khảo sát
- **SUS (System Usability Scale)** 10 câu chuẩn, bản dịch Việt đã kiểm tra back-translation. Điểm = Σ((lẻ−1)+(5−chẵn))×2.5. Mục tiêu: **>= 75** (mức "Good"); gate beta exit >= 70 tối thiểu.
- **NPS:** "Khả năng bạn giới thiệu LiteRAW Studio (0–10)?" Mục tiêu **>= +30**; gate tối thiểu +20. Kèm câu hỏi mở "lý do".
- **Thẩm mỹ:** thang 1–5 cho từng preset (Tone kem, Hàn trong trẻo, Nhật film nhạt, …), mịn da, tông da; câu hỏi "Có giống kết quả/phong cách bạn muốn? Thiếu gì?".
- **Hiệu năng cảm nhận:** thang 1–5 (khởi động, mở ảnh, kéo slider, export) + so sánh với Lightroom/PixCake (nhanh hơn/ngang/chậm hơn).
- **Tooltip & hướng dẫn:** hữu ích, đủ rõ, đúng ngôn ngữ (1–5); câu thiếu dịch/sai thuật ngữ.
- **Kèm:** CES (Customer Effort Score) cho 3 task chính; "Bạn sẽ mua đứt với giá X không?" (Van Westendorp 4 câu cho định giá — phối hợp PM).
- Câu hỏi mở: 3 điều thích nhất, 3 điều khó chịu nhất, tính năng thiếu nhất.

### B6. Thu thập dữ liệu & công cụ
- Form: Tally/Google Forms; bug: GitHub Issues (template ở `08`), nút "Báo lỗi" trong app đính kèm log đã scrub (opt-in).
- Telemetry opt-in: crash-free %, thời gian mở ảnh, RAM idle, chức năng dùng, không thu đường dẫn/ảnh.
- Kênh hỗ trợ: nhóm Zalo/Discord beta; office hours 2 buổi/tuần.
- Phiên quan sát (moderated) 6–8 người qua video call (think-aloud) 45 phút.

### B7. Chỉ số thành công & Exit UAT
| Chỉ số | Mục tiêu | Tối thiểu |
|---|---|---|
| SUS | >= 75 | 70 |
| NPS | >= +30 | +20 |
| Task completion (không trợ giúp) | >= 80% | 70% |
| Crash-free sessions | >= 99.0% | 98.5% |
| Bug S1 mở | 0 | 0 |
| Điểm thẩm mỹ preset chủ lực | >= 4.0/5 | 3.7 |
| Hiệu năng cảm nhận "bằng hoặc nhanh hơn LR" | >= 70% | 60% |
| Tỷ lệ beta tester hoàn thành vòng 3 | >= 70% | 60% |

### B8. Quản lý phản hồi
- Phân loại: Bug (S1–S4), Usability, Feature request, Aesthetic, Translation. Gắn nhãn, ưu tiên theo tần suất × tác động (RICE nhẹ).
- Triage hằng ngày trong beta; báo cáo tuần cho PM; build beta mỗi 3–4 ngày (kênh beta của updater).
- Đóng vòng phản hồi: thông báo changelog "Bạn nói – Chúng tôi sửa".

### B9. Rủi ro UAT
Tester bỏ giữa chừng (dự phòng +30% tuyển), thiên lệch (chủ yếu người dùng LR), máy cấu hình đa dạng ít, ảnh khách hàng nhạy cảm (khuyến cáo dùng ảnh có release), bất đồng thẩm mỹ cá nhân (phân tích theo nhóm thể loại).

---

## Phần C — Danh mục TC E2E bổ sung theo Spec

### C1. SPEC-U06 — Sổ hướng dẫn (CHG-0066)
- `TC-E2E-GUIDE-001`: Mở mọi `guide_anchor` trong `locales/*.json` qua `help:open-guide` / `guide://` → ngăn mở, cuộn và focus đúng heading (AC-U06-03).
- `TC-E2E-GUIDE-002`: UI en mở tệp thiếu bản dịch → hiện bản vi kèm `lang="vi"` và nhãn "Not translated yet"; anchor hỏng → trang chủ + thông báo (AC-U06-04).
- `TC-E2E-GUIDE-003`: Tìm kiếm trong ngăn (`↓/↑`, `Enter`, `Esc`), `aria-live` thông báo số kết quả (AC-U06-06).
- `TC-E2E-GUIDE-004`: Đổi ngôn ngữ UI khi đang đọc guide → giữ tệp, anchor gần nhất, tỉ lệ cuộn, lịch sử và chạy lại truy vấn tìm kiếm (AC-U06-07).
- `TC-E2E-GUIDE-005`: Ngăn guide ở 1920 px (đứng cạnh panel phải, kéo slider được) vs 1366×768 (phủ panel phải `inert`, vùng làm việc ≥ 480 px), kéo độ rộng nhớ sau khởi động lại, phím `1` trong ngăn không gắn sao (AC-U06-08).
- `TC-E2E-GUIDE-006`: Bấm "Dùng thử" `[[try:...]]` → chuyển module Chỉnh sửa, focus & làm nổi bật control 2 s; đóng ngăn nếu đang phủ; vô hiệu khi ẩn theo chế độ hoặc chưa mở ảnh (AC-U06-09).
- `TC-E2E-GUIDE-007`: Bấm "Áp dụng" trên thẻ công thức → 1 bước History (`common.guide.recipe.<id>`), toast có nút Hoàn tác, `Ctrl+Z` khôi phục (AC-U06-10).
- `TC-E2E-GUIDE-008`: A11y (axe + NVDA + zoom 200 %, CLS = 0) trên trang có ảnh và bảng (AC-U06-11).

### C2. SPEC-U07 — Onboarding (CHG-0067)
- `TC-E2E-ONB-001`: Mở app lần đầu bằng đối số tệp (`app://open-paths`) → mở ảnh ngay + thanh mời "Thiết lập nhanh" không chặn (AC-U07-02).
- `TC-E2E-ONB-002`: Usability người mới (n ≥ 5) hoàn tất wizard 4 bước trung vị ≤ 60 s (AC-U07-03).
- `TC-E2E-ONB-003`: Đổi ngôn ngữ trong bước 1 wizard (OS tiếng Anh → `vi` chọn sẵn, gợi ý thẻ English → chọn English đổi ≤ 200 ms không reload) (AC-U07-05).
- `TC-E2E-ONB-004`: Trợ giúp › "Xem lại hướng dẫn nhanh" (Thiết lập lại / Bắt đầu tour / Bật lại gợi ý) và nút "Bật lại gợi ý" trong Cài đặt U09 (AC-U07-10).
- `TC-E2E-ONB-005`: Chạy đủ tour 6 bước trên ảnh mẫu sao chép vào thư mục dữ liệu, tự chuyển sau nhả chuột, "Bỏ qua bước"/"Thoát tour", usability trung vị ≤ 3 phút (AC-U07-11).
- `TC-E2E-ONB-006`: Lớp phủ tour ở 1366×768 và 1920×1080 @200 % DPI không che mục tiêu, mục tiêu bấm được, tương phản viền ≥ 3:1 (AC-U07-13).
- `TC-E2E-ONB-007`: Wizard/tour/coach mark điều khiển hoàn toàn bằng bàn phím + NVDA + axe 0 vi phạm nghiêm trọng (AC-U07-15).
- `TC-E2E-ONB-008`: Hoàn tất wizard + tour qua proxy ghi mạng: 0 kết nối mạng, 0 đường dẫn người dùng trong log (AC-U07-16).

### C3. SPEC-U08 — Hàng loạt & hàng đợi (CHG-0065)
- `TC-E2E-BAT-001`: Hộp xác nhận khi đồng bộ nhóm `liquify` (Hủy giữ nguyên; Đồng ý áp ảnh 1 mặt và báo ảnh bỏ qua) (AC-U08-06).
- `TC-E2E-BAT-002`: Đổi ảnh chủ trong tập chọn 20 ảnh bằng `Alt+Click`/phím mà không mất lựa chọn, viền nổi bật + NVDA đọc "ảnh chủ" (AC-U08-08).
- `TC-E2E-BAT-003`: Ở v1 (cờ `batch-face-group` tắt), không có mục "Nhóm theo người" trong menu/panel và các tính năng U08 khác chạy bình thường (AC-U08-09).
- `TC-E2E-BAT-004`: *(Hoãn v1.x)* Luồng đồng ý nhóm theo người (Từ chối không tạo dữ liệu; Đồng ý chạy hoàn toàn offline) (AC-U08-10).
- `TC-E2E-BAT-005`: Hàng đợi SCR-07: xếp 3 lô xuất + 1 đồng bộ (đồng bộ chạy ngay), đổi thứ tự job `queued`, thanh trạng thái hiển thị số job (AC-U08-15).
- `TC-E2E-BAT-006`: Khôi phục hàng đợi sau crash: mở lại hiện hộp "Còn N tác vụ chưa xong", không tự chạy; Tiếp tục xuất nốt phần còn lại giữ đúng `{seq}` (AC-U08-17).
- `TC-E2E-BAT-007`: Điều hướng bàn phím + NVDA + axe (vi/en) cho chép/dán/đồng bộ và hàng đợi (AC-U08-19).
- `TC-E2E-BAT-008`: Luồng khớp phơi sáng/WB (`batch_match`) trên UI kèm báo cáo `skipped[]` và nút Hoàn tác lô (AC-U08-22).
