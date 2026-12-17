# 01 — Business Requirements Document (BRD)

| Mục | Nội dung |
|---|---|
| Mục đích | Xác lập vấn đề kinh doanh, mục tiêu, KPI, thị trường, mô hình kinh doanh, phạm vi và ràng buộc của LiteRAW Studio |
| Phạm vi | Toàn bộ sản phẩm LiteRAW Studio (Windows desktop) từ POC đến 1.0 và định hướng v1/v2 |
| Chủ sở hữu | BA/Product (phối hợp PM) |
| Trạng thái | Draft v0.1 |
| Liên kết liên quan | ../PROJECT_BRIEF.md, 02_PERSONAS_JOURNEYS.md, 03_USER_STORIES.md, ../03-requirements/, ../06-research/ |

## 1. Tóm tắt điều hành (Executive summary)
LiteRAW Studio là ứng dụng desktop Windows (.exe) chỉnh ảnh RAW và retouch chân dung, **nhẹ** (RAM idle < 400 MB, mở RAW < 1,5 s), **dễ dùng** (3 tầng UI, tooltip chi tiết, sổ hướng dẫn tích hợp), **đẹp chuẩn Á** (preset và retouch theo thẩm mỹ VN/CN/JP/KR, theo ngữ cảnh chụp), **mua đứt, offline-first**. UI tiếng Việt mặc định, chuyển sang English tức thì; kiến trúc sẵn sàng thêm 中文.

Sản phẩm gom ~20% tính năng của Lightroom + Photoshop + Camera Raw mà photographer dùng ~80% thời gian, cộng bộ retouch kiểu PixCake/DR5 (làm mịn da, che khuyết điểm, liquify, D&B) và thư viện preset trend.

## 2. Vấn đề kinh doanh (Problem statement)
| ID | Vấn đề | Bằng chứng | Hệ quả |
|---|---|---|---|
| PRB-01 | Subscription Adobe là rào cản lớn | Khảo sát Shotkit (657 photographer): 58% dùng Lightroom; lý do lớn nhất không dùng là subscription (56%) (xem 06-research/01) | Freelancer, ảnh viện nhỏ muốn mua đứt |
| PRB-02 | Lightroom/Photoshop nặng, chậm trên máy tầm trung | Lightroom Classic thường dùng vài GB RAM; catalog nặng (06-research/00) | Photographer VN dùng laptop 8–16 GB RAM bị giật |
| PRB-03 | Quy trình bị chia cắt: LR (màu) → PS (retouch) → công cụ khác (liquify, mịn da) | Quy trình chuẩn (06-research/01, 02) | Mất thời gian, dễ lỗi, tốn license nhiều ứng dụng |
| PRB-04 | Công cụ retouch mạnh (PixCake, DR5, Retouch4me) hoặc bằng tiếng Trung, hoặc crack không an toàn, hoặc đắt | 06-research/03 | Ảnh viện VN dùng bản crack có rủi ro mã độc/pháp lý |
| PRB-05 | Không có app giao diện/tooltip/hướng dẫn tiếng Việt chuẩn thuật ngữ | Khảo sát tìm kiếm VN: tài liệu rời rạc (06-research/07) | Người mới khó học, dùng sai |
| PRB-06 | Preset/trend VN-Á chưa được "đóng gói" theo ngữ cảnh (kỷ yếu, cổ phục, cưới) cùng guardrail làm đẹp tự nhiên | 06-research/05, 07 | Người dùng tự mò công thức, kết quả không ổn định |
| PRB-07 | Xử lý hàng loạt cho ảnh viện cần nhóm theo người, retouch batch | PixCake (06-research/03) | Studio mất nhiều giờ retouch thủ công |

## 3. Mục tiêu kinh doanh (Business goals) & KPI
| ID | Mục tiêu | KPI / Chỉ số thành công | Mục tiêu 1.0 | Cách đo | Thời điểm |
|---|---|---|---|---|---|
| BG-01 | Nhẹ & nhanh hơn đối thủ | RAM idle | < 400 MB | Perf test (NFR mem.idle) | Mỗi release |
| BG-01a | | RAM chỉnh 61MP | < 2,5 GB | NFR mem.edit61 | Mỗi release |
| BG-01b | | Mở RAW 24MP đến preview | < 1,5 s (p95) | NFR perf.open24 | Mỗi release |
| BG-01c | | Độ trễ slider | ≤ 33 ms | NFR perf.slider | Mỗi release |
| BG-02 | Rút ngắn thời gian chỉnh | Time-to-edit (mở ảnh → ảnh xuất đạt chuẩn) trung bình/ảnh | Giảm ≥ 30% so với quy trình LR+PS của cùng người dùng | Usability test n ≥ 12 + telemetry opt-in | Beta, 1.0 |
| BG-02a | | Time-to-first-edit của người mới (mở app → xuất ảnh đầu tiên) | ≤ 3 phút | Usability test | Beta |
| BG-03 | Người dùng hài lòng | NPS closed beta | ≥ 40 (beta), ≥ 50 (6 tháng sau 1.0) | Khảo sát in-app/Google Form | Beta, 1.0+6m |
| BG-03a | | CSAT tính năng retouch | ≥ 4,2/5 | Khảo sát | Beta |
| BG-04 | Chuyển đổi thương mại | Trial → paid | ≥ 8% (3 tháng đầu), ≥ 12% (12 tháng) | Telemetry license (opt-in) + dữ liệu bán hàng | 1.0+ |
| BG-04a | | Số license bán | 1.000 (6 tháng sau 1.0) — giả định, cần xác nhận với PM/Marketing | Hệ thống license | 1.0+6m |
| BG-04b | | Doanh thu preset pack (v2 marketplace) | ≥ 15% tổng doanh thu | Doanh số | v2 |
| BG-05 | Chất lượng/ổn định | Crash-free sessions | ≥ 99,5% (beta), ≥ 99,8% (1.0) | Sentry | Beta, 1.0 |
| BG-06 | Đón nhận thẩm mỹ | Tỉ lệ người dùng dùng ≥ 1 preset trend/tuần | ≥ 60% | Telemetry opt-in | 1.0+3m |
| BG-07 | Dễ học | % control có tooltip ngắn + dài; % bài hướng dẫn mở từ F1 | 100% / ≥ 90% | Script đối chiếu keys | MVP |
| BG-08 | Cộng đồng/Chuyển đổi từ LR | % người dùng beta import ≥ 1 preset .xmp | ≥ 50% | Telemetry opt-in/khảo sát | Beta |

> Các con số KPI là **mục tiêu đề xuất**, cần PM/Stakeholder phê duyệt; mục BG-04 phụ thuộc chiến lược giá/tiếp thị chưa chốt (xem mục 12 Giả định).

## 4. Thị trường & đối thủ
### 4.1 Phân khúc mục tiêu
- Photographer chuyên nghiệp và bán chuyên tại Việt Nam (cưới, kỷ yếu, studio/ảnh viện, chân dung, du lịch/đường phố, creator).
- Mở rộng: photographer châu Á (CN/JP/KR/TH/ID) ở giai đoạn sau với 中文 và các preset theo khu vực.
- Không nhắm: doanh nghiệp quản lý tài sản số (DAM) quy mô lớn, in ấn chuyên nghiệp, video.

### 4.2 Bảng đối thủ
| Sản phẩm | Mô hình giá | Điểm mạnh | Điểm yếu | Cơ hội cho LiteRAW |
|---|---|---|---|---|
| Adobe Lightroom / Classic | Subscription (~$9.99+/tháng) | Hệ sinh thái, AI mask, preset khổng lồ, 58% thị phần người khảo sát (Shotkit) | Subscription, nặng, catalog, không có retouch sâu (cần PS), UI không tối ưu cho Việt | Mua đứt, nhẹ, đọc .xmp, retouch tích hợp |
| Capture One | Subscription/Perpetual đắt | Màu rất tốt, tether, Fuji tốt | Giá cao, đường cong học, ít retouch thẩm mỹ châu Á | Thân thiện, giá phải chăng, tiếng Việt |
| PixCake (像素蛋糕) | Subscription ~198–238 NDT/năm | AI batch, nhóm theo người, mịn da neutral-gray, liquify | Chủ yếu tiếng Trung; hạn chế RAW grading; phụ thuộc tài khoản/dịch vụ | Việt hóa, preset VN, offline, mua đứt |
| Luminar Neo | Perpetual/Subscription | AI nhiều, dễ dùng | Hiệu năng không ổn định, ít RAW chuyên sâu, ít Fuji X-Trans tốt | Chất lượng RAW và độ ổn định |
| darktable | Miễn phí (GPL) | Mạnh, module nhiều, tùy biến | UI phức tạp, đường cong học dốc, ít retouch AI/ít đồng bộ thẩm mỹ Á | UX đơn giản, 3 tầng, retouch sẵn |
| RapidRAW (open-source) | Miễn phí | Nhẹ, GPU-based, kiến trúc hiện đại | Còn mới, ít tính năng retouch/ngữ cảnh, không hỗ trợ tiếng Việt chuẩn | Hoàn thiện thị hiếu Á + help tiếng Việt |
| Meitu (美图秀秀) / Xingtu (醒图) | Freemium mobile | Chuẩn thẩm mỹ đại chúng, 1 chạm | Mobile, không RAW, nặng quảng cáo/cloud, lạm dụng làm đẹp | Mức chỉnh tự nhiên trên desktop + RAW |
| DR5 / Retouch4me / Portraiture | Plugin PS (trả phí hoặc crack) | Retouch chuyên nghiệp, hiệu quả | Cần Photoshop, đắt/crack không an toàn | Tích hợp sẵn, hợp pháp, giá thấp |

> Số liệu thị phần/giá ở trên lấy từ research (06-research/01, 03) và cần cập nhật định kỳ bởi Trend Curator/Marketing; các số liệu giá có thể thay đổi.

### 4.3 Định vị (Positioning)
"Ứng dụng chỉnh ảnh RAW & retouch **nhẹ, đẹp chuẩn Á, nói tiếng Việt**, mua một lần dùng mãi" — khác biệt: (1) tiếng Việt chuẩn + hướng dẫn tích hợp; (2) preset/profile theo ngữ cảnh chụp (kỷ yếu, cổ phục, cưới) + guardrail "đẹp tự nhiên"; (3) nhẹ và offline; (4) import .xmp để chuyển đổi dễ.

## 5. Mô hình kinh doanh
| Hạng mục | Mô tả | Ghi chú |
|---|---|---|
| License vĩnh viễn (one-time) | Mua đứt cho 1 người dùng, tối đa 2 máy | Giá đề xuất sẽ chốt sau khảo sát (giả định khoảng 1,2–2,5 triệu VND; cần xác nhận) |
| Cập nhật | Cập nhật nhỏ (bugfix) miễn phí vĩnh viễn trong major; major mới có giá nâng cấp ưu đãi | Cần xác nhận với PM/Legal |
| Dùng thử | 14 ngày đầy đủ tính năng | FR lic.trial |
| Preset pack (tùy chọn) | Pack trend theo mùa (Tết, kỷ yếu, cưới) bán lẻ; một số pack miễn phí kèm app | v1 pack nội bộ; v2 marketplace |
| Ưu đãi | Student/giáo viên, studio multi-seat (≥ 5) | Giai đoạn sau |
| Hạ tầng | Dịch vụ phụ trợ nhẹ (license, update, crash) — chi phí dự kiến thấp (Cloudflare R2/Worker) | Terraform (xem 09-devops) |
| Không làm | Subscription bắt buộc, upload ảnh lên cloud, quảng cáo | Cam kết thương hiệu |

## 6. Phạm vi (Scope)
### 6.1 Trong phạm vi (In scope)
- Duyệt thư mục (không catalog), sao/cờ/nhãn, cull cơ bản; sidecar `.literaw.json`.
- Develop RAW: Basic, Tone Curve, HSL/Color Mixer, Color Grading, Profile/LUT, Detail, Optics, Geometry.
- Masking: brush, gradient, range, AI (subject/sky/person parts) — v1.
- Retouch: heal/clone/remove, mịn da (high-pass, neutral gray, frequency separation, AI), blemish, D&B, mắt/răng/môi, liquify mặt (v1), body (v2).
- Effects: grain, vignette, glow, halation, light rays, light leak (v1), lens blur (v2).
- Preset (.json, import .xmp, .cube LUT, Amount 0–200), Context profile & guardrail.
- Batch/sync/nhóm theo người; Export (JPEG/TIFF/PNG/WebP/HEIF), preset export, đặt tên.
- i18n vi/en (zh sẵn kiến trúc), tooltip hai tầng, sổ hướng dẫn, onboarding.
- License offline, auto-update, crash report/telemetry opt-in, đóng gói NSIS.

### 6.2 Ngoài phạm vi (Out of scope)
- Catalog/Library nặng, bản đồ, in ấn, book, slideshow (đã bỏ để giữ nhẹ).
- Video, HDR/Pano merge, tethering, pixel-shift (v2+ hoặc không làm).
- Ứng dụng macOS/Linux/mobile (không ở 1.0; kiến trúc Rust/Tauri cho phép cân nhắc sau).
- Cloud sync, tài khoản người dùng bắt buộc, chia sẻ xã hội.
- Marketplace đầy đủ (v2).
- Sao chép code/model/binary từ phần mềm crack hoặc thương mại khác.

## 7. Giả định (Assumptions)
| ID | Giả định | Rủi ro nếu sai |
|---|---|---|
| ASM-01 | LibRaw hỗ trợ đủ body Fuji/Sony/Canon/Nikon phổ biến năm 2026 | Phải dùng rawler hoặc bổ sung profile |
| ASM-02 | Model AI có license thương mại (BiSeNet, MediaPipe, LaMa…) đủ chất lượng | Phải tự huấn luyện hoặc đổi model |
| ASM-03 | Photographer VN sẵn sàng trả mua đứt ở mức giá đề xuất | Giá/Mô hình phải điều chỉnh |
| ASM-04 | Phần lớn người dùng có GPU DX12 (kể cả iGPU Intel/AMD) | Phải tăng đầu tư đường CPU fallback |
| ASM-05 | Có thể thu thập ≥ 30 beta tester VN (ưu tiên đa dạng 6 persona) | Thiếu dữ liệu đánh giá |
| ASM-06 | Trend Curator duy trì ≥ 50 preset trend, xác minh trên ≥ 5 ảnh RAW test | Chất lượng preset không đều |
| ASM-07 | Windows build qua GitHub Actions (windows-latest) ổn định | Phải có runner dự phòng |
| ASM-08 | Dữ liệu trend VN hiện **chưa được kiểm chứng đầy đủ** (xem 06-research/07) | Preset có thể lệch gu thực tế → cần vòng phản hồi beta |

## 8. Ràng buộc (Constraints)
| ID | Loại | Ràng buộc |
|---|---|---|
| CON-01 | Công nghệ | Rust + wgpu + Tauri v2 + Svelte 5 (đã chốt, PROJECT_BRIEF) |
| CON-02 | Pháp lý | Chỉ dùng model/thư viện có license thương mại; không dùng nguồn crack; LibRaw (LGPL/CDDL) cần tuân thủ liên kết động |
| CON-03 | Dữ liệu | Offline-first; ảnh không rời máy; telemetry opt-in |
| CON-04 | Thời gian | ~24 tuần (6 tháng), sprint 2 tuần |
| CON-05 | Nhân sự | Team 7 vai trò, có thể kiêm nhiệm |
| CON-06 | Nền tảng | Windows 10 22H2+/11, build trên WSL + GitHub Actions |
| CON-07 | Ngôn ngữ | UI vi mặc định, en chuyển tức thì, không hardcode chuỗi |
| CON-08 | Hiệu năng | Đạt chỉ tiêu NFR trên GPU Tier B |

## 9. Các bên liên quan (Stakeholders)
| Bên liên quan | Vai trò | Mối quan tâm | Mức ảnh hưởng |
|---|---|---|---|
| Product Owner / BA | Chủ sản phẩm | Giá trị người dùng, phạm vi, ưu tiên | Cao |
| PM | Quản lý dự án | Tiến độ, rủi ro, ngân sách | Cao |
| Tech Lead/Core | Kiến trúc | Hiệu năng, chất lượng code | Cao |
| Imaging/Color Scientist | Chất lượng màu | ΔE, profile, preset | Cao |
| AI/Retouch Engineer | Retouch AI | Chất lượng mịn da, mask | Cao |
| Frontend/UX Engineer | UI/UX | Dễ dùng, tooltip, i18n | Cao |
| QA/Release | Chất lượng | Test, golden, installer | Trung bình–Cao |
| Trend Curator | Thẩm mỹ | Preset/trend VN-Á | Trung bình |
| Người dùng (6 persona) | Khách hàng | Hiệu quả công việc, giá | Cao |
| Beta tester (30–50) | Phản hồi | Lỗi, NPS | Trung bình |
| Cộng đồng nhiếp ảnh VN (nhóm Facebook, Tinhte) | Kênh phân phối | Uy tín, đánh giá | Trung bình |
| Pháp lý/Tuân thủ | Rủi ro license/dữ liệu | Luật 91/2025/QH15 + NĐ 356/2025, license model | Trung bình |
| Nhà cung cấp hạ tầng (Cloudflare, Sentry, GitHub) | Dịch vụ | Chi phí/uptime | Thấp |

## 10. Yêu cầu kinh doanh cấp cao (BR-level)
| ID | Yêu cầu kinh doanh | Liên kết |
|---|---|---|
| BREQ-01 | Người dùng chỉnh và xuất ảnh RAW chất lượng chuyên nghiệp mà không cần Lightroom/Photoshop | EP-01..EP-09 |
| BREQ-02 | Người mới tạo ra ảnh đẹp trong ≤ 3 phút nhờ One-click, preset, tooltip | EP-11, EP-03 |
| BREQ-03 | Retouch chân dung chuẩn thẩm mỹ châu Á nhưng giữ "tự nhiên" | EP-05..EP-06, BR guardrail |
| BREQ-04 | Hoạt động offline, mua đứt, thân thiện máy yếu | EP-12, EP-13 |
| BREQ-05 | UI tiếng Việt chuẩn thuật ngữ, chuyển English tức thì | EP-10 |
| BREQ-06 | Chuyển đổi dễ từ hệ preset hiện có (.xmp, .cube) | EP-03 |
| BREQ-07 | Xử lý hàng loạt hiệu quả cho studio/wedding/kỷ yếu | EP-08 |

## 11. Rủi ro kinh doanh chính (tham chiếu RISK trong 01-pm)
| ID | Rủi ro | Giảm thiểu |
|---|---|---|
| RISK-B01 | Chất lượng RAW/X-Trans kém hơn đối thủ → mất lòng tin | Golden test ΔE, ưu tiên Fuji, so sánh mù |
| RISK-B02 | Người dùng quen Lightroom không chuyển | Import .xmp, phím tắt kiểu LR, hướng dẫn chuyển đổi |
| RISK-B03 | Retouch lạm dụng gây tai tiếng | Guardrail, mặc định tự nhiên |
| RISK-B04 | Preset trend lệch gu | Vòng phản hồi beta, Trend Curator |
| RISK-B05 | Giá chưa phù hợp | Khảo sát giá trước beta, thử A/B ưu đãi |
| RISK-B06 | Vi phạm bản quyền model/preset | Quy trình license check, chỉ nguồn rõ ràng |
(Chi tiết RISK-xxx do PM quản lý trong 01-pm.)

## 12. Tiêu chí phê duyệt BRD
Đã có: mục tiêu/KPI có số, phạm vi in/out, đối thủ, mô hình giá. Cần xác nhận trước Phase 1: mức giá, KPI doanh số, chính sách cập nhật major, danh sách beta tester.
