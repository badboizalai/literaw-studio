# Hợp đồng khung nhị phân — SPEC-F04 (REQ-F04-12)

Áp dụng cho mọi payload gửi qua `tauri::ipc::Channel<Bin>` dạng raw bytes (newtype `Bin` implement `tauri::ipc::IpcResponse` → `InvokeResponseBody::Raw` với `#[specta(transparent)]` + `#[specta(type = Any)]`, là tham số top-level của command — CHG-010). Little-endian. Preview frame Mode B (SharedBuffer) có header 32 B riêng do SPEC-F02/P11 định nghĩa nhưng **SHALL** bắt đầu bằng cùng 8 byte đầu (`magic`, `version`, `kind`, `flags`) để dùng chung parser.

## 1. Header chung (16 byte)
| Offset | Kiểu | Trường | Giá trị |
|---|---|---|---|
| 0 | `[u8;4]` | magic | `"LRAW"` (0x4C 0x52 0x41 0x57) |
| 4 | `u16` | version | `1` |
| 6 | `u8` | kind | xem §2 |
| 7 | `u8` | flags | bit0 = last-in-stream; bit1 = compressed (dự phòng, luôn 0 ở v1) |
| 8 | `u32` | seq | số thứ tự trong stream (tăng 1) |
| 12 | `u32` | body_len | số byte phần thân sau header |
Ràng buộc: `body_len == total_len − 16`; parser SHALL từ chối khung sai magic/version/độ dài (không throw ra UI, log warn).

## 2. Registry `kind`
| kind | Tên | Chủ sở hữu | Thân |
|---|---|---|---|
| 1 | HISTOGRAM | SPEC-P11/U03 (`dev_get_histogram`) | `u32 session_version` + `u16 bins (=256)` + `u16 channels (=4: R,G,B,L)` + `u32[channels][bins]` |
| 2 | THUMB_BATCH | SPEC-U02 (`lib_thumbs_stream`) | lặp: `u32 image_seq` (index trong yêu cầu; **không** dùng imageId string trong nhị phân), `u16 size_px`, `u8 format` (1=JPEG,2=WebP), `u8 _pad`, `u32 len`, `bytes[len]` |
| 3 | MASK_PREVIEW | SPEC-M01 | `u32 version`, `u16 w`, `u16 h`, `u8 format` (1=R8), `u8[3] _pad`, `u8[w*h]` |
| 4 | PREVIEW_FRAME_C | SPEC-F02/P11 (Mode C qua Channel, tùy chọn) | `u32 gen`, `u32 version`, `u16 w`, `u16 h`, `u8 level`, `u8 codec` (1=QOI,2=JPEG), `u16 _pad`, `bytes` |
| 5 | LANDMARKS | SPEC-M03 (`ret_face_landmarks_stream`) | `u16 count`, `u16 _pad`, lặp `count` lần: `u64 faceId`, `u16 n (=478)`, `u16 _pad`, `n × (f32 x, f32 y, f32 z)` chuẩn hóa analysis space |
| 6–127 | dự phòng | đăng ký bằng PR sửa bảng này | |
| 128–255 | thử nghiệm | chỉ build debug | |

## 3. Kích thước & tần suất
- Histogram: 16 + 12 + 4096 = 4 124 B; tối đa 10 Hz (01_ARCH §6.3).
- Thumbnail batch: ≤ 4 MB/khung; UI xử lý trong `requestIdleCallback`.
- Không gửi khung > 32 MB qua Channel; lớn hơn → custom protocol.

## 4. Custom protocol `literaw://` (quy ước chung)
| URL | Cache | Chủ sở hữu |
|---|---|---|
| `literaw://thumb/{imageId}/{size}?v={etag}` | `ETag = fast_hash ‖ sidecar_hash`, `Cache-Control: private, max-age=31536000, immutable` (có `v`) | SPEC-U02 |
| `literaw://mask/{sessionId}/{maskId}?v={version}` | `no-cache` + ETag | SPEC-M01 |
| `literaw://frame/{sessionId}/{gen}` | `no-store` | SPEC-F02/P11 |
Handler SHALL không phục vụ đường dẫn tệp tùy ý (chỉ ID nội bộ) — chống path traversal (07_SECURITY).

## 5. Parser TS (phác thảo)
```ts
export const enum FrameKind { Histogram = 1, ThumbBatch = 2, MaskPreview = 3, PreviewFrameC = 4 }
export function parseHeader(buf: ArrayBuffer) {
  const v = new DataView(buf);
  if (buf.byteLength < 16 || v.getUint32(0, false) !== 0x4c524157) return null;
  const version = v.getUint16(4, true), kind = v.getUint8(6), flags = v.getUint8(7);
  const seq = v.getUint32(8, true), bodyLen = v.getUint32(12, true);
  if (version !== 1 || bodyLen !== buf.byteLength - 16) return null;
  return { kind, flags, seq, body: new DataView(buf, 16, bodyLen) };
}
```
## 6. Kiểm thử
- TC-UNIT-IPC-006: proptest round-trip `FrameHeader` Rust; khung hỏng (magic sai, len sai, cắt ngắn) → `None`.
- TC-INT-IPC-008: không có base64 > 64 KB trong JSON; histogram nhận qua Channel.
