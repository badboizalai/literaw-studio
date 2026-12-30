# 07 — Quản lý dữ liệu kiểm thử (Test Data Management) — LiteRAW Studio

- **Mục đích:** Quy định nguồn, giấy phép, quyền riêng tư, lưu trữ và vòng đời của dữ liệu test (RAW, ảnh chân dung, golden, model eval).
- **Phạm vi:** Mọi dữ liệu ảnh dùng cho test, benchmark, eval AI, demo.
- **Chủ sở hữu:** QA + Imaging Scientist + (tham vấn Legal)
- **Trạng thái:** Draft
- **Liên kết:** `04_GOLDEN_IMAGE_VISUAL_REGRESSION.md`, `03_INTEGRATION_TEST_PLAN.md`, `../11-legal`

> Lưu ý pháp lý: tài liệu này là hướng dẫn vận hành, **không phải tư vấn pháp lý**. Mọi nguồn license phải được xác minh lại tại thời điểm sử dụng và lưu bằng chứng (chụp trang, commit hash, ngày kiểm). Các mục "cần xác minh" bên dưới PHẢI được kiểm trước khi đưa dữ liệu vào repo.

---

## 1. Nguyên tắc
1. **Provenance trước hết**: mỗi file có hồ sơ nguồn + license + người duyệt trong `DATA_LICENSES.csv`.
2. **Chỉ dùng dữ liệu có quyền**: CC0/public domain, license cho phép dùng thương mại & phân phối lại, hoặc dữ liệu chính chủ có model/property release.
3. **Ảnh người = dữ liệu cá nhân nhạy cảm** (sinh trắc học khuôn mặt): cần đồng ý rõ ràng, giới hạn mục đích, quyền rút lại, tuân thủ **Luật 91/2025/QH15 + NĐ 356/2025** (bảo vệ dữ liệu cá nhân, VN) và nguyên tắc tương đương (GDPR/PDPA) khi áp dụng.
4. **Tối thiểu hóa**: dùng ít ảnh nhất đủ bao phủ; ưu tiên ảnh tổng hợp/đã crop.
5. **Tách bạch**: dữ liệu public vs private; repo công khai không chứa ảnh người thật chưa được phép công khai.
6. **Tái lập**: dữ liệu có version (`testdata-vX`), hash SHA-256 trong manifest.

## 2. Nguồn RAW mẫu

| Nguồn | Nội dung | License (cần xác minh) | Ghi chú sử dụng |
|---|---|---|---|
| **raw.pixls.us** | Kho mẫu RAW cho nhiều máy (RAF, ARW, CR3, NEF, DNG…) phục vụ LibRaw/darktable/rawspeed | **Dự án công bố mẫu dưới CC0 (public domain dedication)** — *cần verify*: đọc trang "submit"/policy hiện hành, ghi lại phiên bản và URL; mẫu do người dùng upload nên kiểm có ảnh người/watermark không | Dùng làm bộ RAW per-camera cho `03` RAW; lưu dạng `testdata/raw/<hãng>/<máy>/…` với `source_url` + ngày tải |
| **RawSamples.ch / dpreview sample galleries** | Mẫu RAW từ hãng/người đánh giá | License **khác nhau, thường không cho tái phân phối** — mặc định **KHÔNG đưa vào repo**; chỉ tải về cục bộ để test thủ công nếu điều khoản cho phép | Cần đọc điều khoản từng nguồn |
| **Mẫu của LibRaw / rawspeed / darktable test sets** | Ảnh test của dự án mã nguồn mở | Tùy repo (nhiều CC0 / dự án-specific) | Verify từng file |
| **Adobe DNG sample / mẫu từ hãng máy ảnh** | DNG tham chiếu | Thường **không** phải CC0; xem EULA | Không đưa vào repo nếu không rõ |
| **Dữ liệu tự chụp (own shoots)** | Chụp bằng máy của team (Fuji, Sony, Canon, Nikon mượn/thuê) | Team sở hữu bản quyền (hợp đồng nội bộ chuyển quyền) | Ưu tiên cho cảnh phức tạp, chart |
| **Ảnh tổng hợp/Chart** | ColorChecker số hóa, siemens star, gradient — tự tạo bằng script | Tự tạo → tự do | Dùng nhiều nhất cho golden toán học |
| **Dataset học thuật AI** (CelebAMask-HQ, FFHQ, MediaPipe…) | Eval face parsing | **Thường chỉ phi thương mại / điều khoản riêng** | **Không dùng để phân phối**; nếu chỉ dùng nội bộ để eval cần xác minh điều khoản; ưu tiên dataset tự thu thập có consent |
| **Unsplash / Pexels** | Ảnh tham khảo | License riêng (cho dùng, hạn chế phân phối lại dataset, không áp CC0) | Chỉ dùng nếu điều khoản cho phép; không đưa vào dataset phân phối |

Quy trình xác minh nguồn mới (Data Intake):
1. Người đề xuất điền `DataIntake.md` (nguồn, URL, license, số lượng, mục đích).
2. Imaging/QA kiểm tra điều khoản, lưu snapshot (PDF/Wayback) vào `testdata/_licenses/`.
3. Legal duyệt nếu license ≠ CC0/self-owned.
4. Thêm vào `DATA_LICENSES.csv` + `manifest.json`; chạy CI `data-license-check` (mọi file phải có dòng license; cấm license `NC/ND/unknown`).

Cột `DATA_LICENSES.csv`: `path, sha256, source_url, license, attribution, date_checked, checker, contains_person (Y/N), release_id, retention_until`.

## 3. Ma trận camera cần phủ (RAW)

| Hãng | Máy tối thiểu | Điểm đặc biệt |
|---|---|---|
| Fujifilm | X-T3/X-T30 II, X-T5/X-H2 (40MP), X-E4, GFX 50/100 | X-Trans IV/V, Bayer GFX, DR modes, film simulation tag |
| Sony | A7 III, A7 IV, A7R V, A6400, ZV-E10 | ARW 4/5, lossless/compressed, 61MP |
| Canon | R5, R6/R6 II, R10, 90D, 5D IV | CR3 (CRX), C-RAW, CR2 |
| Nikon | Z6 II, Z8/Z9, D750, D850 | NEF HE/HE*, lossless, NRW |
| Panasonic/Olympus | S5, G9, OM-1 | RW2, ORF |
| DNG | iPhone ProRAW, Pixel, Leica Q2, Adobe-converted | Linear DNG, lossy DNG, ForwardMatrix |

Mỗi máy cần: ảnh ánh sáng ban ngày, trong nhà, ISO cao, ngược sáng, chart (nếu có), ảnh chân dung (nếu có release).

### 3.1 Bộ dữ liệu hàng loạt (SPEC-U08, CHG-0065)
| Mã bộ | Quy mô & nội dung | Phân loại | Dùng cho |
|---|---|---|---|
| `BATCH-200` | 200 ảnh RAW 24 MP (nhiều máy trong bảng §3, có thể nhân bản có biến thể từ nguồn CC0/self-owned) | `PUBLIC`/`INTERNAL` | `TC-PERF-BAT-001`, `TC-PERF-BAT-006`, `TC-E2E-005` |
| `BATCH-MATCH-20` | 20 ảnh RAW chụp cùng buổi với phơi sáng lệch −2…+2 EV và WB lệch 3500–7500 K (cùng cảnh/ánh sáng, có vùng trung tính; nguồn CC0/self-owned) | `PUBLIC`/`INTERNAL` | `TC-INT-BAT-014`, `TC-INT-BAT-015` (FR-136, DEC-150) |

## 4. Dataset da châu Á đa dạng (cho retouch & AI eval)

### 4.1 Mục tiêu
Kiểm tra mask da, mịn da, preset (Tone kem…) và AI face parsing không thiên lệch theo tông da, tuổi, giới, kính, râu, trang điểm, ánh sáng.

### 4.2 Thiết kế mẫu
| Trục | Giá trị |
|---|---|
| Tông da | Fitzpatrick II–V và thang **Monk Skin Tone 3–7** (da sáng ngả hồng, vàng-ngà, trung tính-ngăm, ngăm Đông Nam Á) |
| Nguồn gốc | VN (Bắc/Trung/Nam), CN, JP, KR, và cộng đồng châu Á khác (Thái, Indo…) |
| Giới/tuổi | Nam/nữ/phi nhị nguyên; trẻ em (cần đồng ý phụ huynh, cân nhắc loại trừ), 18–30, 30–50, 50+ |
| Đặc điểm | Kính, râu, trang điểm đậm/nhẹ, sẹo/mụn/nám/tàn nhang, tóc nhuộm, mũ/khẩu trang |
| Ánh sáng | Ngoài trời nắng/râm, studio softbox/flash, đèn LED màu, trong nhà ấm (đèn vàng), ngược sáng |
| Bối cảnh | Ảnh viện, cưới, kỷ yếu (áo dài, áo vest), du lịch |
| Tư thế | Chính diện, nghiêng 3/4, nhỏ trong khung nhóm |

Quy mô đề xuất: **150–300 người** (tối thiểu 30 người/nhóm tông da chính) × 3–6 ảnh; chia `dev` (60%), `eval` (30% – không dùng để tinh chỉnh), `holdout` (10% – chỉ dùng trước release).

### 4.3 Nhãn
- Mask: skin, eyes, brows, lips, teeth, hair, nose, ears, neck, clothes, glasses (annotation bằng CVAT/Label Studio; kiểm 2 người, đo inter-annotator IoU >= 0.9).
- Skin tone: thang Monk + đo L*a*b* vùng má trên chart (nếu có), ghi bởi 2 người độc lập.
- Metadata: nhóm tuổi, giới (tự khai), đặc điểm, ánh sáng. **Không** ghi tên thật trong metadata; dùng `subject_id` ngẫu nhiên.

### 4.4 Nguồn thu thập
1. **Tình nguyện viên/nhân sự** chụp bởi team với **Model Release** (mục 5).
2. **Cộng tác photographer đối tác** cung cấp ảnh có release của mẫu và bản quyền (hợp đồng license rõ ràng: quyền dùng cho test/QA nội bộ, thời hạn, rút lại).
3. **Ảnh beta tester** — chỉ khi tester tự nguyện, có release từ người trong ảnh, qua form riêng (không tự động thu).
4. **Dữ liệu tổng hợp**: mặt/da tổng hợp (3D render, AI-generated có license rõ) bổ trợ cho trường hợp cực đoan; ghi nhãn "synthetic", không thay thế dữ liệu thật cho đánh giá cuối.
5. Không scrape ảnh từ mạng xã hội/internet.

### 4.5 Bias audit
Báo cáo theo nhóm: IoU/NME (AI), ΔH/ΔC vùng da khi áp preset, tỷ lệ mask lỗi; ngưỡng chênh lệch giữa nhóm <= 3 điểm % IoU; chênh ΔC da <= 1.5 giữa nhóm cho cùng preset. Kết quả lưu `reports/bias-<date>.md`; chặn release nếu vượt.

### 4.6 Bộ nhãn QA khuyết điểm (SPEC-R02, T-R02-14)
Quy định bổ sung riêng cho bộ nhãn đánh giá bộ dò/heal khuyết điểm (`SPEC-R02`, `contracts/blemish-rules.md` §8); **chỉ bổ sung ràng buộc chặt hơn, không nới lỏng bất kỳ quy định nào ở mục §1–§6**:
- **Không dùng ảnh mặt thật thiếu release kiểm thử:** mọi ảnh người thật trong bộ nhãn bắt buộc có `release_id` hợp lệ, còn hiệu lực và phạm vi `testing` trong sổ đăng ký `releases/`; mẫu thiếu release, hết hạn hoặc đã rút lại bị từ chối tự động bởi kiểm tra manifest (`TC-INT-BLM-006`).
- **Không dùng ảnh của người dùng (user photos):** tuyệt đối không thu thập hay đưa ảnh từ người dùng cuối/telemetry/support vào bộ nhãn QA.
- **Không dùng để huấn luyện ở v1:** bộ dữ liệu này chỉ dùng để hiệu chỉnh hệ số heuristic và đo kiểm thử (precision/recall, bias Monk); nếu huấn luyện classifier ở hậu v1 bắt buộc phải có release ghi rõ quyền huấn luyện.
- **Phân chia 60/40 theo người (`subject_id`):** 60% hiệu chỉnh tham số heuristic (`tune_60`), 40% kiểm thử giữ kín (`holdout_40`). Cùng một `subject_id` không được xuất hiện ở cả hai tập để giữ độc lập phép đo.
- **Cỡ mẫu tối thiểu:** riêng phần giữ kín `holdout_40` phải đạt ≥ 100 ảnh và ≥ 30 mặt có số đo hợp lệ cho mỗi nhóm Monk (`1-3`, `4-5`, `6-7`, `8-10`), tương đương tổng bộ ≥ 250 ảnh. Nhóm Monk nào chưa đủ cỡ mẫu phải báo `"không đủ dữ liệu"`, không coi là đạt gate.
- **Gán nhãn bởi người thật:** hai người gán độc lập (tâm, bán kính, loại thẩm mỹ `acne`/`dark_spot`/`mole`/`scar`/`freckle_field` — không phải chẩn đoán y khoa; thang Monk 1–10), mọi bất đồng do người thứ ba phân xử. Công cụ gán nhãn phải tự host (CVAT/Label Studio qua license gate).
- **Lưu trữ & riêng tư:** ảnh gốc thuộc mức `RESTRICTED` (lưu mã hóa cục bộ/bucket private); repo chỉ lưu metadata, nhãn và mã băm SHA-256 trong manifest (theo `tools/beauty-eval/labeling/blemish_manifest.schema.json`), không chứa ảnh, đường dẫn đầy đủ hay tên thật.

## 5. Model Release & đồng ý

### 5.1 Mẫu Model Release (rút gọn — cần Legal rà soát bản chính thức, song ngữ vi/en)
- Thông tin: họ tên, ngày sinh (xác nhận >= 18; với <18: người giám hộ ký), liên hệ, ngày chụp, người chụp.
- Mục đích cho phép: **kiểm thử, đánh giá và cải thiện phần mềm LiteRAW Studio (nội bộ)**; tùy chọn riêng: (a) dùng trong tài liệu hướng dẫn/marketing, (b) đăng công khai trong repo mở/preset demo.
- **Không** dùng để huấn luyện mô hình AI công bố/bán, trừ khi có tick đồng ý riêng.
- Quyền: rút lại đồng ý bất kỳ lúc nào (xóa trong 30 ngày, trừ bản đã phát hành công khai hợp pháp trước đó — nói rõ), truy cập/chỉnh sửa/xóa dữ liệu, liên hệ DPO.
- Thời hạn lưu: tối đa 3 năm kể từ ngày ký hoặc đến hết vòng đời phiên bản, gia hạn nếu đồng ý lại.
- Bồi thường/quà tặng cho mẫu (nếu có) ghi rõ.
- Chữ ký (điện tử chấp nhận, lưu PDF + hash).
- Tuân thủ **Luật 91/2025/QH15 + NĐ 356/2025**: văn bản/điện tử xác nhận đồng ý cho xử lý dữ liệu cá nhân (gồm dữ liệu sinh trắc/khuôn mặt thuộc dữ liệu nhạy cảm → cần thông báo xử lý dữ liệu nhạy cảm) — *Legal cần xác nhận quy trình thông báo/đăng ký hồ sơ đánh giá tác động nếu áp dụng.*

### 5.2 Sổ đăng ký release
`releases/` (private, mã hóa): `release_id`, hash PDF, phạm vi (A/B/C), ngày hết hạn, trạng thái rút lại. Script CI chặn ảnh người nếu `release_id` thiếu/hết hạn.

## 6. Quyền riêng tư & bảo mật dữ liệu
| Hạng mục | Quy định |
|---|---|
| Phân loại | `PUBLIC` (CC0/synthetic), `INTERNAL` (self-owned không người), `RESTRICTED` (ảnh người thật có release) |
| Lưu trữ RESTRICTED | Bucket R2/S3 **private**, mã hóa at-rest (SSE), truy cập theo vai trò (QA, Imaging, AI), MFA, log truy cập; **không** đưa vào repo công khai; không đưa lên CI công khai — CI chỉ dùng token đọc có phạm vi, tải vào runner, xóa sau job |
| Fork/PR từ bên ngoài | Không có quyền đọc dữ liệu RESTRICTED; golden RESTRICTED chạy trên runner nội bộ |
| EXIF | Xóa GPS/serial/tên chủ máy trước khi lưu public; kiểm tra bằng `exiftool` script |
| Khuôn mặt | Che/crop khi dùng ảnh trong tài liệu nếu không có quyền (b); không đưa ảnh mặt thật vào báo cáo công khai |
| Gửi ra ngoài | Cấm gửi ảnh RESTRICTED tới dịch vụ AI/cloud bên thứ ba |
| Retention | Xóa theo `retention_until`; kiểm tra định kỳ hằng quý; yêu cầu xóa xử lý < 30 ngày (xóa cả bản cache, golden liên quan → tạo lại golden) |
| Rò rỉ | Quy trình sự cố: thông báo Legal/PM, thu hồi quyền, đánh giá nghĩa vụ báo cáo theo luật |
| Telemetry/beta | Không thu ảnh qua telemetry; gói log scrub đường dẫn/tên file |

## 7. Lưu trữ & cấu trúc

```
testdata/
  raw/<vendor>/<model>/*.{RAF,ARW,CR3,NEF,DNG}     # LFS, PUBLIC/INTERNAL
  synthetic/                                        # sinh bằng xtask gen-synthetic
  golden/<adapter-class>/<recipe>/<image>.png       # LFS
  eval-asian-skin/{dev,eval,holdout}/               # RESTRICTED, bucket private (không trong repo)
  e2e/                                              # nhỏ, trong repo/LFS
  _licenses/                                        # bằng chứng license
  manifest.json  DATA_LICENSES.csv
```
- **Git-LFS** (backend R2/S3 hoặc repo `literaw-testdata` riêng) cho PUBLIC/INTERNAL; **bucket private + DVC/rclone** cho RESTRICTED.
- Dung lượng ước tính: RAW ~10–15 GB, golden ~6 GB, eval da ~5–10 GB (RAW + PNG + mask).
- Tải cục bộ: `cargo xtask data pull [--set fast|full|eval]` kiểm hash; WSL: lưu trong ổ Linux (`~/literaw-testdata`) không phải `/mnt/c` để tốc độ IO.
- CI cache theo `manifest.json`; kiểm `git lfs fsck` hằng tuần; backup bucket (versioning + replication).
- Chi phí: R2 không phí egress, ~US$0.015/GB-tháng → ~US$0.5/tháng cho 30GB (cần xác minh giá hiện hành). Terraform quản lý bucket (xem `09-devops`).

## 8. Vòng đời & bảo trì dữ liệu
- Thêm máy/camera mới: Data Intake → manifest → cập nhật ma trận `03`.
- Versioning: `testdata-vMAJOR.MINOR` (MAJOR đổi nghĩa → golden regenerate).
- Rà soát license hằng quý; kiểm tra nguồn (raw.pixls.us) có đổi điều khoản không.
- Xóa dữ liệu hết hạn; ghi log xóa.
- Quản trị nhãn: sửa nhãn có changelog; không đổi tập `holdout` sau khi đã công bố điểm nội bộ.

## 9. Rủi ro
| Rủi ro | Giảm thiểu |
|---|---|
| License nguồn mơ hồ | Chỉ dùng nguồn đã xác minh; mặc định loại trừ |
| Thiếu đa dạng da | Mục tiêu quota theo nhóm, tuyển chủ động, dữ liệu tổng hợp bổ trợ |
| Rò rỉ ảnh người | RESTRICTED private + audit + không lên CI công khai |
| Repo phình to | LFS/bucket, manifest, sparse `--include` |
| Mẫu rút release | Cơ chế xóa + tái tạo golden |
| Thiên lệch thẩm mỹ của nhóm dev | Trend Curator + photographer ngoài đánh giá (`05`) |
