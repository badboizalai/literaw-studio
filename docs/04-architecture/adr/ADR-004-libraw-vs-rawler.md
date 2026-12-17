# ADR-004 — RAW decode: LibRaw vs rawler
- **Chủ sở hữu:** Tech Lead | **Ngày:** 2026-12-16 | **Status:** Accepted (LibRaw chính, rawler dự phòng/thử nghiệm)
- **Liên kết:** [PROJECT_BRIEF](../../PROJECT_BRIEF.md), [01_ARCHITECTURE_OVERVIEW](../01_ARCHITECTURE_OVERVIEW.md)

## Context
Cần hỗ trợ RAF (Bayer & X-Trans), ARW, CR2/CR3, NEF/NRW, RW2, ORF, DNG; camera mới ra liên tục (Fuji X-T50, GFX100S II, X-H2…).

## Decision
**LibRaw** (≥ 0.21/0.22) qua crate `literaw-raw-sys` (bindgen + `cc`, build tĩnh, **chỉ dùng `open_buffer/unpack` + metadata** (bề mặt API được phép; `dcraw_process` chỉ được dùng làm oracle dev/test, không ở đường chạy chính), tự demosaic/color trên GPU). Giấy phép LibRaw dùng **LGPL-2.1 / CDDL**: link động (DLL `libraw.dll`) hoặc tĩnh kèm thông báo + cho phép relink; chọn **DLL động** (`libraw.dll`) để thỏa LGPL đơn giản (nhánh LGPL-2.1, DEC-002, Q-F01-02; chi tiết build: ADR-011). `rawler` (Rust, từ dnglab, LGPL-2.1) tích hợp qua trait `RawDecoder` sau feature `rawler` để thử nghiệm/dự phòng.

## Alternatives
| | LibRaw | rawler | rawspeed (C++) | dcraw |
|---|---|---|---|---|
| Camera hỗ trợ | Rộng nhất, cập nhật nhanh | Tăng nhanh, thiếu vài body | Rộng, chậm cập nhật | Cũ |
| Ngôn ngữ | C++ (FFI) | Rust thuần | C++ | C |
| Cross-compile Windows | Cần clang-cl/xwin, rủi ro | Dễ nhất | Khó | – |
| An toàn bộ nhớ | trung bình | tốt | trung bình | kém |

## Consequences
- (+) Độ phủ camera; cộng đồng (pixls) quen; có metadata lens/WB/matrix.
- (−) FFI + C++ build là rủi ro số 1 khi cross-compile → CI windows-latest là đường chính, WSL dev dùng bản Linux (ADR-009).
- (−) LGPL: phải kèm thông báo, cho phép thay DLL; kiểm qua pháp lý (11-legal).
- Trait `RawDecoder` cô lập → có thể chuyển dần sang rawler khi đủ camera; chạy song song A/B trong CI với bộ RAW mẫu (so mosaic từng byte & metadata).
- Hạn chế: không dùng thuật toán demosaic của LibRaw cho đường chính (GPU của ta), chỉ dùng cho **tham chiếu test** (golden): `dcraw_process` được phép như oracle chỉ-dev (không phát hành). rawler không phát hành trong 1.0 (DEC-017); parser chạy thread riêng ở MVP, process riêng từ v1.1 (Q-P01-03; ADR-014).


> **DEC-002 (2026-12-16):** Trên Windows LibRaw **link động (DLL)**; Linux dev được phép tĩnh/hệ thống. Thay thế mọi câu nói khác trong ADR này.
