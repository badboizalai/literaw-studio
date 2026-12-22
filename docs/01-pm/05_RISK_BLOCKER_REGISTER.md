# 05 — Risk & Blocker Register

Thang điểm: Xác suất (P) 1–5 × Tác động (I) 1–5 = Mức (≥15 Cao 🔴, 8–14 TB 🟠, ≤7 Thấp 🟢). Review mỗi sprint planning.

## 1. Rủi ro (RISK)
| ID | Rủi ro | P | I | Mức | Giảm thiểu | Owner | Trigger |
|---|---|---|---|---|---|---|---|
| RISK-001 | Build LibRaw (C++) cho MSVC khi cross-compile từ WSL thất bại / không ổn định — **2026-12-16: spike F01 Go** (route B build 145 s trên windows-latest, 10/10 file, 0 khác biệt Win↔Linux; còn: Legal SQ5, đóng gói 3 DLL) | 2 | 4 | 🟡8 | Release build trên GitHub Actions windows-latest + vcpkg; WSL chỉ dev; dự phòng `rawler` thuần Rust | TL | Spike S0 fail |
| RISK-002 | wgpu trong Tauri webview: đưa frame preview lên UI chậm (copy CPU) — **2026-12-19: spike F02 xong** (ADR-012 accepted 2026-12-19): C1/C2 E2E p95 171–175 ms trên M-A (trượt); B ring 3 slot 0 lỗi/300 khung, chặng đo được trong ngân sách, E2E chưa đo; Mode A không vẽ đè DOM được | 4 | 4 | 🔴16 | MVP = Mode B (SharedBuffer) + fallback C3 (`Channel` thô); đo B/C3 E2E trên M-B/M-C qua host Tauri trước khi đóng IMP-UI-003; trượt → ½ res khi kéo (luật 3) → CHG Mode A (luật 4) | TL/FE | Latency > 33ms |
| RISK-003 | Fuji X-Trans demosaic chậm/chất lượng kém (worm artifact) | 3 | 4 | 🟠12 | Markesteijn GPU; thử X-veon (ONNX); test bộ RAF riêng | IMG | |
| RISK-004 | Model AI không có license thương mại phù hợp | 3 | 5 | 🔴15 | Model license gate; ưu tiên MIT/Apache; tự train model nhỏ trên dataset có quyền | AI | |
| RISK-005 | DirectML không ổn định trên GPU/driver cũ — **2026-12-20: spike F03 xong** (`SPEC-F03/report.md`, ADR-013): 0 crash/NaN trên RTX 5070 Ti + AMD iGPU (Win11), fallback GPU→CPU đã chứng minh (force-fail, WARP `C0262002`); fp16 DML trượt parity trên cả 2 hãng → chặn fp16; DirectML bảo trì (ORT-DML dừng 1.24.4); Intel iGPU / GTX 1650 / Win10 chưa đo (BLK-007) | 3 | 3 | 🟠9 | CPU fallback (O3 fp32, mặc định tới khi V-Q8 xong), fp32-only trên DML, blocklist driver (hiện rỗng), test matrix GPU; lối thoát dài hạn: WinML Path B (Windows App SDK) | AI/QA | Crash/NaN trên M-I/M-B/M-10 |
| RISK-006 | "Đẹp" mang tính chủ quan → preset/retouch không được thị trường chấp nhận | 4 | 4 | 🔴16 | Context profiles + Amount + A/B test với beta; khảo sát ≥150 photographer; Trend Curator | PO/IMG | SUS/NPS thấp |
| RISK-007 | Retouch quá đà → da nhựa/méo mặt, gây phản cảm | 3 | 4 | 🟠12 | Beauty guardrails, mặc định nhẹ, cảnh báo | AI | |
| RISK-008 | Hiệu năng không đạt NFR trên máy 8GB/iGPU | 3 | 4 | 🟠12 | Preview pyramid, tile, giới hạn cache, đo sớm từ S2 | TL | |
| RISK-009 | Hiệu chỉnh màu sai so với kỳ vọng "giống Lightroom" | 3 | 3 | 🟠9 | Golden test, black-box so sánh (REA-02), profile tương thích | IMG | |
| RISK-010 | SmartScreen cảnh báo installer chưa có uy tín | 4 | 3 | 🟠12 | Ký code (Azure Trusted Signing/EV), phát hành dần để tích uy tín | QA | |
| RISK-011 | Phạm vi phình (scope creep) do nhiều trend mới | 4 | 3 | 🟠12 | Change control, trend pack cập nhật qua preset (không cần code) | PM | |
| RISK-012 | Vi phạm pháp lý khi reverse engineering phần mềm bên thứ ba | 2 | 5 | 🟠10 | Playbook REA + clean-room + Legal duyệt (`06-research/10_REA...`) | PM/Legal | |
| RISK-013 | Luật BVDLCN VN (hiệu lực 2026) với dữ liệu khuôn mặt | 2 | 4 | 🟢8 | Xử lý local, telemetry opt-in không chứa ảnh, tư vấn luật | PM | |
| RISK-014 | Thiếu nhân sự Rust/GPU/color science | 3 | 4 | 🟠12 | Tuyển sớm, tư vấn bán thời gian, tài liệu onboarding | PM | |
| RISK-015 | Camera mới (RAW format mới) không đọc được | 3 | 3 | 🟠9 | Cập nhật LibRaw theo quý; DNG converter fallback | TL | |
| RISK-016 | Crack/phân phối lậu | 4 | 2 | 🟠8 | License offline ed25519, giá hợp lý, giá trị qua preset pack cập nhật | PO | |
| RISK-017 | Dữ liệu trend từ social khó thu thập hợp lệ (login wall, ToS) | 5 | 3 | 🔴15 | Trend Curator thủ công, API chính thức, phỏng vấn; không scrape trái ToS | TC | |
| RISK-018 | Thuật toán có thể vướng bằng sáng chế (guided filter, dark-channel dehaze, local Laplacian…) | 2 | 4 | 🟢8 | Rà soát FTO với luật sư trước Beta; thuật toán thay thế sau trait chung (DEC-040) | PM/Legal | |

## 2. Blocker hiện tại (BLK)
| ID | Blocker | Ảnh hưởng | Hành động | Owner | Trạng thái |
|---|---|---|---|---|---|
| BLK-001 | Môi trường research cloud chặn domain VN/CN (cellphones, tinhte, zhihu, bilibili…) | Không đọc được thông số preset gốc | Đã thêm 10 domain vào allowlist (2026-12-16); 小红书/抖音/TikTok/FB vẫn cần đăng nhập → thu thập thủ công | PM | Đang xử lý |
| BLK-002 | Chưa có bộ ảnh RAW test có quyền sử dụng (đa hãng, đa tông da châu Á) | Không chạy được golden test/kiểm chứng preset | Lấy CC0 từ raw.pixls.us (xác minh license) + buổi chụp riêng có model release | QA | Mở |
| BLK-003 | Chưa chốt tên thương mại + domain | Branding, installer, ký code | PO quyết định trước S9 | PO | Mở |
| BLK-004 | Chưa có chứng chỉ ký code | Release beta | Đăng ký Azure Trusted Signing (cần xác minh danh tính doanh nghiệp/cá nhân) | QA | Mở |
| BLK-005 | Chưa có ý kiến luật sư về reverse engineering & BVDLCN | Hạn chế dùng REA trên phần mềm bên thứ ba | Thuê tư vấn 1 buổi | PM | Mở |
| BLK-006 | Chưa tuyển đủ vai trò (Color Scientist, AI Eng) | Trễ P1/P3 | Tuyển/hợp đồng | PM | Mở |
| BLK-008 | [Hướng giải: Track A MediaPipe Selfie Multiclass + Face Landmarker, xem 13-open-source/02 §8.4] Trọng số BiSeNet face parsing phổ biến train trên CelebAMask-HQ (dataset chỉ cho nghiên cứu phi thương mại) → không dùng thương mại được | Mask da/mắt/môi (retouch cốt lõi) | Tìm model/dataset license thương mại (vd. MediaPipe segmentation Apache-2.0, hoặc tự gán nhãn dataset ảnh người Á có model release + train BiSeNet); Legal xác nhận. **2026-12-20 (spike F03):** chuyển đổi Track A khả thi — 3 model TFLite→ONNX opset 17, 0 op tùy biến, parity fp32 NME ≤ 7,4e-7 IOD / IoU ≥ 0,99994; còn: văn bản license weights Selfie Multiclass (V-Q6, nếu không có trước M-Beta → Selfie Segmenter 2 lớp), 60 ảnh parity đa tông da, độ đúng mask người Á (SPEC-M04) | AI | **Giảm** — kỹ thuật khả thi; mở chờ Legal (V-Q6) |
| BLK-009 | Ước lượng implement ≈ 790 ngày-người vs năng lực ≈ 715 (thiếu ~10%) | Trễ GA | Dời hạng mục v1.1/v2 (~32 ngày), thuê ngoài nội dung (tooltip GIF, guide, video), hoặc +1 FE | PM | Mở |
| BLK-010 | Phương án đưa preview lên UI chưa chốt (BLK-ARCH-01) | Hiệu năng slider | Spike 3 ngày IMP-UI-002 trong S0 → ADR-012 (accepted 2026-12-19, CHG-0024): B + fallback C3 | TL | **Giảm** — ADR-012 đã chấp nhận; đóng khi G1–G3 đo trên M-B/M-C (BLK-007) |
| BLK-011 | Privacy policy draft dựa NĐ 13/2023, trong khi Luật BVDLCN 91/2025/QH15 hiệu lực 01/01/2026 + NĐ 356/2025 (theo `12-concepts-standards/02_STANDARDS_CATALOG.md`) | Pháp lý phát hành | Cập nhật `11-legal/02_PRIVACY_POLICY_DRAFT.md`, luật sư xác nhận | PM | Mở |
| BLK-012 | Chưa có model inpainting license thương mại sạch (LaMa/MI-GAN: dataset Places2 phi thương mại; FFHQ/CelebA RED) | AI Remove (M06), FR-075 | SPEC-M06 | Legal + AI Lead | Mở — 1.0 dùng Remove cổ điển (DEC-064); chờ văn bản Legal hoặc Track B |
| BLK-ARCH-01 | Bí danh của BLK-010 (preview qua WebView2 SharedBuffer chưa chứng minh) | xem BLK-010 | SPEC-F02 | TL | Mở |
| BLK-ARCH-02 | Build LibRaw cho MSVC + bindgen chưa chứng minh (RISK-001) | Đường găng P01 | SPEC-F01 | TL | **Đóng 2026-12-16** (ADR-011, chờ duyệt) |
| BLK-007 | Chưa có máy test GPU đa cấu hình | Test perf/compat | Mua/thuê 4 máy | PM | Mở |
