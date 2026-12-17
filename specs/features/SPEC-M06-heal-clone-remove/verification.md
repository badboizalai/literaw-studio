---
id: VER-M06
spec: SPEC-M06
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-M06 (Heal / Clone / Xóa vật thể)

> Skeleton. Ô `…` = chưa đo. Không đưa ảnh người thật chưa release vào báo cáo.

## 0. Cấu hình & quyết định
| Mục | Giá trị |
|---|---|
| Vị trí node (Q1) | N04R (CHG-006) — DEC-063 · CHG-006 P02 … · CHG-006 P13 … |
| Model inpaint (id@ver, sha256 rút gọn) | … (hoặc "không — engine cổ điển") |
| Approval Legal dataset Places2/FFHQ (Q2) | có/không — link … |
| FTO PatchMatch (Q5) | … |
| Provider/precision | CPU fp32 … · DirectML fp32 … (ADR-013) · DFT trên DirectML (Q4) … |
| Poisson miền (Q6) | tuyến tính / log — spike S-M06-2 … |
| Quyết định mặc định `engine:auto` (T-M06-15) | … |

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-M06-01 | 01, 16, 19 | TC-UNIT-HEAL-001, TC-INT-HEAL-001 | … | … |
| AC-M06-02 | 02, 12 | TC-INT-HEAL-002 | … | … |
| AC-M06-03 | 02 | TC-UNIT-HEAL-002 | … | … |
| AC-M06-04 | 03 | TC-UNIT-HEAL-003 | … | … |
| AC-M06-05 | 04, 05 | TC-UNIT-HEAL-004, TC-UNIT-HEAL-005 | … | … |
| AC-M06-06 | 06, 14 | TC-UNIT-HEAL-006, TC-GOLD-HEAL-001 | … | … |
| AC-M06-07 | 07, 08, 09 | TC-INT-INPT-001, TC-INT-AI-004 | … | … |
| AC-M06-08 | 10 | TC-INT-INPT-002 | … | … |
| AC-M06-09 | 11, 15 | TC-PERF-HEAL-001, TC-INT-HEAL-003 | … | … |
| AC-M06-10 | 13 | TC-GOLD-HEAL-002, TC-INT-HEAL-004 | … | … |
| AC-M06-11 | 14 | TC-INT-HEAL-005 | … | … |
| AC-M06-12 | 17 | TC-INT-HEAL-006 | … | … |
| AC-M06-13 | 18 | TC-UNIT-HEAL-007 | … | … |
| AC-M06-14 | 20 | TC-INT-HEAL-007 | … | … |
| AC-M06-15 | 21 | TC-E2E-HEAL-001 | … | … |
| AC-M06-16 | 22 | TC-E2E-HEAL-002, TC-GOLD-HEAL-003 | … | … |

## 2. Ngân sách (p95, 24MP)
| Chỉ số | Tier A | Tier B | Tier C | CPU | Đạt |
|---|---|---|---|---|---|
| Spot heal r ≤ 50 px | … / ≤10 ms | … / ≤40 | … / ≤80 | … / ≤150 | … |
| Kéo handle r ≤ 100 px | … / ≤16 | … / ≤33 | … / ≤60 | — | … |
| Vá L0 heal r = 500 px | … / ≤50 | … / ≤150 | … / ≤400 | … / ≤1 000 | … |
| Remove classic 200² | — | — | — | … / ≤1,5 s | … |
| Remove classic 1 000² | — | — | — | … / ≤8 s | … |
| Remove ai 200² end-to-end | … / ≤0,5 s | … / ≤1,0 | … / ≤2,0 | … / ≤4 | … |
| Remove ai ROI 512² suy luận | … / ≤0,2 s | … / ≤0,6 | … / ≤1,5 | … / ≤3 | … |
| Kết quả tạm | … / ≤60 ms | … / ≤150 | … / ≤300 | … / ≤400 | … |
| Ghép 100 vá / tile | … / ≤2 ms | … / ≤5 | … / ≤10 | … / ≤40 | … |
| VRAM đỉnh inpaint | … / ≤1,0 GB | … | … | — | … |

## 3. Chất lượng
| Chỉ số | Ngưỡng | Classic | AI | Đạt |
|---|---|---|---|---|
| PSNR bộ kết cấu | ≥ 24 dB | … | … | … |
| Patch dùng lại > 20 lần | ≤ 5 % | … | — | … |
| PSNR lỗ 64 px da (TC-INT-AI-004) | ≥ 30 dB | … | … | … |
| Đường nối ΔE00 p95 vành 4 px | ≤ 1,5 | … | … | … |
| σ nhiễu vùng lấp / vành | ±20 % | … | … | … |
| Preview vs export ROI SSIM / ΔE00 p95 | ≥ 0,98 / ≤ 1,0 | … | … | … |
| Tile parity ΔE00 max | ≤ 0,1 | … | … | … |
| Đánh giá người: trung vị / % ≤ 2 / % lặp | xem AC-M06-16 | … | … | … |

## 4. Tất định & parity
| Kiểm tra | Kết quả |
|---|---|
| CPU 2 lần bit-identical (heal/clone/classic) | … |
| Classic 1 vs 8 luồng bit-identical | … |
| GPU vs CPU heal/clone ΔE00 max | … |
| AI DirectML vs CPU SSIM vùng lấp | … |

## 5. Riêng tư & license
| Kiểm tra | Kết quả |
|---|---|
| Mạng = 0 byte (TC-INT-HEAL-007) | … |
| Log không toạ độ/đường dẫn | … |
| `speclint models --profile release`: không entry inpaint YELLOW ship | … |

## 6. Sai lệch & quyết định còn treo
- …
