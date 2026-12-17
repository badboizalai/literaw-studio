---
id: PLAN-M05
spec: SPEC-M05
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-M05 (Mask AI chủ thể / trời / người)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Suy luận + cổ điển cục bộ; không log toạ độ/thống kê (REQ-M05-16) |
| 3 Hiệu năng | ✔ | Chạy nền, cache theo DEC-033; CPU ≤ 2,5 s ≪ NFR-011 |
| 4.2 Tham chiếu | ✔ | CPU fp32 tham chiếu; guided refine dùng lại M04 (CPU + WGSL parity) |
| 7.4 Đa dạng | ✔ | Gate Monk cho person/subject (DEC-031) |
| 8 License | ⚠ | Chỉ Segmenter/Multiclass (M04, chờ approval Legal cho dataset); mọi subject/sky model mở = YELLOW/RED → không ship (§8 spec) |
| 9 Clean-room | ✔ | `classic_sky` từ bài báo công khai (Shen & Wang 2013 phát hiện vùng trời theo đường biên cột; GMM màu); saliency từ định nghĩa công khai (năng lượng Laplacian, tương phản màu, tiên nghiệm trung tâm); không đọc mã GPL |
| 12 Ổn định | ✔ | Hạ cấp thay vì lỗi; CPU fallback; hủy ≤ 200 ms |

## 2. Thiết kế
### 2.1 Vị trí
- `literaw-ai::seg` — `SceneSegmenter` (điều phối task), `person.rs` (đa ROI Segmenter / tái dùng Multiclass), `subject.rs` (chọn người chính, liên thông), `sky_classic.rs`, `saliency_classic.rs`, `confidence.rs`.
- Dùng lại: `literaw-ai::parsing::fuse` (hợp nhất xác suất ROI — M04 T-M04-03), `literaw-pipeline::refine` + WGSL guided filter (M04 T-M04-02/08), `AiResultCache` (M02), `MaskSet`/LRMK (M04 T-M04-07).
- Graph: `A01 → A05 SceneSegmentation` (+ A02 khi task cần mặt) → `A04 MaskRefine` → N14 (M01). A05 là `NodeKind::Ai` (task model) hoặc `Mixed` (classic); cùng chính sách nền của A01–A03 (CHG-001).

```mermaid
flowchart LR
  A01[A01 analysis 2048] --> P[person_seg: Segmenter toàn ảnh + ROI thân ≤6]
  A02[A02 FaceSet] --> P
  MC[(MaskSet M04 cấp Full)] -. person = 1−bg .-> P
  P --> S{person ≥ 1%?}
  S -- có --> SUB[subject = người chính]
  S -- không --> SAL[classic_focus_saliency (gợi ý)]
  A01 --> SKY{model trời qua gate?}
  SKY -- có --> SM[model Track B]
  SKY -- không --> SC[classic_sky]
  SUB & SAL & SM & SC & P --> GF[guided refine @ mask res]
  GF --> MS[(MaskSet: person/subject/sky + confidence + source)]
  MS --> A04[A04 upsample → N14]
```

### 2.2 Vòng đời mask AI (chung cho M04/M05 — đề xuất làm mẫu)
| Trạng thái | Vào khi | Render | UI |
|---|---|---|---|
| `pending` | `mask_ai_generate` hoặc mở ảnh cache trống | α = 0 (M01 REQ-M01-13) | spinner + "Đang phân tích" |
| `ready` | `ai://mask-ready` | plane A04 | bình thường; "gợi ý" nếu `source=classic` + low confidence |
| `regenerated` | model@version khác sidecar (REQ-M05-10) | plane mới | thông báo một lần |
| `unavailable` | model vắng/gate/thu hồi và không có cổ điển | α = 0 | nút "Tải mô hình" / giải thích |
| `failed` | lỗi không phục hồi cả CPU | α = 0 | `common.error.e_ai_failed` + Thử lại |
- **Khóa:** node key (RAM) gồm options + faceset hash; khóa đĩa theo DEC-033 (không provider). **Phiên bản:** `impl_version` của A05 tăng khi đổi thuật toán cổ điển hoặc pre/post ⇒ miss có chủ đích. **CPU fallback:** do M02 (REQ-M02-13); A05 không tự chọn provider.

### 2.3 Người & chủ thể
- ROI thân: với mặt i (M03 `face_h`, roll), hộp vuông cạnh `8·face_h`, tâm = tâm mặt + (0, 2,5·face_h) xoay theo roll; letterbox 256² qua `AnalysisSource::sample_affine` (M03). Hợp nhất xác suất bằng `fuse` của M04 (trọng số feather 10 % cạnh ROI).
- Chọn người chính: liên thông 8-hướng trên α ≥ 0,5 ở mask res/4; gán mặt cho thành phần chứa tâm mặt; quy tắc REQ-M05-03; thành phần bị loại vẫn có trong `person_seg`.

### 2.4 Trời & saliency cổ điển
Xem `contracts/sky-classic.md`. Tất cả tính trên ảnh analysis (A01, sRGB8 → Oklab f32), độc lập develop.

### 2.5 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| MODNet/BiRefNet/U²-Net cho subject | Loại khỏi ship (dataset YELLOW/NC); giữ `dev_only` để đo chênh lệch chất lượng làm cơ sở cho Track B |
| SAM2 + prompt từ saliency | Loại khỏi ship (SA-1B research license); chỉ cân nhắc làm công cụ gán nhãn (Q4) |
| DeepLab/SegFormer train ADE20K cho trời | ADE20K điều khoản phi thương mại (04_AI §6) → loại |
| Cổ điển + Track B | **Chọn** — phát hành được ngay, nâng chất lượng khi có dữ liệu sở hữu |

## 3. Contracts
- `contracts/models.lock.m05.json`, `contracts/seg_types.rs`, `contracts/sky-classic.md`, `contracts/ipc-seg.md`.
- Sidecar: thành phần `ai{task:'subject'|'sky'|'person_seg', classes, model ('mediapipe-selfie-segmenter@1.0.0' hoặc 'classic-sky@1'), maskset_hash}` (M01 `mask.schema.json`).
- i18n: key ở spec §6.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | tất định CPU; ROI thân; chọn người chính; Otsu/liên thông; mô hình GMM; khóa cache | TC-UNIT-SEG-001…004 |
| Golden | IoU subject/person/sky/saliency; bias Monk | TC-GOLD-SEG-001…004, TC-INT-AI-005, TC-INT-AI-011 |
| Integration | gate/hạ cấp; tile seam; cache + tạo lại; job/hủy/fallback; parity provider; riêng tư | TC-INT-SEG-001…006, TC-INT-AI-007, TC-INT-AI-010, TC-INT-AI-014 |
| E2E | nút + trạng thái vi/en, không mặt/không trời | TC-E2E-SEG-001, TC-E2E-011 |
| Perf | tổng task theo tier; ảnh hưởng slider; cache hit | TC-PERF-SEG-001…003 |

## 5. Rollout
- Flag `ai_seg` (mặc định bật khi Segmenter qua gate; `classic_sky` luôn có).
- Bộ eval: 200 chân dung (chung M04, có release), 150 phong cảnh, 50 sản phẩm — manifest trong `testdata/eval/seg/` (chỉ metadata + hash; ảnh ở kho riêng theo 07_TEST_DATA).
- Track B trời: khi model đạt floor 0,90 + gate license GREEN → thêm entry `literaw-sky-seg` `ship:true`, `impl_version` A05 tăng.

## 6. Rủi ro & spike
- **Spike S-M05-1 (2 ngày, T-M05-03):** `classic_sky` trên 50 ảnh phong cảnh — nếu IoU < 0,80 → xem lại đặc trưng (thêm kênh độ bão hòa/khoảng cách tới đỉnh ảnh) trước khi viết GPU.
- **Spike S-M05-2 (1 ngày, T-M05-02):** Segmenter trên toàn thân/nhóm 10+ người với ROI thân — đo IoU; nếu < 0,85 → thêm lượt tile 2×2.
- Rủi ro license/FTO như spec §8.
