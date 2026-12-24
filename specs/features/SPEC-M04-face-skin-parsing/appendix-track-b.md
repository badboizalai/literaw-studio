---
id: SPEC-M04-APPX-B
spec: SPEC-M04
status: Draft
version: 0.1
owner: AI/Retouch Engineer (A/R) · PM (ngân sách) · Legal (release, Luật 91/2025) · QA (dữ liệu)
target: v1.1 (không chặn 1.0)
---
# Phụ lục — Track B: face parsing tự huấn luyện trên dữ liệu người Á do LiteRAW sở hữu

> Nguồn: `13-open-source/02_AI_MODEL_LICENSE_MATRIX.md` §8.2 (Track B, Track C), §8.4 #4; PROJECT_BRIEF v0.2 ("Track B (v1.1): dataset người Á tự gán nhãn có model release"); `08-qa/07_TEST_DATA_MANAGEMENT.md` §4–6. Đây là **kế hoạch**, không phải yêu cầu của 1.0. Mục tiêu: thay Multiclass + polygon bằng một model parsing GREEN (weights + dataset do mình sở hữu), nhiều lớp hơn, biên tốt hơn, đặc biệt cho da/tóc/makeup người Việt/Á.

## B1. Mục tiêu & tiêu chí thành công
| Chỉ số | Track A (baseline đo ở M04) | Mục tiêu Track B |
|---|---|---|
| IoU `face_skin` | ≥ 0,90 | ≥ 0,93 |
| IoU `brow` / `teeth` | ≥ 0,65 / ≥ 0,70 (floor) | ≥ 0,85 / ≥ 0,85 (FR-067) |
| Boundary-F `hair` (2 px) | ≥ 0,80 | ≥ 0,85 |
| Chênh IoU da giữa nhóm Monk | ≤ 3 điểm % | ≤ 2 điểm % |
| Latency Tier B / CPU (1 mặt, ROI 512²) | — | ≤ 30 ms / ≤ 250 ms |
| Kích thước fp16 | — | ≤ 15 MB |
| License | YELLOW (Multiclass) | **GREEN** (code tự viết/Apache, weights & dataset sở hữu) |
Chỉ thay Track A khi vượt baseline ở **mọi** lớp da/tóc và không tệ hơn ở bias (A/B trên `eval-parse-*` holdout).

## B2. Lớp nhãn (14)
background, face_skin, neck, body_skin, hair, brow_l/r (gộp `brow` khi huấn luyện + tách theo landmark), eye (khe mắt), iris, sclera (dẫn xuất), upper_lip, lower_lip, mouth_inner, teeth, ear, nose (cho D&B), glasses, accessories (khuyên tai, kẹp tóc), hat/nón, clothes.

## B3. Dữ liệu
| Hạng mục | Kế hoạch |
|---|---|
| Quy mô | **3.000–5.000 ảnh**, ≥ 1.500 người khác nhau; ≥ 70% người Việt/Đông Á/Đông Nam Á; bổ sung Monk 1–2 và 8–10 (≥ 150 người/nhóm cực trị) để không thiên lệch |
| Nguồn | (1) Buổi chụp nội bộ có kịch bản (ánh sáng studio, ngoài trời nắng gắt VN, ngược sáng, đèn vàng, neon); (2) Đối tác studio/viện ảnh VN (cưới, kỷ yếu, áo dài) — hợp đồng license dữ liệu; (3) Beta tester tự nguyện qua form riêng (Phase 6) — chỉ ảnh có release của người trong ảnh; (4) Dữ liệu tổng hợp (render 3D có license) ≤ 20%, gắn nhãn "synthetic" |
| Đa dạng | giới, tuổi 16–75 (trẻ vị thành niên: loại trừ hoặc đồng ý giám hộ — Legal quyết), makeup (tự nhiên, cô dâu, sân khấu), kính, râu, tóc (thẳng, xoăn, nhuộm sáng, búi, mái), nón lá/mũ, khẩu trang, áo dài cổ cao, góc nghiêng ±75°, ảnh nhóm |
| **Model release** | Mẫu `07_TEST_DATA` §5.1 + **ô tick riêng "Cho phép dùng để huấn luyện mô hình AI do LiteRAW sở hữu và phân phối trong phần mềm"** (mặc định không tick); song ngữ vi/en; quyền rút lại; thời hạn; DPO liên hệ |
| Pháp lý | Luật 91/2025/QH15 + NĐ 356/2025 (DEC-026): dữ liệu khuôn mặt = dữ liệu cá nhân nhạy cảm → đồng ý rõ ràng, thông báo xử lý dữ liệu nhạy cảm, hồ sơ đánh giá tác động (DPIA) trước thu thập; không chuyển ra nước ngoài nếu không đáp ứng thủ tục; luật sư xác nhận (BLK-005, BLK-011) |
| Rút đồng ý | Xóa ảnh + nhãn ≤ 30 ngày; **chính sách huấn luyện lại**: weights đã phát hành không bắt buộc huấn luyện lại ngay (nêu rõ trong release); bản kế tiếp loại dữ liệu đã rút — Legal duyệt câu chữ |
| Lưu trữ | RESTRICTED (bucket private mã hóa, RBAC, MFA, audit); huấn luyện trên máy/VPC kiểm soát; **cấm** dịch vụ gán nhãn/huấn luyện cloud bên thứ ba không có DPA phù hợp |
| Chia | train 70 / val 15 / test-holdout 15 **theo người** (không rò rỉ người giữa split); holdout chỉ chạy trước release |

## B4. Gán nhãn
1. Pre-label: Track A (Multiclass + polygon) + SAM 2.1 (Apache-2.0 weights; dataset SA-V **?** — chỉ dùng làm công cụ gợi ý nội bộ, không phân phối, Legal xác nhận) → mask đề xuất.
2. Người gán sửa trong **CVAT** (MIT) / **Label Studio** (Apache-2.0) tự host; hướng dẫn gán nhãn có ví dụ biên tóc, lông mày thưa, môi nude, răng/lợi.
3. QC: 2 người trên 15% mẫu, inter-annotator IoU ≥ 0,90 (da/tóc), ≥ 0,80 (mày/răng); trọng tài; 20% gán từ đầu để đo thiên lệch pre-label.
4. Chi phí ước lượng: 15–25 phút/ảnh × 4.000 ảnh ≈ 1.000–1.700 giờ công gán nhãn + 15% QC (PM lập ngân sách — Q12).

## B5. Mô hình & huấn luyện
| Mục | Kế hoạch |
|---|---|
| Kiến trúc | BiSeNetV2 hoặc SegFormer-B0 (mã tự viết theo bài báo hoặc từ repo **MIT/Apache** đã kiểm; không dùng weights công khai CelebAMask-HQ) |
| Khởi tạo backbone | **Điểm xám** (02 §8.2): ImageNet-pretrained (dataset có điều khoản nghiên cứu) → Legal quyết. Phương án an toàn: (a) random init + dataset đủ lớn + augmentation mạnh; (b) self-supervised pretrain trên ảnh **của chính dataset** (không nhãn) |
| Input | ROI mặt 512² (căn bằng landmark M03) + nhánh toàn thân 384² cho body/clothes |
| Loss | CE có trọng số lớp + Dice + boundary loss (tóc, môi) |
| Augmentation | xoay ±30°, scale, màu (WB shift, tungsten/neon), độ phơi sáng ±2 EV, noise ISO cao, JPEG, che khuất tổng hợp |
| Công bằng | sampling cân bằng theo nhóm Monk; theo dõi IoU từng nhóm mỗi epoch; early-stop theo **min** IoU nhóm |
| Xuất | ONNX opset 17, fp16; đi qua `model-qa.yml` + `LicenseGate` (M02) như mọi model |
| Hạ tầng | GPU thuê/riêng (không dữ liệu rời khỏi môi trường kiểm soát); MLflow/W&B **tự host** (không SaaS gửi ảnh) |

## B6. Model card & lock
- `models.lock.json`: `licenses.code` = Apache-2.0/MIT (mã huấn luyện), `weights` = `LicenseRef-Proprietary-Owned`, `dataset` = `LicenseRef-Proprietary-Owned` (evidence: sổ release + DPIA) → verdict GREEN sau Legal ký.
- Model card: dữ liệu (thống kê, không ảnh), kết quả theo nhóm Monk/giới/tuổi, giới hạn đã biết, mục đích (chỉ parsing, không nhận dạng).

## B7. Lộ trình (đề xuất, sau GA 1.0)
| Giai đoạn | Thời lượng | Đầu ra |
|---|---|---|
| B-0 Pháp lý: release template + DPIA + luật sư | 3 tuần (có thể bắt đầu Phase 6) | release ký được; DPIA |
| B-1 Thu thập đợt 1 (1.500 ảnh) + gán nhãn | 6 tuần | dataset v0.1 |
| B-2 Huấn luyện baseline + eval vs Track A | 3 tuần | báo cáo A/B |
| B-3 Thu thập đợt 2 (đến 4.000) + cân bằng Monk | 6 tuần | dataset v1.0 |
| B-4 Huấn luyện cuối + model-qa + bias gate + Legal | 3 tuần | model GREEN, CHG SPEC-M04 (nguồn `MaskSource::Owned`) |
Rủi ro: thiếu người mẫu đa dạng (đặc biệt Monk cực trị), chi phí gán nhãn, câu hỏi backbone; giảm thiểu: đối tác studio, dữ liệu tổng hợp hỗ trợ (không thay thật), Track C (EasyPortrait chỉ pre-train nếu Legal đọc `license/en_us.pdf` và chấp nhận — 02 §8.2).

## B8. Câu hỏi mở (Track B)
> Hoãn cùng Track B sang v1.1 (SPEC-M04 Q12, CHG-0052); xử lý khi mở spec v1.1, không chặn 1.0.
- [ ] B-Q1 — Ngân sách gán nhãn & thuê GPU (PM) — trước S9
- [ ] B-Q2 — Backbone init: Legal chấp nhận ImageNet-pretrain hay buộc random/self-supervised — trước B-2
- [ ] B-Q3 — Trẻ vị thành niên: loại trừ hoàn toàn hay có giám hộ (Legal + PO)
- [ ] B-Q4 — SAM 2.1 làm công cụ pre-label nội bộ (dataset SA-V chưa xác minh) có được phép (Legal)
- [ ] B-Q5 — Chính sách khi người mẫu rút đồng ý sau khi weights đã phát hành (Legal)
