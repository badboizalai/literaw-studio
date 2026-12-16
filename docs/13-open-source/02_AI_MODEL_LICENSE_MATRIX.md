# 02 — Ma trận license model AI (trọng số vs dataset) và giải quyết BLK-008
- **Mục đích**: Với mỗi model ứng viên, tách riêng license **mã**, **trọng số (weights)** và **dataset huấn luyện**; đưa verdict thương mại; chốt phương án cho **BLK-008**.
- **Chủ sở hữu**: AI/Retouch Engineer + Legal. **Trạng thái**: Draft, ngày 2026-12-16. Không phải tư vấn pháp lý.
- **Liên kết**: `01_OSS_CATALOG.md`, `../11-legal/01_THIRD_PARTY_LICENSES.md` §2 (checklist 6 điểm), `../01-pm/05_RISK_BLOCKER_REGISTER.md`.
- **Giới hạn xác minh**: Hugging Face và developers.google.com không truy cập được; model card chính thức của Google (PDF) **chưa đọc trực tiếp**. Ký hiệu: ✔ = file/README chính thức đọc được; ✔² = nguồn thứ cấp; **?** = unverified.

## 1. Chính sách áp dụng (theo `01_THIRD_PARTY_LICENSES.md`)
- **GREEN**: code + weights + dataset đều cho thương mại (hoặc dataset do mình sở hữu) → được vào `models.lock.json`.
- **YELLOW**: weights cho phép nhưng dataset không rõ/hỗn hợp, hoặc cần xác nhận bằng văn bản → **chỉ dùng sau Legal ký**.
- **RED**: weights hoặc dataset NC/research-only/GPL → **cấm**.
- Ghi chú quan trọng: tác giả BiRefNet tự lập luận (không phải tư vấn pháp lý) rằng điều khoản dataset NC không ràng buộc người dùng weights (privity, v.v.) ✔ (README). **Chính sách của LiteRAW KHÔNG dựa vào lập luận pháp lý này**; các model như vậy xếp YELLOW (cần Legal), không GREEN.

## 2. Face detection & landmarks
| Model | License mã | License weights | Dataset huấn luyện (license) | Verdict | Ghi chú |
|---|---|---|---|---|---|
| MediaPipe Face Detector / BlazeFace | Apache-2.0 ✔ (repo `google-ai-edge/mediapipe`) | Apache-2.0 theo Google (model card **?** chưa đọc) ; maintainer xác nhận (issue #6425, 2026-12-11) rằng MediaPipe materials gồm weights "can be used and redistributed for commercial purposes" ✔ | Dữ liệu nội bộ Google, không công bố **?** | **GREEN có điều kiện** | Lấy TFLite chính thức, tự convert ONNX. |
| MediaPipe Face Landmarker (478 điểm + blendshape) | Apache-2.0 ✔ | như trên | Không công bố **?** | **GREEN có điều kiện** | Cần cho môi/mắt/mày (xem BLK-008). |
| YuNet | BSD-3-Clause ✔ (`libfacedetection.train` LICENSE) | MIT ✔ (opencv_zoo `face_detection_yunet/LICENSE`) | **WIDER Face** — license **?** (không xác minh được) | **YELLOW** | Dự phòng nhẹ; kiểm WIDER Face terms. |
| SCRFD / InsightFace | MIT (mã) ✔ | **Non-commercial research only** ✔ (README InsightFace: "models trained with these data ... non-commercial research purposes only") | Dataset có chú thích — NC ✔ | **RED** | Không dùng. |
| BlazeFace bản mirror (Qualcomm AI Hub/HF) | — | "other" / lisence riêng ✔² | — | **YELLOW** | Dùng bản Google gốc, không dùng bản mirror. |

## 3. Face / skin / hair segmentation & face parsing
| Model / Dataset | Mã | Weights | Dataset | Verdict | Ghi chú |
|---|---|---|---|---|---|
| **MediaPipe Image Segmenter — Selfie Multiclass 256×256** (6 lớp: background, hair, body-skin, face-skin, clothes, others) ✔² | Apache-2.0 ✔ | Apache-2.0 theo model card (theo mirror ✔²); Google confirm thương mại cho "MediaPipe materials" ✔ nhưng **chưa trả lời riêng** cho file float32 Multiclass (issue #6425 đang mở, 'awaiting response') | **Không công bố** (model card Selfie Segmenter chỉ nêu "consented images of people using a mobile AR application", issue #6404) ✔ | **YELLOW→GREEN sau khi có xác nhận** | Là lựa chọn nhanh nhất để có da mặt/tóc. Không có mắt/môi; mask 256×256 thô ("pixel-perfect không được đảm bảo" theo thắc mắc issue) → cần refine bằng guided filter và landmarks. |
| MediaPipe Selfie Segmenter (2 lớp) | Apache-2.0 ✔ | **Apache-2.0, được phép gói trong app trả phí/đóng, giữ LICENSE+NOTICE+attribution** ✔ (maintainer, issue #6404, 2026-11-18, đã đóng) | Không đầy đủ (chỉ nêu dữ liệu AR consented) | **GREEN có điều kiện** | Dùng làm subject mask nhanh. |
| MediaPipe Hair Segmenter | Apache-2.0 **?** (model card chưa đọc) | **?** | **?** | **YELLOW** | Kiểm model card. |
| BiSeNet face parsing (zllrunning/face-parsing.PyTorch) | MIT ✔ | Train trên **CelebAMask-HQ** | **CelebAMask-HQ: chỉ phi thương mại, cấm sao chép/phát hành** ✔² (trang chính thức MMLab/CUHK) | **RED** (=BLK-008) | Weights công khai không dùng. |
| yakhyo/face-parsing (BiSeNet/SegFormer v2) | **?** | Train trên CelebAMask-HQ ✔ (README) | NC ✔² | **RED** | — |
| **CelebAMask-HQ** | — | — | NC research ✔² | **RED (dataset)** | — |
| **LaPa** | — | — | "freely available ... for non-commercial purposes" ✔ (README) | **RED (dataset)** | — |
| **iBugMask** | — | — | **?** (không xác minh) | **RED tạm thời** | Mặc định coi là research. |
| **Microsoft FaceSynthetics** (100k ảnh tổng hợp, 12 lớp) | — | — | **Research Use of Data Agreement v1.0 — "solely ... non-commercial research"; cấm nhận tiền khi dùng/chia sẻ** ✔ (LICENSE.txt + README) | **RED (dataset)** | Dù ảnh tổng hợp vẫn không dùng thương mại. |
| **EasyPortrait** (ảnh chân dung, 9 lớp gồm da, mày, mắt, môi, răng — số lớp theo kiến thức, **?** chưa xác minh) | Mã **?** | — | Thẻ dataset ghi **"variant of CC BY-SA 4.0"**, chi tiết ở `license/en_us.pdf` (**chưa đọc được**) ✔² ; paper là CC BY-NC-ND (chỉ paper) | **YELLOW** (rủi ro ShareAlike/biến thể + nguồn ảnh Nga/châu Âu, ít người Á) | Có thể dùng để *pre-train* nếu Legal duyệt PDF; weights tạo ra có thể bị coi là "adapted material" → cần ý kiến Legal. |
| **Dataset tự gán nhãn người Á (Track B)** | — | do mình sở hữu | Mình sở hữu + model release | **GREEN** | Xem §8. |

## 4. Matting / subject / sky
| Model | Mã | Weights | Dataset | Verdict |
|---|---|---|---|---|
| MODNet | Apache-2.0 ✔ ("code, models, demos ... Apache-2.0", trừ GIF) | Apache-2.0 ✔ | PPM-100/dữ liệu train **?** | **YELLOW→GREEN** (kiểm dataset) |
| U²-Net | Apache-2.0 ✔ | Apache-2.0 ✔² | DUTS (nghiên cứu) **?** | **YELLOW** |
| IS-Net / DIS | Apache-2.0 ✔ (README: code+metric Apache) | Theo repo **?** | **DIS5K — có Terms of Use riêng** ✔ (README), PDF chưa đọc được | **YELLOW** |
| **BiRefNet** | **MIT** ✔ | **MIT** ✔; tác giả khẳng định dùng thương mại được | Gồm DIS5K, HRSOD, v.v.; một số **NC/research** (chính tác giả thừa nhận) ✔ | **YELLOW** (không dựa lập luận pháp lý của tác giả) |
| **RVM (Robust Video Matting)** | **GPL-3.0** ✔ (LICENSE) | GPL ✔² | — | **RED/AVOID** (GPL) |
| RMBG-1.4 / 2.0 (BRIA) | — | BRIA license: không thương mại nếu không mua license **?** (không tải được; theo hiểu biết, unverified) | — | **RED tạm (unverified)** |
| rembg | MIT ✔ | tùy model bên trong | — | Chỉ là wrapper |
| Sky segmentation | Không tìm được model sky mở đã xác minh | — | — | **Tự huấn luyện** hoặc phương pháp cổ điển (gradient + màu) |

## 5. Segment Anything & họ hàng
| Model | Mã | Weights | Dataset | Verdict |
|---|---|---|---|---|
| SAM (ViT-B/L/H) | Apache-2.0 ✔ | Apache-2.0 ✔ ("model licensed under Apache 2.0") | **SA-1B: "SA-1B Dataset Research License"** ✔ (README: tải về là chấp nhận terms) | **YELLOW** (weights OK, dataset NC) |
| SAM 2 / 2.1 | Apache-2.0 ✔ (checkpoints + demo + training code; Inter/Noto font theo OFL) | Apache-2.0 ✔ | SA-V dataset **?** (license không xác minh) | **YELLOW→GREEN** |
| MobileSAM | Apache-2.0 ✔ | Apache-2.0 ✔ | SA-1B subset (1%) | **YELLOW** |
| EfficientSAM | Apache-2.0 ✔ | **?** | SA-1B | **YELLOW** |
| SAM-HQ | Apache-2.0 ✔ | **?** | HQSeg-44K **?** | **YELLOW** |
| darktable-ai (`mask-object-sam21-*`) | **GPL-3.0** ✔ (repo LICENSE) | SAM 2.1 Apache | — | **Không copy script**; tự convert từ nguồn Meta (Apache). |

## 6. Inpainting
| Model | Mã | Weights | Dataset | Verdict |
|---|---|---|---|---|
| LaMa (big-lama) | Apache-2.0 ✔ | Apache-2.0 ✔² (kho LaMa) | **Places2 / CelebA-HQ** (README) — Places: điều khoản nghiên cứu/phi thương mại **?** | **YELLOW** |
| MI-GAN | MIT ✔ | **MIT ✔ (LICENSE-WEIGHTS)** | Places2 + FFHQ ✔ (README) — FFHQ dataset NC-SA **?**, Places **?** | **YELLOW** (tốt nhất về weights, nhẹ, có bản mobile) |
| MAT | **?** (không xác minh; nhiều bản là CC BY-NC) | **?** | FFHQ/Places | **RED tạm** |
| IOPaint (LaMa wrapper) | Apache-2.0 ✔ | tùy model | — | wrapper |
| GFPGAN | Tencent license kiểu Apache ✔ (header) | **?** | FFHQ (CC BY-NC-SA) | **RED** cho phục hồi mặt |
| CodeFormer | **S-Lab License 1.0** ✔ (non-commercial) | NC | — | **RED** |

## 7. Denoise / Demosaic / Super-resolution / Depth
| Model | Mã | Weights | Dataset | Verdict |
|---|---|---|---|---|
| **NAFNet (SIDD-width32)** | **MIT** ✔ | MIT (theo repo) ✔ ; bản ONNX của darktable-ai ghi License: MIT ✔ | **SIDD: "dataset and code under MIT"** ✔² (trang dự án, License tab chưa đọc đủ) | **GREEN có điều kiện** → ưu tiên cho v1.0 |
| NAFNet-GoPro | MIT ✔ | MIT | GoPro **?** | YELLOW |
| SCUNet | Apache-2.0 ✔ | **?** | Dữ liệu train (DIV2K/Flickr2K/…) **?** | YELLOW |
| Restormer | MIT ✔ | MIT ✔ (LICENSE.md) | SIDD/GoPro/Rain… hỗn hợp **?** | YELLOW |
| NIND denoise | **GPL-3.0** ✔ (theo README darktable-ai) | GPL-3 (kế thừa mã?) **?** | NIND (Wikimedia Commons; license từng ảnh) **?** | **LEARN** ; AVOID dùng weights |
| darktable `rawdenoise-nind`, `rawdenoise-okeinla` | GPL-3 repo packaging ✔ | **?** | RawNIND **?** | **LEARN-only** |
| X-Veon (demosaic) | **?** | **?** | **?** | Chưa xác minh — không dùng |
| Real-ESRGAN | **BSD-3-Clause** ✔ | Cùng repo (BSD-3) ✔ ; trained on DF2K+OST **?** | DIV2K/Flickr2K (nghiên cứu) **?** | **YELLOW** |
| BSRGAN / RealPLKSR (darktable-ai) | **?** | **?** | **?** | Chưa xác minh |
| **Depth Anything V2** | Apache-2.0 ✔ | **Small: Apache-2.0; Base/Large/Giant: CC-BY-NC-4.0** ✔ (README) | Hypersim/vKITTI + ảnh thật pseudo-label **?** | **YELLOW** — chỉ bản **Small**, tính năng tùy chọn (bokeh) |
| Blemish/acne detection | Không tìm thấy model mở đã xác minh | — | — | **Tự huấn luyện** từ dataset ảnh viện có consent; khởi đầu dùng phương pháp cổ điển (high-pass + blob detect) |

## 8. Giải pháp BLK-008 (face parsing cho retouch)
### 8.1 Hiện trạng
Mask da/mắt/môi phổ biến (BiSeNet/SegFormer face parsing) đều train trên **CelebAMask-HQ (NC)**; thay thế "sạch" công khai (LaPa, FaceSynthetics, iBugMask) cũng NC/research. EasyPortrait là dataset duy nhất có thể dùng thương mại nhưng cần đọc license biến thể. **Không có weights face-parsing đã sẵn để tải mà có chuỗi license sạch** (trong phạm vi đã xác minh).

### 8.2 Khuyến nghị (3 lớp, đi song song)
**Track A — v1.0 ship (không cần face-parsing NC): ghép MediaPipe + hình học + xử lý cổ điển**
1. **Face-skin / hair / body-skin**: MediaPipe *Selfie Multiclass* (Apache; chờ xác nhận bằng văn bản cho file Multiclass float32 qua issue #6425 hoặc email Google AI Edge; kèm LICENSE+NOTICE theo xác nhận #6404).
2. **Mắt / mày / môi / viền mặt**: polygon từ **MediaPipe Face Landmarker** (478 điểm) → raster hóa thành mask + feather; **không cần segmentation model**.
3. **Tinh chỉnh biên**: guided filter / bilateral dùng ảnh gốc làm guide (shader WGSL tự viết); loại mắt/môi khỏi mask da bằng hiệu của polygon.
4. **Fallback hoàn toàn offline**: skin-probability cổ điển (YCbCr/Lab + landmarks) khi model chưa có.
→ Đủ cho: làm mịn da (frequency separation), làm sáng mắt, tô môi, whiten răng (polygon môi trong), tách tóc.

**Track B — dài hạn (v1.1): tự huấn luyện face parsing với dữ liệu mình sở hữu**
- Thu thập **3.000–5.000 ảnh chân dung người Á** có **model release** (đối tác studio/viện ảnh VN, Phase 6 beta) hoặc ảnh do đội chụp; gán nhãn bán tự động (SAM2 + Landmarker pre-label) rồi QC người; lớp: da mặt, mày, mắt, mống mắt, môi trên/dưới, răng, tóc, tai, cổ, nền.
- Huấn luyện **BiSeNetV2/SegFormer-B0** nhỏ; **backbone phải khởi tạo từ trọng số có license rõ** (ImageNet pretrain là một điểm xám: Legal quyết định; phương án an toàn: random init + dataset đủ lớn, hoặc backbone có license/dataset sạch **?** cần xác minh trước).
- Kết quả: weights do mình sở hữu → GREEN, ghi `models.lock.json`.

**Track C — tăng cường dữ liệu tùy chọn**: nếu Legal đọc `license/en_us.pdf` của EasyPortrait (https://github.com/hukenovs/easyportrait/blob/master/license/en_us.pdf — chưa tải được) và chấp nhận, dùng **chỉ để pre-train** (rồi fine-tune bằng dataset Track B); giữ chứng cứ ghi nhận. Nếu có ShareAlike ảnh hưởng weights → bỏ.

### 8.3 Không làm
- Không dùng BiSeNet/SegFormer weights công khai train CelebAMask-HQ/LaPa/iBugMask/FaceSynthetics.
- Không dựa vào lập luận pháp lý "privity" của tác giả weights (BiRefNet) — chỉ tham khảo.
- Không dùng SCRFD/InsightFace, RMBG (NC), CodeFormer, Depth Anything Base+.

### 8.4 Điều kiện đóng BLK-008 (Definition of Done)
1. Legal xác nhận **bằng văn bản** (email/issue trả lời) rằng MediaPipe Selfie Multiclass + Face Landmarker weights dùng thương mại được trong app đóng; nếu Google chưa trả lời trước M-Beta → chuyển sang Selfie Segmenter 2 lớp (đã xác nhận) + skin cổ điển.
2. Prototype Track A đạt chất lượng: ≥ 90% mask da mặt IoU trên 200 ảnh tự gán nhãn người Á (ngưỡng đề xuất, PM xác nhận).
3. `models.lock.json` ghi đủ 6 mục checklist cho mọi model.
4. Kế hoạch Track B có ngân sách và nguồn ảnh được duyệt (người mẫu ký release).
→ Chuyển BLK-008 từ "Mở" sang "Đang giảm thiểu (Mitigating)" khi Track A xong; "Đóng" khi (1)+(2)+(3) đạt.

## 9. Mẫu dòng `models.lock.json` (đề xuất)
```json
{
  "id": "mediapipe-selfie-multiclass-256",
  "source": "https://github.com/google-ai-edge/mediapipe",
  "sha256": "<điền khi tải>",
  "license_code": "Apache-2.0",
  "license_weights": "Apache-2.0 (model card; xác nhận maintainer 2026-12-11 chung cho MediaPipe materials)",
  "license_dataset": "Không công bố — rủi ro chấp nhận bởi Legal (ngày/người duyệt)",
  "commercial": "conditional",
  "notice_files": ["LICENSE", "NOTICE"],
  "approved_by": null, "approved_on": null
}
```
