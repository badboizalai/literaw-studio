# 05 — Tiêu chí chấp nhận MVP, Definition of Done & Exit criteria

| Mục | Nội dung |
|---|---|
| Mục đích | Định nghĩa "xong" (DoD) cho story/feature/sprint, tiêu chí chấp nhận MVP, tiêu chí thoát cho Beta và 1.0 |
| Phạm vi | Toàn bộ yêu cầu gắn nhãn Release = MVP trong SRS và NFR mức M |
| Chủ sở hữu | BA/Product + QA + PM |
| Trạng thái | Draft v0.1 |
| Liên kết liên quan | 01_SRS_FUNCTIONAL.md, 02_NFR.md, 04_RTM.md, ../02-ba/03_USER_STORIES.md, ../08-qa/, ../10-release-ops/ |

## 1. Định nghĩa phát hành
| Mốc | Ý nghĩa | Thời điểm (theo timeline 24 tuần) |
|---|---|---|
| MVP (Alpha nội bộ) | Hoàn thiện pipeline RAW + develop + preset + retouch mịn da high-pass + export + i18n + tooltip/guide cơ bản; chạy được trên 3 GPU tier | Cuối Phase 3–4 (≈ tuần 14–16) |
| Closed Beta | MVP + nội dung v1 chọn lọc (AI mask, blemish, liquify, trend pack), 30–50 photographer VN | Phase 6 (≈ tuần 19–21) |
| 1.0 | Beta đạt exit criteria; đóng gói NSIS ký số; tài liệu và license | Phase 7 (≈ tuần 24) |

## 2. Definition of Done (DoD)
### 2.1 DoD cho User Story
- [ ] Mã nguồn qua review ≥ 1 người; CI xanh (`cargo fmt`, `clippy -D warnings`, `cargo test`, `svelte-check`, ESLint).
- [ ] Mọi acceptance criteria G/W/T của US đã có test tự động tương ứng hoặc test thủ công có ghi chép.
- [ ] Unit test cho logic mới (Rust/TS); shader/logic màu có golden test (ΔE2000 hoặc SSIM) khi áp dụng.
- [ ] Không có chuỗi hardcode; key vi + en đầy đủ gồm `.label`, `.tooltip.short`, `.tooltip.long`, `.guide` (nếu là control).
- [ ] Bài hướng dẫn (guide) tối thiểu cho tool Tier 1–2; F1 mở đúng bài.
- [ ] Phím tắt và truy cập bàn phím hoạt động; focus ring rõ.
- [ ] Hoàn tác/redo hoạt động; thay đổi được ghi trong History và sidecar.
- [ ] Hiệu năng: không làm vượt ngưỡng NFR liên quan (đo bằng criterion/PERF).
- [ ] Không rò rỉ bộ nhớ trong soak test ngắn (10 phút).
- [ ] Cập nhật RTM (ID test) và tài liệu ADR nếu có quyết định kiến trúc.
- [ ] Product owner (BA) nghiệm thu trên bản build CI.

### 2.2 DoD cho Sprint
- [ ] Tất cả US cam kết đạt DoD hoặc chuyển sprint sau có lý do.
- [ ] Bản build `.exe` (hoặc portable zip) tạo từ CI trên `windows-latest`, cài thử trên VM sạch.
- [ ] Chạy smoke test E2E (mở RAW → chỉnh → xuất) trên Tier B.
- [ ] Release notes nội bộ; backlog được tinh chỉnh.
- [ ] Benchmark hiệu năng ghi vào báo cáo xu hướng (so với sprint trước ≤ −10%).

### 2.3 DoD cho Release (MVP/Beta/1.0)
Xem mục 3–5.

## 3. Tiêu chí chấp nhận MVP (Acceptance — Feature complete)
### 3.1 Chức năng (tất cả FR có Release = MVP và ưu tiên M phải đạt; S nên đạt)
| ID | Tiêu chí | Cách kiểm | FR/NFR |
|---|---|---|---|
| AC-MVP-01 | Mở, duyệt và chỉnh RAW của ≥ 4 hãng (Fuji RAF X-Trans, Sony ARW, Canon CR3, Nikon NEF) + DNG + JPEG/TIFF/PNG | Bộ 200 file test, ≥ 95% mở được | FR-001…FR-010 |
| AC-MVP-02 | Develop Basic, Curve, HSL 8 kênh, Color Grading, Profile/LUT .cube hoạt động và lưu sidecar | Test E2E + golden | FR-021…FR-049 (Develop, Curve, HSL, Grading, Profile/LUT) |
| AC-MVP-03 | Masking: brush, linear, radial, range (luminance/color), kết hợp Add/Subtract/Intersect | Test E2E | FR-061…FR-072 |
| AC-MVP-04 | Heal/Clone và mịn da High-pass (3 mức, giữ texture) hoạt động | Golden + usability | FR-073…FR-088 |
| AC-MVP-05 | Preset JSON + import .xmp + Amount 0–200 + hover preview | Test integration + golden | FR-118…FR-127 |
| AC-MVP-06 | Copy/Paste/Sync, hàng đợi nền; export JPEG/TIFF/PNG, đặt tên, ICC | Integration + PERF | FR-133…FR-149 |
| AC-MVP-07 | Undo/Redo, History, Snapshot, autosave sidecar nguyên tử | Fault-injection | FR-150…FR-155 |
| AC-MVP-08 | i18n vi↔en runtime, lint CI chặn hardcode | E2E + CI | FR-156…FR-163 |
| AC-MVP-09 | Tooltip ngắn+dài cho 100% control Tier 1–2; sổ hướng dẫn ≥ 40 bài offline; F1 theo ngữ cảnh | Script đối chiếu keys | FR-164…FR-175 |
| AC-MVP-10 | Onboarding tour, ảnh mẫu, chọn trình độ → tầng UI | Usability | FR-172…FR-175 |
| AC-MVP-11 | Cài đặt: GPU, cache, theme, cỡ chữ | E2E | FR-176…FR-182 |
| AC-MVP-12 | License trial + kích hoạt online/offline (có thể dùng backend giả lập) | Integration | FR-183…FR-187 |
| AC-MVP-13 | Crash report/telemetry opt-in, gói chẩn đoán | Integration | FR-193…FR-196 |

### 3.2 Phi chức năng (MVP bắt buộc đạt trên Tier B, đo p95)
| ID | Tiêu chí | Ngưỡng | NFR |
|---|---|---|---|
| AC-MVP-N01 | Mở RAW 24MP đến preview | < 1,5 s | NFR-001 |
| AC-MVP-N02 | Mở RAW 61MP | < 2,5 s | NFR-002 |
| AC-MVP-N03 | Độ trễ slider | ≤ 33 ms | NFR-004 |
| AC-MVP-N04 | RAM idle | < 400 MB | NFR-015 |
| AC-MVP-N05 | RAM edit 61MP | < 2,5 GB | NFR-017 |
| AC-MVP-N06 | Export 100×24MP JPEG | ≤ 6 phút | NFR-006 |
| AC-MVP-N07 | Khởi động | < 3 s | NFR-009 |
| AC-MVP-N08 | Không mất dữ liệu (fault injection 100 lần) | 0 lỗi | NFR-029, NFR-030 |
| AC-MVP-N09 | ΔE2000 trung bình vs tham chiếu | vn_neutral: mean ≤ 3.0, max ≤ 6.0 (camera_matrix báo cáo ≤ 4.0 / ≤ 9.0) | NFR-035 |
| AC-MVP-N10 | Offline hoàn toàn (chặn mạng) | Mọi tính năng chỉnh ảnh chạy | NFR-046 |

### 3.3 Chất lượng
| ID | Tiêu chí |
|---|---|
| AC-MVP-Q01 | 0 lỗi mức Blocker/Critical đang mở; ≤ 10 lỗi Major (có workaround) |
| AC-MVP-Q02 | Độ phủ test core ≥ 80% (NFR mnt.cov) |
| AC-MVP-Q03 | Fuzz LibRaw/parsers 24 giờ không crash |
| AC-MVP-Q04 | Cài đặt/gỡ cài đặt sạch trên Windows 10 22H2 và Windows 11 (VM) |
| AC-MVP-Q05 | Không có phụ thuộc lỗ hổng mức cao (cargo-audit) |
| AC-MVP-Q06 | License kiểm tra: mọi model/thư viện bên thứ ba có file NOTICE |

## 4. Exit criteria — Closed Beta (trước khi mở cho 30–50 người)
| ID | Tiêu chí | Ngưỡng |
|---|---|---|
| EX-BETA-01 | MVP AC đạt 100% mục M | Có biên bản nghiệm thu |
| EX-BETA-02 | v1 chọn lọc đã có: AI mask (subject/skin parts), Auto blemish có duyệt, liquify mặt cơ bản, ≥ 20 preset trend (gắn nhãn "Thử nghiệm" nếu chưa kiểm chứng) | Danh sách xác nhận |
| EX-BETA-03 | Crash-free sessions nội bộ (dogfood 2 tuần) | ≥ 99% |
| EX-BETA-04 | Installer ký số, kênh update beta | Thử nghiệm thành công |
| EX-BETA-05 | Khảo sát đầu vào + kênh phản hồi (form, group) | Sẵn sàng |
| EX-BETA-06 | Tuyển đủ beta tester đại diện 6 persona (≥ 3 mỗi persona) | ≥ 30 người |
| EX-BETA-07 | Chính sách quyền riêng tư và điều khoản beta đã duyệt | Pháp lý ký |
| EX-BETA-08 | Telemetry opt-in và payload minh bạch hoạt động | Kiểm tra gói mạng |

## 5. Exit criteria — Beta → 1.0
| ID | Tiêu chí | Ngưỡng |
|---|---|---|
| EX-1.0-01 | NPS beta | ≥ 40 |
| EX-1.0-02 | Time-to-first-edit (người mới) | ≤ 3 phút (≥ 80% người thử) |
| EX-1.0-03 | Time-to-edit giảm so với quy trình LR+PS (nhóm P1/P2) | ≥ 30% (n ≥ 8) |
| EX-1.0-04 | Crash-free sessions beta | ≥ 99,5% (1.0 target 99,8% trong 30 ngày đầu) |
| EX-1.0-05 | Bugs: 0 Blocker/Critical; ≤ 5 Major có workaround | |
| EX-1.0-06 | Benchmarks NFR hiệu năng/bộ nhớ trên 3 máy Tier A/B/C | Đạt hoặc có kế hoạch chấp nhận rủi ro đã được PM ký |
| EX-1.0-07 | Golden suite (ΔE2000/SSIM) | 100% đạt, không hồi quy |
| EX-1.0-08 | Chất lượng retouch: đánh giá mù ≥ 30 người xem ảnh trước/sau; ≥ 70% đánh giá "tự nhiên" | |
| EX-1.0-09 | i18n: 100% chuỗi vi/en, screenshot review đạt, lỗi dấu = 0 | |
| EX-1.0-10 | Tài liệu: sổ hướng dẫn ≥ 80 bài (vi + en) cho tính năng 1.0, video hướng dẫn ≥ 5 | |
| EX-1.0-11 | Preset: ≥ 50 preset trend được kiểm chứng trên ≥ 5 ảnh RAW test, có bản ngữ cảnh "Hợp/Không hợp" | |
| EX-1.0-12 | Pháp lý: license bên thứ ba, model AI thương mại, quyền riêng tư (Luật 91/2025/QH15 + NĐ 356/2025) hoàn tất | Pháp lý ký |
| EX-1.0-13 | Kênh hỗ trợ (email/form/cộng đồng) và quy trình xử lý lỗi vận hành | Sẵn sàng |
| EX-1.0-14 | Installer NSIS ký số + update server + license server chạy thử (Terraform) và kế hoạch rollback | Diễn tập đạt |
| EX-1.0-15 | Kế hoạch giá, kênh bán, trang tải | PM/Marketing duyệt |

## 6. Điều kiện hoãn phát hành (Go/No-Go)
- **No-Go** nếu: mất dữ liệu ảnh/sidecar không phục hồi; crash-free < 99%; vi phạm license; lỗi bảo mật mức cao; không đạt AC-MVP-N01/N03/N04 sau 2 vòng tối ưu.
- **Go có điều kiện**: lỗi Major còn lại có workaround và ghi trong release notes; hiệu năng Tier C không cam kết.
- Quyết định bởi họp Go/No-Go (PM, BA, Tech Lead, QA, Trend Curator).

## 7. Cách đo lường dữ liệu (Metrics)
- Hiệu năng/bộ nhớ: bộ benchmark criterion + script đo WorkingSet; lưu CSV theo build.
- Crash-free: Sentry (opt-in). Khi không đủ mẫu (beta nhỏ) bổ sung báo cáo thủ công.
- Usability: ghi hình màn hình có đồng ý, đo thời gian bằng đồng hồ; mẫu n ≥ 10.
- NPS/CSAT: form 2 câu + câu hỏi mở.
