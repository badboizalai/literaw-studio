---
id: VER-F03
spec: SPEC-F03
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-F03 (Spike AI runtime)

> Skeleton — điền trong T-F03-08 từ `spikes/ai-bench/results/`. Ô `…` = chưa đo; không điền ước lượng.

## 0. Câu trả lời spike & quyết định
| Câu hỏi | Trả lời | Bằng chứng |
|---|---|---|
| SQ1 Chuyển đổi + parity (fp32/fp16), op tùy biến | … | … |
| SQ2 ORT+DML trên ma trận GPU (node rơi CPU, latency, VRAM) | … | … |
| SQ3 WinML từ Rust; chạy Win10 22H2 | … | … |
| SQ4 ORT CPU vs tract | … | … |
| SQ5 Kích thước gói vs NFR-021 | … | … |
| SQ6 Crash/fp16 sai/driver cần blocklist | … | … |
| **Quyết định** | mặc định: … · fallback: … · precision theo tier: … · luật §2.6 áp dụng: … | ADR-013 (đề xuất) |

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-F03-01 | REQ-F03-01, 11 | TC-INT-SPKAI-001 | … | … |
| AC-F03-02 | REQ-F03-02 | TC-INT-SPKAI-002 | … | … |
| AC-F03-03 | REQ-F03-03 | TC-INT-SPKAI-003 | … | … |
| AC-F03-04 | REQ-F03-04 | TC-GOLD-SPKAI-001, TC-GOLD-SPKAI-002 | … | … |
| AC-F03-05 | REQ-F03-05 | TC-PERF-SPKAI-001, TC-UNIT-SPKAI-001 | … | … |
| AC-F03-06 | REQ-F03-06 | TC-INT-SPKAI-004 | … | … |
| AC-F03-07 | REQ-F03-07 | TC-INT-SPKAI-005 | … | … |
| AC-F03-08 | REQ-F03-08 | TC-PERF-SPKAI-002 | … | … |
| AC-F03-09 | REQ-F03-09 | TC-INT-SPKAI-006 | … | … |
| AC-F03-10 | REQ-F03-10 | TC-PERF-SPKAI-003 | … | … |
| AC-F03-11 | REQ-F03-12 | TC-INT-SPKAI-007 | … | … |
| (unit) | — | TC-UNIT-SPKAI-002 | … | … |

## 2. Ngân sách & số đo
### 2.1 Chuyển đổi & parity (60 ảnh)
| Model | ONNX fp32 OK | Op tùy biến / xử lý | NME/IOD mean·p95 (fp32 vs TFLite) | IoU/lớp min (fp32) | fp16 vs fp32 (NME / IoU min) | Chênh NME giữa nhóm tông da | Đạt |
|---|---|---|---|---|---|---|---|
| face_detector | … | … | (box IoU …) | — | … | … | … |
| face_landmarks | … | … | … · … | — | … / — | … | … |
| selfie_multiclass_256 | … | … | — | bg … hair … body … face … clothes … other … | — / … | … | … |
Công cụ: tf2onnx/khác …, opset …, onnx …, LiteRT/TFLite …, Python ….

### 2.2 Máy đo
| Máy | CPU | RAM | GPU | VRAM | Driver | Windows build | ORT / DML / WinML | Ghi chú |
|---|---|---|---|---|---|---|---|---|
| M-I | … | … | … | … | … | … | … | |
| M-B | … | … | … | … | … | … | … | |
| M-A | … | … | … | … | … | … | … | |
| M-R | … | … | … | … | … | … | … | tùy chọn |
| M-10 | … | … | … | … | … | Win10 22H2 … | … | |
| CI | (runner) | … | WARP | — | — | … | … | ci-smoke |

### 2.3 Latency ấm p50/p95 (ms) — pre+infer+post; [cold session ms]
| Máy | Backend | Prec | Face pipeline | Selfie 256² | Node rơi CPU | Fallback? |
|---|---|---|---|---|---|---|
| M-I | O1 DML | fp32 | … [ … ] | … [ … ] | … | … |
| M-I | O1 DML | fp16 | … | … | … | … |
| M-I | O3 CPU | fp32 | … | … | — | — |
| M-I | O4 tract | fp32 | … | … | — | — |
| M-B | O1 DML | fp32/fp16 | … / … | … / … | … | … |
| M-B | O2 WinML | fp32 | … | … | … | … |
| M-B | O3 CPU | fp32 | … | … | — | — |
| M-B | O4 tract | fp32 | … | … | — | — |
| M-A | O1 / O2 / O3 | … | … | … | … | … |
| M-10 | O1 / O2 | … | … | … | … | … |
| CI | O1-WARP / O3 | fp32 | … | … | … | … |

### 2.4 Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Face pipeline p95 GPU (Tier B) | ≤ 30 ms | … | M-B | … |
| Face pipeline p95 CPU | ≤ 120 ms | … | M-B | … |
| Selfie p95 GPU (Tier B) | ≤ 25 ms | … | M-B | … |
| Selfie p95 CPU | ≤ 100 ms | … | M-B | … |
| Session cold (mỗi model) | ≤ 1,5 s | … | M-B | … |
| VRAM tăng (3 model) | ≤ 300 MB | … | M-B | … |
| RAM tăng (3 model, CPU) | ≤ 250 MB | … | M-B | … |
| Parity fp32 | NME ≤ 0,5% IOD; IoU ≥ 0,98 | … | — | … |
| Parity fp16 | NME ≤ 1,0% IOD; IoU ≥ 0,97 | … | — | … |
| Crash | 0 | … | tất cả | … |

### 2.5 Kích thước phân phối
| Thành phần | Byte | Ghi chú |
|---|---|---|
| onnxruntime.dll (DML build) | … | ORT … |
| DirectML.dll | … | DML … |
| WinML phụ thuộc (nếu có) | … | |
| face_detector + face_landmarks fp16 / fp32 | … / … | |
| selfie_multiclass fp16 / fp32 | … / … | |
| **Tổng runtime (không model)** vs 150 MB installer | … | NFR-021 |

## 3. Ma trận quyết định (từ plan §2.6)
| Tiêu chí | Trọng số | O1 | O2 | O3 | O4 |
|---|---|---|---|---|---|
| Parity mọi máy (Gate) | 25 | … | … | … | … |
| Win10 22H2 (Gate mặc định) | 15 | … | … | … | … |
| Latency Tier B (Gate mặc định) | 20 | … | … | … | … |
| VRAM/RAM | 10 | … | … | … | … |
| Kích thước | 10 | … | … | … | … |
| Rủi ro dài hạn | 10 | … | … | … | … |
| Độ phức tạp tích hợp | 10 | … | … | … | … |
| **Tổng** | 100 | … | … | … | … |

## 4. i18n / Tooltip / Guide / A11y
- n/a. Khuyến nghị UX (thông báo CPU fallback, dialog tải model): …

## 5. Hiến chương
- [ ] 1 offline (chạy khi chặn mạng)  - [ ] 1.3/1.4 không ảnh/đường dẫn rời máy  - [ ] 7.4 bộ parity đa tông da  - [ ] 8.3 lock gate, `dev_only`  - [ ] 12.1 lỗi EP/NaN không crash  - [ ] 13.1 nhánh spike không merge

## 6. Vấn đề tồn đọng & ngoại lệ
- Câu hỏi mở Q1–Q8 → kết luận: …
- Blocklist driver/precision đề xuất: …
- Doc cần sửa (04_AI_SUBSYSTEM, 02_DEV_ENV_WSL §10, IMP-AI-006, PROJECT_BRIEF "BiSeNet"): …
- Chuyển giao: SPEC-M02 (registry/backend), SPEC-M03 (face pipeline), SPEC-M04 (mask da Track A): …

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  AI Eng: ___  Legal: ___
