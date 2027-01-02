# ADR-010 — Mô hình giấy phép: mua đứt, offline ed25519
- **Chủ sở hữu:** Tech Lead | **Ngày:** 2026-12-16 | **Status:** Accepted
- **Liên kết:** [PROJECT_BRIEF](../../PROJECT_BRIEF.md), [01_ARCHITECTURE_OVERVIEW](../01_ARCHITECTURE_OVERVIEW.md)

## Context
Sản phẩm "mua đứt, offline-first" cho thị trường VN/Á (nhiều người dùng bản crack; nhưng cũng nhiều studio sẵn sàng trả nếu dễ dùng). Không được phép khóa dữ liệu người dùng; không bắt đăng nhập.

## Decision
- File license `license.lic` = `LRL1.<b64url(JCS payload)>.<b64url(sig)>` với chữ ký **Ed25519** (DEC-135, DEC-136); khóa công khai nhúng trong binary; khóa riêng offline (KMS/YubiKey).
- Kích hoạt **offline được hoàn toàn** (nhập file/mã); kích hoạt online tùy chọn (Worker) cho ràng buộc `seats` và khôi phục.
- `max_major`: license mua đứt cho một major version (1.x) + cập nhật trong major.
- Chưa có license: trial 14 ngày đầy đủ tính năng; khi hết trial hoặc bị thu hồi, chỉ thêm watermark nhẹ, giữ độ phân giải và quyền truy cập dữ liệu (DEC-181). License hợp lệ không hết hạn offline (DEC-140).
- Không có kill-switch từ xa làm mất khả năng mở/xuất ảnh đã làm.

## Alternatives
| | Offline ed25519 | Online-only subscription | Hardware dongle | Serial key đối chiếu server |
|---|---|---|---|---|
| Offline | ✔ | ✗ | ✔ | ✗ |
| Chống crack | Thấp–TB | Cao | Cao | TB |
| Trải nghiệm | Tốt | Phụ thuộc mạng | Tệ | TB |
| Chi phí vận hành | ~0 | Server | Phần cứng | Server |

## Consequences
- (+) Hợp với niềm tin "mua đứt, riêng tư", chi phí vận hành thấp, 1 file dễ chuyển máy.
- (−) Có thể bị chia sẻ/crack → giảm thiểu bằng giá hợp lý, giá trị cập nhật (preset, model), ràng buộc mềm theo máy khi online, watermark nhẹ sau trial; không bắt chặt gây phiền người mua thật.
- (−) Lộ khóa riêng = thảm họa → HSM/offline, quy trình xoay khóa (2 pubkey), ghi vào runbook 10-release-ops.
- Chi tiết kỹ thuật: 07_SECURITY_PRIVACY_ARCH §5.
