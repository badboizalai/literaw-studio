---
id: ADR-014
status: accepted
date: 2026-12-17
deciders: []              # Tech Lead, Security
---
# ADR-014 — `literaw-decoder`: tiến trình con riêng làm pool decode thumbnail qua IPC

## Bối cảnh
DEC-018: NFR-040 yêu cầu cô lập parser RAW nhưng kiến trúc là single-process; LibRaw (C++) chạy cùng process với file không tin cậy. SPEC-U02 cần pool decoder cho thumbnail (Q-U02-11); SPEC-P01 chọn thread riêng cho decode đầy đủ ở MVP (Q-P01-03).

## Quyết định
1. **`literaw-decoder` là tiến trình con riêng** (pool 1–2) chạy LibRaw decode/thumbnail; app gọi qua IPC (DEC-018, Q-U02-11). Crash hoặc file hỏng không làm sập app; RAM được cách ly.
2. **Pool thumbnail của SPEC-U02 = pool `literaw-decoder`**.
3. **Parser RAW cho decode đầy đủ (SPEC-P01): thread riêng (cpu-pool) ở MVP**, kèm fuzz + crash handler; **tách process ở v1.1** (Q-P01-03). NFR-040 sửa thành "thread riêng ở MVP, process riêng ở v1.1".
4. rawler không phát hành trong 1.0 (DEC-017); LibRaw vẫn DLL động (ADR-004, ADR-011).

## Hệ quả
- (+) Cô lập lỗi/bộ nhớ cho đường thumbnail (nhiều file, nhiều rủi ro nhất).
- (−) Thêm giao thức IPC, vòng đời tiến trình (khởi động, restart khi crash, timeout), đóng gói thêm binary trong installer.
- (−) Chi phí sao chép dữ liệu thumbnail qua IPC; đo so với ngân sách DEC-024 (≥ 50/s, 150/s khi cache).

## Liên kết
DEC-018, DEC-017, DEC-024; Q-U02-11, Q-P01-03; NFR-040; SPEC-U02, SPEC-P01; ADR-004, ADR-011.
