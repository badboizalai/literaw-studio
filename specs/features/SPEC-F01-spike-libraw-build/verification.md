---
id: VER-F01
spec: SPEC-F01
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-F01 (Spike LibRaw build)

> Skeleton — điền trong T-F01-09. Ô `…` = chưa đo. Không điền ước lượng.

## 0. Câu trả lời spike
| Câu hỏi | Trả lời (Có/Không/Không kết luận) | Bằng chứng |
|---|---|---|
| SQ1 Route Windows DLL tái lập, ≤ 15'/≤ 2' | … | … |
| SQ2 `literaw-raw-sys` build cả 2 target, cùng phiên bản | … | … |
| SQ3 Mosaic hash + metadata trùng Win↔Linux | … | … |
| SQ4 cargo-xwin dùng được (D1/D2) | … / … | … |
| SQ5 Nghĩa vụ license thỏa được | … | `license-obligations.md` |
| **Quyết định** | **Go / No-Go** — route chính: … · route dev: … | ADR-011 (đề xuất) |

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-F01-01 | REQ-F01-01, 10 | TC-INT-SPKRAW-001 | … | … |
| AC-F01-02 | REQ-F01-02, 12 | TC-INT-SPKRAW-002, TC-PERF-SPKRAW-001 | … | … |
| AC-F01-03 | REQ-F01-03, 04, 11 | TC-INT-SPKRAW-003 | … | … |
| AC-F01-04 | REQ-F01-04 | TC-INT-SPKRAW-004 | … | … |
| AC-F01-05 | REQ-F01-05, 06 | TC-INT-SPKRAW-005, TC-INT-SPKRAW-006, TC-UNIT-SPKRAW-001 | … | … |
| AC-F01-06 | REQ-F01-07 | TC-INT-SPKRAW-007 | … | … |
| AC-F01-07 | REQ-F01-08 | TC-INT-SPKRAW-008 | … | … |
| AC-F01-08 | REQ-F01-09 | TC-INT-SPKRAW-009 | … | … |

## 2. Ngân sách & số đo
### 2.1 Build
| Route | Build OK | Lạnh (phút) | Ấm (phút) | DLL tên/kích thước | DLL phụ thuộc | Export `libraw_*` | LibRaw version/SHA | Ghi chú |
|---|---|---|---|---|---|---|---|---|
| A vcpkg | … | … | … | … | … | … | … | |
| B CMake submodule | … | … | … | … | … | … | … | |
| C cc build.rs | … | … | … | … (DLL?) | … | … | … | |
| L1 Linux submodule | … | … | … | `.so` … | … | … | … | |
| L2 Linux system | … | — | — | — | — | — | … | |
| D1 xwin nguồn | … | … | — | … | … | … | … | |
| D2 xwin prebuilt | … | … | — | — | — | — | … | |
Môi trường: runner image …, MSVC …, Windows SDK …, CMake …, vcpkg commit …, Rust …, máy WSL (CPU/RAM) ….

### 2.2 Giải mã
| File (camera, MP) | Win OK | Linux OK | `unpack` Win median/p95 (ms) | `unpack` Linux median/p95 (ms) | Peak RSS Win/Linux (MB) | Khác biệt Win↔Linux |
|---|---|---|---|---|---|---|
| RAF X-Trans … | … | … | … | … | … | … |
| ARW … | … | … | … | … | … | … |
| CR3 … | … | … | … | … | … | … |
| NEF … | … | … | … | … | … | … |
| DNG … | … | … | … | … | … | … |
| (hỏng) ARW cắt 50% | error=… | error=… | — | — | — | — |
| (hỏng) 0 byte | error=… | error=… | — | — | — | — |

### 2.3 Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Build Windows lạnh (route chọn) | ≤ 15 phút | … | windows-latest | … |
| Build Windows ấm (route chọn) | ≤ 2 phút | … | windows-latest | … |
| `cargo build -p literaw-raw-sys` WSL lạnh | ≤ 5 phút | … | … | … |
| Kích thước DLL + phụ thuộc | ≤ 5 MB | … | — | … |
| Khác biệt Win↔Linux | 0 | … | — | … |
| `unpack` 24 MP (tham khảo) | cảnh báo nếu > 500 ms | … | … | — |

## 3. Ma trận quyết định (điền từ plan §2.6)
| Tiêu chí | Trọng số | A | B | C | Ghi chú |
|---|---|---|---|---|---|
| Build DLL tái lập (Gate) | 20 | … | … | … | |
| Nhất quán Win↔Linux (Gate) | 20 | … | … | … | |
| License (Gate) | 15 | … | … | … | |
| Thời gian build (Gate ấm) | 10 | … | … | … | |
| Kiểm soát phiên bản | 10 | … | … | … | |
| Dev WSL | 10 | … | … | … | |
| cargo-xwin | 5 | … | … | … | |
| Bảo trì | 10 | … | … | … | |
| **Tổng** | 100 | … | … | … | |

## 4. i18n / Tooltip / Guide / A11y
- n/a (không UI). Ánh xạ mã lỗi LibRaw → `E_DECODE_*` đề xuất: …

## 5. Hiến chương
- [ ] 8.2 không GPL, link động  - [ ] 12.1 không panic xuyên FFI  - [ ] 12.2 `unsafe` có `// SAFETY:`  - [ ] 13.1 nhánh spike không merge  - [ ] 1.4 báo cáo không chứa đường dẫn đầy đủ

## 6. Vấn đề tồn đọng & ngoại lệ
- Câu hỏi mở Q1–Q7 → kết luận: …
- Defect `XPLAT_MISMATCH` (nếu có): …
- Việc chuyển sang SPEC-P01 / IMP-RAW-001: …

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  Legal (license): ___
