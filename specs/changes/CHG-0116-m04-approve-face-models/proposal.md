---
id: CHG-0116
title: Chấp nhận ship detector, landmark và Selfie Segmenter cho v1
spec: SPEC-M04
status: Approved
owner: Tech Lead
---
# CHG-0116 — Chấp nhận ship detector, landmark và Selfie Segmenter cho v1

Quyết định theo ủy quyền của chủ dự án, 2027-01-02. Phiên chính quyết định; **không có luật sư hay bộ phận Legal nào xem xét hoặc ký**. Đây là bản ghi gốc cho `approval.ref` của ba entry trong `models/models.lock.json`.

## 1. Quyết định

| Model | Quyết định | Hạn |
|---|---|---|
| `mediapipe-face-detector-short` | Chấp nhận ship theo Apache-2.0 (model card trong lock) | 2027-07-02 |
| `mediapipe-face-landmarks-478` | Chấp nhận ship theo Apache-2.0 (model card trong lock) | 2027-07-02 |
| `mediapipe-selfie-segmenter` | Chấp nhận ship theo Apache-2.0 (model card trong lock) | 2027-07-02 |
| `mediapipe-selfie-multiclass-256` | **Không** phê duyệt, giữ `ship:false` | — |

Rủi ro được chấp nhận: Google không công bố dữ liệu huấn luyện của ba model. Sau ngày hết hạn `LicenseGate` tự chặn lại (`ApprovalExpired`), nên phải gia hạn hoặc thay model trước 2027-07-02.

## 2. Thay đổi SPEC-M04

- REQ-M04-01 và Q1: điều kiện của Segmenter đổi từ "Legal chấp nhận rủi ro dataset bằng văn bản" thành "chủ dự án, hoặc người được ủy quyền, chấp nhận rủi ro dataset bằng văn bản". Điều kiện của Multiclass giữ nguyên.
- Cấp phát hành v1 là Reduced khi có file Segmenter, ngược lại là Basic.
- SPEC-M03 và SPEC-M05 đổi tương ứng ở [CHG-0117](../CHG-0117-m03-owner-approval/proposal.md) và [CHG-0118](../CHG-0118-m05-owner-approval/proposal.md).

## 3. Căn cứ đo (2027-01-02, CPU)

Parity là max-abs so với TFLite gốc trên đầu vào có seed; requirements đo bằng onnxruntime 1.24.4, 1 luồng, fp32, Ryzen 9 9950X3D (WSL2).

| Model | Parity fp32 | Parity fp16 | Dung sai | p95 | RSS tăng |
|---|---|---|---|---|---|
| Detector | 6,1e-5 | 0,0678 | 0,1 | 0,96 ms | 32 MB |
| Landmark | 2,4e-4 | 0,105 | 0,5 | 6,93 ms | 42 MB |
| Segmenter | 1,1e-5 | 0,0065 | 0,02 | 3,38 ms | 29 MB |

Segmenter đạt IoU 1,000000 (fp32 và fp16, ngưỡng 0,98) trên chân dung vẽ có vùng người 31,7 % khung. Canary CPU của cả ba model đạt.

## 4. Quyết định này không bao gồm

- Kết luận về thông báo quyền riêng tư cho dữ liệu khuôn mặt (Luật 91/2025/QH15, NĐ 356/2025, DEC-026, BLK-011).
- Gate công bằng Monk (Hiến chương 7.4) và bộ eval ảnh thật.
- Số đo DirectML/VRAM: `providers` giữ `["cpu"]`, `min_vram_mb` vẫn là ước lượng.
- Việc đưa file ONNX vào installer hoặc lên CDN.
