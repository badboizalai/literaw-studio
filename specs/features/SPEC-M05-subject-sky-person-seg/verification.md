---
id: VER-M05
spec: SPEC-M05
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-M05 (Mask AI chủ thể / trời / người)

> Skeleton. Ô `…` = chưa đo. Không đưa ảnh người thật chưa release vào báo cáo.

## 0. Cấu hình & quyết định
| Mục | Giá trị |
|---|---|
| Model (id@ver, sha256 rút gọn) | Segmenter … · Multiclass … · Track B trời … |
| Approval Legal (dataset Segmenter, Q9) | có/không — link … |
| Provider/precision | CPU fp32 … · DirectML fp32 … (ADR-013) |
| Bộ eval | chân dung … · phong cảnh … · sản phẩm … · Monk … |
| Quyết định phát hành (T-M05-11) | subject có người: tự động/gợi ý · sky: tự động/gợi ý |

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-M05-01 | 01, 09 | TC-INT-SEG-001 | … | … |
| AC-M05-02 | 02, 03, 13 | TC-GOLD-SEG-001, TC-INT-AI-005 | … | … |
| AC-M05-03 | 04, 13 | TC-GOLD-SEG-002 | … | … |
| AC-M05-04 | 05 | TC-GOLD-SEG-003 | … | … |
| AC-M05-05 | 06 | TC-INT-SEG-002 | … | … |
| AC-M05-06 | 07, 10 | TC-INT-SEG-003, TC-INT-AI-010 | … | … |
| AC-M05-07 | 08, 11 | TC-INT-SEG-004, TC-INT-AI-007, TC-INT-AI-014 | … | … |
| AC-M05-08 | 12 | TC-UNIT-SEG-001, TC-INT-SEG-005 | … | … |
| AC-M05-09 | 14 | TC-GOLD-SEG-004, TC-INT-AI-011 | … | … |
| AC-M05-10 | 15, 13 | TC-PERF-SEG-001, TC-PERF-SEG-002 | … | … |
| AC-M05-11 | 16 | TC-INT-SEG-006 | … | … |
| AC-M05-12 | 17 | TC-E2E-SEG-001, TC-E2E-011 | … | … |

## 2. Ngân sách (p95)
| Chỉ số | Tier A | Tier B | Tier C | CPU | Đạt |
|---|---|---|---|---|---|
| person_seg 3 lượt | … / ≤15 ms | … / ≤40 | … / ≤100 | … / ≤450 | … |
| classic_sky @2048 | … | … / ≤250 | … | … / ≤400 | … |
| saliency @2048 | … | … / ≤200 | … | … / ≤350 | … |
| Refine @4096 | … / ≤30 | … / ≤80 | … / ≤250 | … / ≤900 | … |
| Tổng một task | … / ≤0,2 s | … / ≤0,5 s | … / ≤1,0 s | … / ≤2,5 s | … |
| Cache hit | … / ≤50 ms | | | | … |
| Slider khi A05 nền CPU | ≤ +10 % | | | … | … |

## 3. Chất lượng (IoU α ≥ 0,5)
| Task | Mục tiêu / floor | CPU | GPU | Đạt |
|---|---|---|---|---|
| subject (có người) | 0,90 / 0,85 | … | … | … |
| person_seg | 0,90 / 0,85 | … | … | … |
| subject (không người, ≥ 70 % ảnh IoU ≥ 0,70) | gợi ý | … | — | … |
| sky classic | 0,88 / 0,85 | … | — | … |
| sky Track B | 0,92 / 0,90 | … | … | … |
| Boundary-F subject/person | 0,80 / 0,75 | … | … | … |
| Cây bị gán trời / mây mỏng bỏ sót | ≤ 5 % / ≤ 10 % | … | — | … |
| GPU vs CPU IoU | ≥ 0,98 | — | … | … |
Lát cắt trời: xanh, mây dày, hoàng hôn, sương, đêm, tán cây, dây điện, kiến trúc → …

## 4. Bias Monk (person/subject, IoU, CI95)
| Nhóm | n | person_seg | subject |
|---|---|---|---|
| 1–3 | … | … | … |
| 4–5 | … | … | … |
| 6–7 | … | … | … |
| 8–10 | … | … | … |
| Chênh max (gate ≤ 5, mục tiêu ≤ 3) | | … | … |

## 5. i18n / Tooltip / Guide / A11y
- [ ] vi/en `edit.mask.{subject,sky,background,person_all,ai_suggestion,ai_regenerated,sky_none,subject_none}`  - [ ] tooltip ≤ 80, mô tả trung thực khi cổ điển  - [ ] guide `#mask-ai`, `#mask-ai-tao-lai`  - [ ] aria-live

## 6. Hiến chương
- [ ] 1 không mạng/log  - [ ] 4.2 tham chiếu CPU  - [ ] 7.4 bias  - [ ] 8 không model YELLOW ship thiếu approval  - [ ] 9 clean-room (bài báo)  - [ ] 12 hạ cấp/fallback

## 7. Vấn đề tồn đọng & ngoại lệ
- Q1–Q10 → kết luận: …  · CHG FR-066 (nếu có): …

## 8. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  PO: ___  AI Eng: ___  Legal: ___
