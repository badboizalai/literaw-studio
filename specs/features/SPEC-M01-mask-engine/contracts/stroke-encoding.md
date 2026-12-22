# Mã hóa nét cọ `lrs1` — SPEC-M01 (dùng lại bởi M06 cho vùng tô heal/remove)

| Mục | Nội dung |
|---|---|
| Mục đích | Lưu điểm nét cọ gọn trong sidecar JSON (P13) mà vẫn chính xác và tất định |
| Trạng thái | Draft (REQ-M01-17, REQ-M01-18) |

## 1. Dạng chuỗi
`"pts": "lrs1:" + base64url_no_pad(payload)`. Tiền tố `lrs1` = phiên bản mã hóa; bản sau dùng `lrs2` (loader giữ `lrs1` mãi mãi).

## 2. Payload (little-endian)
```
flags u8            bit0 = có pressure; bit1..7 = 0 (dự trữ, khác 0 → lỗi)
n varint (LEB128)   số điểm, 1 ≤ n ≤ 4096
điểm 0:  x u16, y u16, [p u8]
điểm k≥1: dx zigzag-varint, dy zigzag-varint, [p u8]     (dx = x_k − x_{k−1} theo i32)
```
- `x = round(u_x · 65535)`, `y = round(u_y · 65535)` với `u` ở khung O (REQ-M01-02); giải mã `u = x / 65535`.
- `p = round(pressure · 255)`; không có bit0 ⇒ pressure = 1.
- Kích thước điển hình: điểm đầu 4–5 B, các điểm sau 2–4 B ⇒ ≈ 3 B/điểm.

## 3. Quy tắc
- Bộ mã hóa SHALL đơn giản hóa polyline trước (Ramer–Douglas–Peucker, dung sai 0,25 px L0 khung O, giữ điểm đầu/cuối và điểm có Δpressure > 8/255) rồi mã hóa.
- Giải mã SHALL kiểm: tiền tố, base64url hợp lệ, `n` trong giới hạn, không tràn u16 khi cộng dồn delta, không thừa byte; lỗi → `E_INVALID_ARG{path, reason:'stroke_decode'}` (khi qua IPC) hoặc bỏ nét + `warn` (khi nạp sidecar, REQ-P13-08), không panic. Fuzz ≥ 10 phút nightly.
- Round-trip: `decode(encode(pts))` = điểm sau RDP và lượng tử; `encode(decode(s)) = s` byte-identical (chuẩn tắc: varint ngắn nhất).
- Ngân sách: tổng độ dài chuỗi `pts` của mọi thành phần brush (M01) và vùng tô (M06) trong một sidecar ≤ 2 MiB; > 1,5 MiB cảnh báo (REQ-M01-18).

## 4. Ví dụ
Nét 3 điểm (0,5;0,5,p=1) → (0,5005;0,5,p=0,9) → (0,501;0,5002,p=0,8):
`x0=32768,y0=32768,p=255; dx=33,dy=0,p=230; dx=33,dy=13,p=204` → payload 1+1+5+3+3 = 13 B → `"lrs1:AQOAAIAA_0IA5kIazA"` (minh họa; giá trị thật sinh bởi test vector T-M01-02).

## 5. Trường `raster` của thành phần `brush` (sau Gộp nét)
Không phải `type` riêng (giữ enum `mask_envelope` P02 — CHG-0028): Gộp nét đặt `raster` vào chính thành phần `brush` và làm rỗng `strokes`; nét vẽ sau đó tích lũy lên `A₀ = raster` (REQ-M01-18).
`"raster": {"w": W, "h": H, "fmt": "r8", "data": "zst1:" + base64url(zstd(level 9, R8 hàng-trước))}`; cạnh dài ≤ 2048, cùng tỉ lệ khung O; giải nén có giới hạn W·H ≤ 4 194 304 và tỉ lệ nén ≤ 1:1000.
