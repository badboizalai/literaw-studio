---
id: VER-P11
spec: SPEC-P11
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-P11

> Skeleton — điền khi các task Done. Ô trống = chưa chạy; không điền ước lượng.

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-P11-01 | REQ-P11-01 | TC-UNIT-PYR-001 | Chưa chạy | |
| AC-P11-02 | REQ-P11-02, -03 | TC-PERF-PYR-001, TC-PERF-PYR-002 | Chưa chạy | |
| AC-P11-03 | REQ-P11-04 | TC-INT-PYR-001 | Chưa chạy | |
| AC-P11-04 | REQ-P11-05 | TC-E2E-PYR-001 | Chưa chạy | |
| AC-P11-05 | REQ-P11-06 | TC-UNIT-PIPE-005, TC-UNIT-PYR-002 | Chưa chạy | |
| AC-P11-06 | REQ-P11-07, -08 | TC-PERF-PYR-003, TC-INT-PYR-002 | Chưa chạy | |
| AC-P11-07 | REQ-P11-09 | TC-INT-PYR-003 | Chưa chạy | |
| AC-P11-08 | REQ-P11-10 | TC-UNIT-PYR-003, TC-INT-PYR-004 | Chưa chạy | |
| AC-P11-09 | REQ-P11-11 | TC-INT-PIPE-015, TC-INT-PYR-005 | Chưa chạy | |
| AC-P11-10 | REQ-P11-12 | TC-INT-PYR-006 | Chưa chạy | |
| AC-P11-11 | REQ-P11-13 | TC-PERF-PYR-004, TC-UNIT-PYR-004 | Chưa chạy | |
| AC-P11-12 | REQ-P11-14 | TC-UNIT-PIPE-004, TC-UNIT-PYR-005 | Chưa chạy | |
| AC-P11-13 | REQ-P11-15, -17 | TC-INT-PIPE-009, TC-GOLD-PYR-001 | Chưa chạy | |
| AC-P11-14 | REQ-P11-16 | TC-INT-PYR-007, TC-PERF-PYR-005 | Chưa chạy | |
| AC-P11-15 | REQ-P11-18 | TC-GOLD-PYR-002, TC-INT-PIPE-010 | Chưa chạy | |
| AC-P11-16 | REQ-P11-19 | TC-PERF-PYR-005 | Chưa chạy | |
| AC-P11-17 | REQ-P11-20 | TC-INT-PYR-008 | Chưa chạy | |
| AC-P11-18 | REQ-P11-21 | TC-INT-PIPE-014, TC-INT-PYR-009 | Chưa chạy | |
| AC-P11-19 | REQ-P11-22 | TC-INT-PIPE-012, TC-GOLD-PYR-003 | Chưa chạy | |
| AC-P11-20 | REQ-P11-23 | TC-INT-PYR-010 | Chưa chạy | |
| AC-P11-21 | REQ-P11-24 | TC-INT-PYR-011 | Chưa chạy | |
| AC-P11-22 | REQ-P11-25, -26 | TC-PERF-PYR-006 | Chưa chạy | |
| AC-P11-23 | REQ-P11-27 | TC-PERF-PYR-007 | Chưa chạy | |
| AC-P11-24 | REQ-P11-28 | TC-UNIT-UI-003, TC-INT-PYR-012 | Chưa chạy | |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-PYR-001…005, TC-INT-PYR-001…012, TC-GOLD-PYR-001…003, TC-PERF-PYR-001…007, TC-E2E-PYR-001.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Spike T-P11-01: phân rã mở 24MP (unpack/upload/binning/L3/L2/sink) | (tham khảo) | | Tier B, Iris Xe | |
| Ảnh nhúng hiển thị p95 | ≤ 300 ms | | Tier B | |
| Mở RAW → khung đầu 24MP / 61MP p95 | < 1,5 s / < 2,5 s | | Tier B, SSD | |
| RAF X-Trans 40MP nén (X-T5) | ≤ 3,0 s p95 (Q-P11-01) | | Tier B | |
| Zoom 1:1 tile đầu / pan | ≤ 200 ms / ≥ 55 FPS | | Tier B | |
| Slider Low trên iGPU p95 | ≤ 33 ms | | Iris Xe | |
| VRAM preview 24MP / 61MP | ≤ 1,5 GB / ≤ 3 GB | | Tier B | |
| RAM edit 24MP / 61MP / 102MP | ≤ 800 MB / ≤ 1,5 GB / ≤ 1,8 GB | | Tier B | |
| Export render 24MP / 61MP | ≤ 0,9 / 2,3 s dGPU; ≤ 2,5 / 6,5 s Iris Xe; ≤ 9 / 24 s CPU | | | |
| Export VRAM đỉnh (102MP) | ≤ 0,45 GB | | Tier B | |
| Hủy export | ≤ 200 ms | | | |
| Device lost phục hồi | < 3 s | | | |
| Soak 500 mở/đóng | RAM +< 5 %, VRAM ±32 MB | | Tier B | |
| RAM idle sau 60 s không session | < 400 MB | | Tier B | |

## 3. Golden/Ảnh
| Bộ | Tiêu chí | Kết quả |
|---|---|---|
| Tile vs full — chỉ node cục bộ | ΔE00 max ≤ 0,1 | |
| Tile vs full — có node global | ΔE00 p99 ≤ 0,3; không đường nối | |
| Tile 512² vs 1024² | ±1 LSB 16-bit | |
| Preview L2 vs export (G-PYR 12 ảnh) | ΔE00 p95 ≤ 1,0; SSIM ≥ 0,98 | |
| L2 vs L0 thu nhỏ | ΔE00 mean ≤ 1,0 | |
| Cùng adapter / khác adapter | bit-identical / ±1 LSB 8-bit | |

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key `view.zoom.*`, `view.status.*`, `common.settings.performance.*`  - [ ] tooltip 4 trường  - [ ] `aria-live` trạng thái tải  - [ ] `prefers-reduced-motion`

## 5. Hiến chương
- [ ] Điều 1.1, 1.4, 2, 3.1, 3.4, 4, 12.1, 13

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-P11-01…09 đã chốt ở CHG-0020 (spec §9). Theo dõi: CHG cộng thêm `'loading'` vào `SPEC-F04` trước T-P11-04 (Q-P11-03); đồng bộ NFR-001/FR-006/`02_IMAGE_PIPELINE` §3 ở đợt sync tài liệu.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Image Scientist: ___  PM: ___
