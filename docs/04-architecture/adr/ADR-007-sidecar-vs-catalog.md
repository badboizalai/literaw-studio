# ADR-007 — Lưu edit: Sidecar vs Catalog
- **Chủ sở hữu:** Tech Lead | **Ngày:** 2026-12-16 | **Status:** Accepted
- **Liên kết:** [PROJECT_BRIEF](../../PROJECT_BRIEF.md), [01_ARCHITECTURE_OVERVIEW](../01_ARCHITECTURE_OVERVIEW.md)

## Context
Photographer VN thường copy ảnh giữa ổ cứng/máy khách/studio; không muốn catalog khổng lồ như Lightroom; cần mở thư mục là làm việc ngay; cần backup/chia sẻ dễ.

## Decision
**Sidecar `.literaw.json` cạnh ảnh là nguồn sự thật** (non-destructive). **SQLite chỉ là cache/index** (thumbnail, metadata lọc nhanh) — xóa được, tạo lại được. Không có "catalog" bắt buộc.

## Alternatives
| | Sidecar + cache | Catalog (LR/ Capture One) | XMP-only (chuẩn Adobe) |
|---|---|---|---|
| Di động | Cao (đi theo ảnh) | Thấp (catalog riêng) | Cao |
| Khả năng tra cứu | Qua index | Mạnh | Yếu |
| Tính năng riêng (mask AI, liquify field) | Tự do schema | Tự do | Hạn chế (crs) |
| Rủi ro hỏng | Từng file | Cả catalog | Từng file |
| Sync nhiều máy | Dễ (Dropbox/Drive) | Khó | Dễ |

## Consequences
- (+) Gọn, minh bạch, sao lưu dễ; phù hợp mục tiêu "nhẹ".
- (−) Quét thư mục lớn chậm hơn catalog → index SQLite + FS watcher, quét tăng dần.
- (−) Tìm kiếm xuyên thư mục hạn chế (v1 thêm "Collection" ảo lưu trong DB, xuất ra file `.lrcollection.json` khi cần).
- (−) Mất đồng bộ khi ảnh đổi tên ngoài app → `fast_hash` để re-link.
- Tương thích: **đọc/ghi preset .xmp**, tùy chọn ghi `rating/label` vào `.xmp` sidecar chuẩn để Bridge/LR đọc (v1).
