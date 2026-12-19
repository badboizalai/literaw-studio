# Hợp đồng nháp `PreviewSink` / `FrameSource` (SPEC-F02)

| Mục | Nội dung |
|---|---|
| Mục đích | Ranh giới hiển thị preview giữa core (wgpu) và UI (WebView2/WebKitGTK) — đủ để spike đo; bản chốt chuyển SPEC-F04 + IMP-UI-003 sau ADR-012 (accepted 2026-12-19) |
| Trạng thái | Draft (chốt sau spike T-F02-07, 2026-12-19; ADR-012 đã accepted 2026-12-19 (CHG-0024); còn chờ SPEC-F04/IMP-UI-003 tiếp nhận) |
| Liên quan | `01_ARCHITECTURE_OVERVIEW.md` §6.2, `05_API_CONTRACTS.md` §5 (event `dev://preview-frame`), §13 (kênh nhị phân) |

## 1. Rust (crate dự kiến: `literaw-app`, trait ở `literaw-core` để mock)
```rust
/// Đơn vị khung đã tone-map, sẵn sàng hiển thị (RGBA8 sRGB, premultiplied = false).
pub struct FrameHandle<'a> {
    pub session_id: SessionId,
    pub gen: u32,            // tăng đơn điệu theo phiên; UI bỏ khung gen cũ
    pub params_version: u64, // khớp paramsVersion của mutation (05_API_CONTRACTS §1)
    pub level: u8,           // mức pyramid (P11); spike = 0
    pub is_final: bool,      // false = khung tương tác (có thể ½ res), true = khung settled
    pub width: u32, pub height: u32, pub stride: u32,
    pub dirty: Option<Rect>, // vùng thay đổi (brush); None = toàn khung
    pub pixels: FramePixels<'a>, // CPU-mapped slice (B/C) hoặc GPU texture view (A)
}

pub enum SinkKind { SharedBuffer, ProtocolQoi, ProtocolJpeg, ChannelRaw, NativeSurface }

pub struct SinkCaps { pub kind: SinkKind, pub max_w: u32, pub max_h: u32, pub zero_copy_gpu: bool, pub bit_exact: bool }

pub trait PreviewSink: Send {
    fn caps(&self) -> SinkCaps;
    /// Không chặn quá 1 ms; nếu không có slot trống → trả `Err(SinkError::Busy)` và scheduler giữ khung mới nhất.
    fn present(&mut self, frame: FrameHandle<'_>) -> Result<(), SinkError>;
    /// UI báo đã dùng xong slot (B) — các mode khác no-op.
    fn release(&mut self, slot: u8);
    fn resize(&mut self, width: u32, height: u32) -> Result<(), SinkError>;
}

#[derive(thiserror::Error, Debug)]
pub enum SinkError { #[error("busy")] Busy, #[error("unsupported: {0}")] Unsupported(&'static str), #[error("io: {0}")] Io(String) }

/// Capability probe khi khởi động: thử theo thứ tự ưu tiên do ADR-012 (accepted) chốt; ghi lý do fallback.
pub fn probe_sink(win: &tauri::WebviewWindow, prefer: &[SinkKind]) -> (Box<dyn PreviewSink>, Vec<(SinkKind, String)>);
```
Không panic trong `present`; lỗi → `SinkError` → log + fallback (Constitution 12.1).

## 2. Header SharedBuffer / khung nhị phân (32 byte, little-endian)
| Offset | Kiểu | Trường | Ghi chú |
|---|---|---|---|
| 0 | u32 | `magic` | `0x4C525046` ("LRPF") |
| 4 | u32 | `width` | px |
| 8 | u32 | `height` | px |
| 12 | u32 | `stride` | byte/hàng (≥ width×4) |
| 16 | u16 | `format` | 1 = RGBA8 sRGB; 2 = RGBA16F (dự phòng) |
| 18 | u16 | `flags` | bit0 `is_final`, bit1 `has_dirty` |
| 20 | u32 | `gen` | |
| 24 | u64 | `params_version` | |
| 32 | … | pixel data | `stride × height` byte |
(05_API_CONTRACTS §13 ghi "header 32 B {magic,w,h,stride,format,gen,version}" — bố cục trên hiện thực đúng 32 B; cần cập nhật doc khi chốt.)
Dirty rect (nếu có) gửi trong payload sự kiện, không trong header.

## 3. Sự kiện & lệnh (theo 05_API_CONTRACTS, spec Q4)
- Event `dev://preview-frame` payload: `{ sessionId, gen, paramsVersion, slot?: number, w, h, level, final, dirty?: {x,y,w,h}, url?: string }` — `slot` cho B; `url` (`literaw://frame/{sessionId}/{gen}`) cho C1/C2; C3 dùng `Channel` riêng (payload = header + pixel).
- Command `preview_release_slot {sessionId, slot}` (chỉ B; spike) — sẽ xem xét gộp vào `dev_set_viewport`/kênh riêng ở SPEC-F04.
- Ring: 3 slot; trạng thái slot: `Free → Writing (Rust) → Ready (event gửi) → InUse (JS upload) → Free (release)`.

## 4. JS (`ui/src/lib/canvas/frameSource.ts`)
```ts
export interface FrameMeta { sessionId: string; gen: number; paramsVersion: number; w: number; h: number; level: number; final: boolean; dirty?: {x:number;y:number;w:number;h:number} }
export interface FrameSource {
  readonly kind: 'sharedbuffer' | 'protocol-qoi' | 'protocol-jpeg' | 'channel-raw';
  /** Gọi cb với pixel RGBA8 (Uint8Array view, KHÔNG được giữ sau cb trả về) hoặc ImageBitmap (JPEG). */
  start(cb: (meta: FrameMeta, px: Uint8Array | ImageBitmap) => void): Promise<void>;
  stop(): void;
}
```
Renderer WebGL2 (`canvas/glView.ts`) nhận `FrameSource` bất kỳ; pan/zoom hoàn toàn trong WebGL (không round-trip Rust).

## 5. Bất biến (test trong spike và sau này)
1. Không hiển thị khung có `gen` nhỏ hơn khung đã hiển thị (no time-travel).
2. Không đọc slot đang `Writing` (no tearing).
3. RGBA8 bit-exact từ readback tới texture (B, C1, C3); C2 lossy được miễn kiểm pixel.
4. `present` không chặn render thread > 1 ms.

## 6. Chốt sau spike (T-F02-07, theo ADR-012 (accepted))
- Tập sink MVP: `SinkKind::SharedBuffer` (Windows, chính) và `SinkKind::ChannelRaw` (fallback + Linux dev). `ProtocolQoi`, `ProtocolJpeg` bỏ (C1/C2 trượt G1/G2 trên M-A); `NativeSurface` không vào MVP (overlay DOM không vẽ đè được, IMP-GPU-020 Phase 5).
- `probe_sink` thứ tự: `[SharedBuffer, ChannelRaw]`; thiếu `ICoreWebView2_17`/`ICoreWebView2Environment12` hoặc tạo buffer lỗi → `ChannelRaw` + ghi lý do (REQ-F02-06).
- JS `FrameSource.kind` MVP: `'sharedbuffer' | 'channel-raw'`.
- Ring: 3 slot (đo M-A R2: 0 lỗi/300 khung, 180.8 khung/s). Header 32 B §2 giữ nguyên cho cả B và C3.
- Event B đo được ≤ 104 B JSON; C3 không dùng event cho pixel (payload `Channel` = header + pixel).
- `level`/`is_final` giữ lại: dùng cho chính sách ½ res khi kéo nếu B trượt G1 trên M-B (S2 chưa đo).
