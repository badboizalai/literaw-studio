---
id: CHG-0020
title: Duyệt SPEC-P11-preview-pyramid-memory (đóng câu hỏi mở Q-P11-01..09, đồng bộ hợp đồng, Draft→Approved)
spec: SPEC-P11-preview-pyramid-memory
status: Approved
owner: Tech Lead
---
# CHG-0020 — Duyệt SPEC-P11-preview-pyramid-memory (Gate S1/S2)

> Thực hiện theo ủy quyền duyệt của chủ dự án (tiền lệ `8dd2b61` / `CHG-0001`). Toàn bộ câu hỏi mở `Q-P11-01`…`Q-P11-09` trong `specs/features/SPEC-P11-preview-pyramid-memory/spec.md` được đóng, đối chiếu với mã đã merge (`crates/`), `docs/07-engineering/01_REPO_STRUCTURE.md`, `06_CONSISTENCY_DECISIONS.md` và các spec đã `Approved` (`SPEC-F01`…`F06`, `SPEC-P01`…`P10`, `SPEC-P13`, `SPEC-U02`), sau đó chuyển `SPEC-P11` sang `Approved` (`spec.md` v0.3, `plan.md` v0.2 `Approved`, `tasks.md` `Active`). Không sửa spec `Approved` nào, không sửa `specs/README.md` hay `06_CONSISTENCY_DECISIONS.md` (để đợt đồng bộ sau).

## 1. Quyết định đóng câu hỏi mở (Q-P11-01…09)

| Câu hỏi | Quyết định | Căn cứ & tác động |
|---|---|---|
| **Q-P11-01** (Ngưỡng mở RAF X-Trans nén ≥ 40MP) | **Ngưỡng riêng ≤ 3,0 s p95** cho khung pipeline đầu; ảnh nhúng ≤ 300 ms p95 vẫn bắt buộc; NFR-001/002 giữ nguyên cho định dạng khác. | Phương án spec đề xuất, dựa trên số đo F01 (unpack X-T5 median 1,81 s). Ghi vào REQ-P11-03, AC-P11-02, §5, `verification.md`. `06_CONSISTENCY_DECISIONS` ghi mục này "chờ PO quyết" — chốt ở đây theo ủy quyền, phạm vi chỉ P11; `SPEC-P01` (AC-P01-14) không sửa, lệch số đo P01 xử lý bằng CHG riêng. |
| **Q-P11-02** (FR-006 "ΔE ≤ 3" ảnh nhúng ↔ render) | **Tiêu chí chặn = crossfade 120–200 ms không nháy, lệch ≤ 1 px CSS; ΔE00 chỉ đo và báo cáo.** | Phương án spec đề xuất (REQ-P11-05, AC-P11-04): ảnh nhúng mang picture style của máy, render mặc định không mô phỏng look. Cũng thuộc danh sách "chờ PO" ở 06 — câu chữ FR-006 đồng bộ ở đợt sync. |
| **Q-P11-03** (`dev://render-state` thiếu `'loading'`) | **CHG cộng thêm nhỏ vào `SPEC-F04`** (`events.md`, minor `apiVersion`, REQ-F04-20) trước phần event của T-P11-04; bỏ phương án tạm `'rendering'` sau feature flag. | Cùng mẫu CHG-0017 (`lut_missing`). Mã đã merge (`crates/literaw-app/src/ipc/events.rs`) chưa có `RenderState`, nên thêm giá trị không phá vỡ gì. |
| **Q-P11-04** (Tile vs full: 0,1 vs 0,3) | **DEC-045**: max ≤ 0,1 khi chỉ có node cục bộ; p99 ≤ 0,3 khi có node toàn cục. | Đã có trong REQ-P11-17/AC-P11-13. |
| **Q-P11-05** (Crate `windows` cho DXGI) | **DEC-053**: crate `windows` đã vào BOM; dùng `IDXGIAdapter3::QueryVideoMemoryInfo` dưới `cfg(windows)`; `cargo deny check` khi T-P11-06 thêm phụ thuộc trực tiếp; lỗi hoặc Linux → ngân sách bảo thủ theo tier. | `windows` đã có trong `Cargo.lock` qua phụ thuộc bắc cầu. T-P11-06 thêm `crates/literaw-core/Cargo.toml` vào `Files`. |
| **Q-P11-06** (`max_sessions` mặc định 3 trên máy 8 GB) | **Giữ mặc định lưu = 3** (`SPEC-U09` `settings.schema.json`, 06 §7); **giá trị hiệu lực = 1 khi RAM tổng < 12 GiB** bất kể cài đặt. | Phương án thận trọng nhất cho NFR-016/017; khớp `memory-budget.json` (`when_ram_below_bytes` 12 GiB). |
| **Q-P11-07** (Anchor hướng dẫn zoom/máy yếu) | **Dùng anchor đã có** `03-chinh-sua-co-ban#che-do-su-dung` (zoom), `12-cau-hoi-thuong-gap#faq-loi` (hiệu năng); anchor chuyên biệt bổ sung sau. | Hai anchor có trong `docs/05-ux/user-guide/vi/`; không chặn duyệt. |
| **Q-P11-08** (Phím tắt zoom) | **Thuộc `SPEC-U04`** (REQ-U04-04: `Z`, `Ctrl+0/1/+/-`, qua ShortcutRegistry U01); P11 chỉ định nghĩa key `view.zoom.*`. | Tránh hai spec cùng sở hữu một phím. |
| **Q-P11-09** (Vị trí resize khi export) | **DEC-046**: resize trong resample tuyến tính N17; N19 chỉ còn output sharpening. | Nhất quán `SPEC-P10` Q-P10-09 (Approved, CHG-0019). `plan.md` §2.7 cập nhật. |
| Câu hỏi ẩn trong `plan.md` §2.2 bước 4 ("Q: luôn phát lại khung refine") | **Luôn phát lại một khung refine** (`gen` mới, `is_final=true`) khi L1 được thay bằng bản demosaic đầy đủ. | Đơn giản, tất định; không cần so sánh "thay đổi nhìn thấy được". |

## 2. Đồng bộ với mã đã merge & spec Approved

- **Vị trí mã:** không có crate `literaw-pipeline` (`01_REPO_STRUCTURE`: `PipelineGraph`/`NodeCache`/`RenderScheduler` ở `literaw-core`, đã merge `crates/literaw-core/src/graph/`). Đổi `crates/literaw-pipeline/**` → `crates/literaw-core/**` trong `plan.md`, `tasks.md`, contracts (cùng cách `SPEC-P10`). Shader `crates/literaw-gpu/src/kernels/downsample2x.wgsl` → `crates/literaw-gpu/shaders/pyramid/downsample2x.wgsl`. Command `crates/literaw-app/src/commands/dev_view.rs` → `crates/literaw-app/src/ipc/commands.rs` (DEC-162).
- **Half-size:** bỏ `binning.wgsl` của P11 (trùng); dùng half-size superpixel của P03 (`shaders/demosaic/halfsize.wgsl`, T-P03-06; Q-P03-12: P03 cấp L0 + half-size, P11 dựng L1–L4).
- **Kiểu trong contracts** (`pyramid_types.rs`, `memory_budget.rs`): `literaw_pipeline::graph` → `literaw_core::graph::{Quality, RenderRequest, Roi}`; `literaw_core::cancel::CancellationToken` (không tồn tại) → `tokio_util::sync::CancellationToken` (như P02); `SessionId` `u64` → `String` và `params_version` `u64` → `u32` (`ParamsVersion`), khớp `RenderRequest{session_id: String, rev: u32}` của P02 và `events.rs` đã merge; `TileKey` bỏ `Copy`; `SessionResidency`/`MemoryLedger::reserve` nhận `&str`.
- **Event `dev://degraded`:** REQ-P11-11 tách `low_memory` (bậc 2–3) và `cpu_fallback` (bậc 4), khớp comment `DegradeStep` và `DegradeReason` đã merge; REQ-P11-21 phát `gpu_switch` khi người dùng đổi GPU (CHG-009, F04 `events.md`), `gpu_lost` khi device lost.
- **IPC `dev_memory_stats`:** byte báo theo MiB `u32` (IPC không dùng `u64`, DEC-162).
- **Mã lỗi:** `E_CANCELLED`, `E_OOM`, `E_GPU_DEVICE_LOST`, `E_EXPORT_DISK`, `E_PERMISSION`, `E_DECODE_*` đều có trong `crates/literaw-app/src/ipc/error.rs`; không thêm mã mới.
- **i18n:** `view.zoom.fit` có sẵn trong `locales/{vi,en}.json`; `view.status.*` và `common.shell.degraded.*` thuộc U01, `common.settings.performance.{preview_quality,threads,max_sessions}` đã liệt kê ở U09 — tên key khớp, không đổi.
- **`tasks.md`:**
  - Thay mọi `Depends` dạng `SPEC-xxx` bằng ID task có thật: T-P11-01 → `T-F01-04, T-P01-04, T-F02-06, T-P02-11`; T-P11-04 → `T-P01-04, T-P01-08, T-P03-06, T-P02-13`; T-P11-05 → `T-U04-03`; T-P11-08 → `T-P13-08`; T-P11-09 → `T-P03-17`; T-P11-12 → `T-P05-11, T-P05-17`.
  - Bổ sung phụ thuộc thiếu: T-P11-07 + `T-P02-15, T-F04-05`; T-P11-11 + `T-P10-08` (`source_bbox`); T-P11-15 + `T-F04-04, T-F04-05`.
  - T-P11-16 đổi routing `haiku` → `sonnet` (task có mã sản phẩm `prefetch.rs`).
  - Front matter `tasks.md` → `Active`; cả 17 task giữ `Trạng thái: Todo`.

## 3. Rủi ro còn lại & theo dõi

1. **Ngoại lệ NFR cho X-Trans (Q-P11-01) và tiêu chí FR-006 (Q-P11-02)** được `06_CONSISTENCY_DECISIONS` ghi "chờ PO quyết"; ở đây chốt theo ủy quyền. Đợt sync cần đăng ký DEC và sửa `02_NFR`/FR-006/RTM; `SPEC-P01` AC-P01-14 (RAF 26MP ≤ 400 ms) vẫn lệch số đo F01, cần CHG riêng cho P01.
2. **CHG cộng thêm vào `SPEC-F04`** (`render-state: 'loading'`) phải duyệt trước phần event của T-P11-04.
3. **Draft còn dùng `literaw-pipeline`** (`SPEC-P12` `RowSink`, M03, M04, L05) phải đổi sang `literaw-core` khi các spec đó được duyệt.
4. **Đo thực:** toàn bộ ngân sách thời gian/bộ nhớ (§5) chưa có số đo; spike T-P11-01 xác nhận phân rã mở ảnh và ngưỡng X-Trans.
