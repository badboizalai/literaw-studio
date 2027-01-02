---
id: VER-R05
spec: SPEC-R05
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-R05 (Liquify theo khuôn mặt)

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-R05-01 | REQ-R05-01, REQ-R05-26 | TC-UNIT-LIQ-001, TC-INT-LIQ-001 | Pass (T-R05-01, T-R05-08): validate sidecar, thứ tự `liquify_face` → `liquify_manual`, không chứa landmark/toạ độ trong sidecar hay log `tracing` (mục 3.8) | `crates/literaw-retouch/tests/liquify_params.rs`, `crates/literaw-app/tests/retouch_liquify_ipc.rs` |
| AC-R05-02 | REQ-R05-02, REQ-R05-03 | TC-UNIT-LIQ-002 | Pass (T-R05-03). Chưa có mã sản phẩm nào gọi | `crates/literaw-retouch/tests/liquify_mls.rs` |
| AC-R05-03 | REQ-R05-04 | TC-UNIT-LIQ-003, TC-GOLD-LIQ-001 | Một phần: TC-UNIT-LIQ-003 Pass sau CHG-0093 (9 slider đơn và tổ hợp qua `scale_to_caps`, mục 3.2). TC-GOLD-LIQ-001 chưa chạy. Chưa có mã sản phẩm nào gọi `scale_to_caps` | `crates/literaw-retouch/tests/liquify_mls.rs` |
| AC-R05-04 | REQ-R05-05, REQ-R05-06 | TC-UNIT-LIQ-004, TC-UNIT-LIQ-005 | TC-UNIT-LIQ-004 đạt trên TPS. TC-UNIT-LIQ-005 đạt sau CHG-0102, gồm điều kiện biên, gradient qua ô và độ ổn định giữa 24 MP và 61 MP (mục 3.6) | `crates/literaw-retouch/tests/liquify_mls.rs`, `crates/literaw-retouch/benches/liquify.rs`, [số đo](../../changes/CHG-0102-r05-ellipse-boundary/proposal.md) |
| AC-R05-05 | REQ-R05-07 | TC-UNIT-LIQ-006, TC-E2E-LIQ-001 | TC-UNIT-LIQ-006 đạt trên lưới 257² sau CHG-0102, gồm đầu vào n = 46 từng lỗi CI với MLS (mục 3.6). TC-E2E-LIQ-001 chưa chạy. Chưa có mã sản phẩm nào gọi | `crates/literaw-retouch/tests/liquify_guard.rs` |
| AC-R05-06 | REQ-R05-08 | TC-UNIT-LIQ-007 | Đạt, gồm hồi quy n = 46 với id_drift 0,049996 (mục 3.3). Chưa có mã sản phẩm nào gọi | `crates/literaw-retouch/tests/liquify_guard.rs` |
| AC-R05-07 | REQ-R05-09, REQ-R05-10 | TC-UNIT-LIQ-008, TC-INT-LIQ-002 | Pass (T-R05-04, T-R05-08): `LiquifyMetrics` thật (tính `disp_max_pct` theo IOD, không gồm mắt) + `ImageLiquifyMetrics` qua `ret_get_metrics` và `scale_to_caps` qua R06 `limit` (mục 3.3, 3.8) | `crates/literaw-retouch/tests/liquify_guard.rs`, `crates/literaw-app/tests/retouch_liquify_ipc.rs` |
| AC-R05-08 | REQ-R05-11 | TC-INT-LIQ-003, TC-E2E-LIQ-002 | Một phần: TC-INT-LIQ-003 Pass (T-R05-08). TC-E2E-LIQ-002 mới Pass ở mức component Vitest (`ConfirmFaceChange.svelte`: số ảnh/mặt/mức, Escape hủy). Hộp thoại chưa được gắn vào đâu: UI batch chưa cho chọn nhóm `liquify` nên chưa có mã sản phẩm nào gọi (T-R05-09) | `crates/literaw-app/tests/retouch_liquify_ipc.rs`, `ui/src/lib/panels/retouch/LiquifyPanel.test.ts` |
| AC-R05-09 | REQ-R05-12, REQ-R05-13, REQ-R05-14 | TC-UNIT-LIQ-009, TC-GOLD-LIQ-002 | Test chấp nhận đạt sau CHG-0102 (0,2815 px, mất khoảng 0,28 %). Hai ca mở rộng vẫn vượt ngưỡng hao hụt 20 % (mục 3.6). TC-GOLD-LIQ-002 thuộc T-R05-10 | `crates/literaw-retouch/tests/liquify_lines.rs` |
| AC-R05-10 | REQ-R05-15 | TC-INT-LIQ-004 | Pass (T-R05-08): mặt `profile`/`too_small`/`cut_by_frame`/thiếu landmark bị từ chối tạo lớp mới kèm `liquifyNotices`; lớp `unbound` giữ nguyên trong sidecar, không áp, báo `unbound` (mục 3.8) | `crates/literaw-app/tests/retouch_liquify_ipc.rs` |
| AC-R05-11 | REQ-R05-16, REQ-R05-17 | TC-E2E-LIQ-003, TC-UNIT-LIQ-010 | Một phần: TC-UNIT-LIQ-010 Pass (T-R05-06, mục 3.5). TC-E2E-LIQ-003 (T-R05-09, Chromium với IPC giả): mỗi lần kéo = một `begin`/`end` (một bước History). 60 FPS và undo trên core thật chưa đo | `ui/src/lib/panels/retouch/LiquifyPanel.test.ts`, `ui/e2e/retouch/liquify.spec.ts` |
| AC-R05-12 | REQ-R05-18, REQ-R05-19 | TC-GOLD-LIQ-003, TC-UNIT-LIQ-011 | Một phần: TC-UNIT-LIQ-011 Pass (CPU + WGSL trên Vulkan llvmpipe: `WarpUniforms` 48 B khớp naga, trường GPU lệch ≤ 0,000016 px, nghịch đảo ≤ 0,000016 px, bit-identical ở dịch 0 và hai lần chạy, Lanczos2 kẹp chống ringing khớp CPU < 0,001, dab GPU khớp CPU < 1e-6; mục 3.7). Chưa kiểm 3 lớp adapter phần cứng; TC-GOLD-LIQ-003 thuộc T-R05-10 | `crates/literaw-retouch/tests/liquify_mls.rs`, `crates/literaw-gpu/tests/warp_parity.rs`, `crates/literaw-core/src/graph/develop.rs` |
| AC-R05-13 | REQ-R05-20 | TC-INT-LIQ-005, TC-GOLD-LIQ-004 | Một phần: tile với halo `⌈max‖u‖⌉ + 3` khớp full-frame từng byte ở cả GPU warp lẫn N15 (`DevelopExecutor`, mục 3.7); bài 61 MP / 6 mặt và nối landmark thật thuộc T-R05-10 và T-R05-12 | `crates/literaw-core/src/graph/develop.rs`, `crates/literaw-gpu/tests/warp_parity.rs` |
| AC-R05-14 | REQ-R05-21 | TC-PERF-LIQ-001, TC-PERF-LIQ-002 | Một phần: probe release đã chạy trên WSL + Vulkan llvmpipe (mục 2 và 3.7); chưa có phần cứng GPU/CPU Tier A/B/C thật để kết luận ngân sách §5 | `crates/literaw-retouch/benches/liquify.rs`, `crates/literaw-gpu/tests/warp_parity.rs` |
| AC-R05-15 | REQ-R05-22 | TC-E2E-LIQ-004 | Một phần (T-R05-09): TC-E2E-LIQ-004 trên Chromium với IPC giả — `Shift+L` bật overlay, không ghi tham số; hàm vẽ có test Vitest. Sai số ≤ 1 px trên ảnh thật chưa đo | `ui/src/lib/panels/retouch/LiquifyPanel.test.ts`, `ui/e2e/retouch/liquify.spec.ts` |
| AC-R05-16 | REQ-R05-23 | TC-INT-LIQ-006 | Pass (T-R05-08): v1 trả `embed_sim: None` và bộ giữ hình học luôn áp; trait mock `FaceEmbedder` khi bật cờ trả `Some(sim)` trong bộ nhớ, không ghi sidecar/đĩa/log (mục 3.8) | `crates/literaw-retouch/src/liquify/metrics.rs`, `crates/literaw-app/tests/retouch_liquify_ipc.rs` |
| AC-R05-17 | REQ-R05-24 | TC-GOLD-LIQ-005, TC-E2E-LIQ-005 | Chưa chạy | |
| AC-R05-18 | REQ-R05-25 | TC-E2E-LIQ-006 | Một phần (T-R05-09): TC-E2E-LIQ-006 Pass vi/en trên Chromium với IPC giả (tool-leaf 4 trường, tooltip ≤ 80, bàn phím, trạng thái "đã giới hạn" bằng chữ + `aria-valuetext`); `pnpm i18n:check` 0 lỗi. Chưa thử NVDA | `ui/src/lib/panels/retouch/LiquifyPanel.test.ts`, `ui/e2e/retouch/liquify.spec.ts` |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Giải trường TPS lưới 65²/mặt | ≤ 3 ms CPU Tier B | p95 3,68 ms (tải máy ~24) / 15,83 ms (tải ~27) cho 173 điểm điều khiển; đo nghịch đảo + `id_drift` p95 0,105–0,118 ms (mục 3.7) | WSL, có tải song song | Chờ đo CPU Tier B không tải |
| Tìm λ_fold (cả bộ giữ hình học)/mặt | nằm trong 3 ms giải trường | p50 47–50 / p95 59–64 ms khi phải giới hạn; p50 3,7–5,3 ms khi không | WSL, tải máy ~25 | **Không đạt** trên máy này (khoảng 16 lần) |
| Warp preview fit-screen | ≤ 4 ms Tier B | 1500×1000 bilinear p95 6,30 ms (tải ~24) / 29,11 ms (tải ~27) | WSL Vulkan llvmpipe (phần mềm) | Chờ đo GPU Tier B thật |
| Liquify tay dab → frame | ≤ 16,7 ms Tier B (≥ 60 FPS) | dab + warp preview p95 7,62 ms (tải ~24) / 45,07 ms (tải ~27) | WSL Vulkan llvmpipe (phần mềm) | Chờ đo GPU Tier B thật |
| Export 24MP phần R05 | ≤ 0,12 s Tier B | 24 MP tile 512² Lanczos2 p95 0,289 s (tải ~24) / 1,124 s (tải ~27) | WSL Vulkan llvmpipe (phần mềm) | Chờ đo GPU Tier B thật |
| Phát hiện đoạn thẳng | ≤ 40 ms/ảnh | p50/p95 26,10/30,36 ms lần trước, p50 55,60–56,30 ms trong hai lần đo có tải biên dịch (SYN-LINES 2048×1365) | WSL, không phải Tier B | Hai lần đo có tải vượt 40 ms |
| VRAM đỉnh R05 @61MP | ≤ 64 MB | Chưa đo GPU thật (lưới 65² ≈ 34 KB/mặt, lưới tay ≤ 3 MB) | WSL llvmpipe | Chờ đo GPU thật |
| Trần tuyệt đối (9 slider) | ± 5 % tương đối | trung vị lệch −4,3 % đến +0,5 %; không mặt nào vượt trần quá 2,2 % | WSL, SYN-FACE 50 mặt | Đạt trên mặt tổng hợp |
| id_drift sau giới hạn | ≤ 0,05 | ≤ 0,05 trên 1000 tổ hợp ngẫu nhiên, dịch tới 4 lần trần | WSL, SYN-FACE | Đạt trên mặt tổng hợp |
| Độ cong đường nền (protect_lines) | ≤ 1 px | 0,28 px trên cảnh chấp nhận, tối đa 0,95 px qua 36 ca | WSL, SYN-LINES | Đạt |
| Bias Monk (% đổi bộ phận, tỉ lệ limited) | ≤ 5 điểm % | | | |

## 3. Golden/Ảnh
- Golden mới: `crates/literaw-testkit/tests/fixtures/{syn_face,syn_lines}/` và bộ golden `liquify` (50 mặt, SYN-LINES, G3 level 3) — người duyệt: ___
- Báo cáo spike T-R05-02 (similarity vs rigid vs TPS, lưới, ε): xem mục 3.1. Cấu hình khóa **không đạt**; [CHG-0093](../../changes/CHG-0093-r05-warp-field/proposal.md) (duyệt 2026-12-30) đổi sang TPS làm trơn, đã áp dụng ở mục 3.2–3.4.
- Báo cáo đánh giá ngưỡng nhận diện T-R05-04 (`id_drift`): xem mục 3.3. **Chưa kiểm chứng được** tương quan với đánh giá "nhận ra người".
- Báo cáo bias Monk T-R05-10 (`docs/08-qa/reports/monk-r05.md`): ___
- Báo cáo BAP T-R05-11 (`docs/08-qa/reports/bap-r05.md`, tự nhiên, nhận ra người, theo nhóm Monk): ___

### 3.1 Spike T-R05-02
Mã: `spikes/r05-mls` (`cargo run --release --manifest-path spikes/r05-mls/Cargo.toml -- report`). Dữ liệu: 30 mặt tất định từ `canonical_face_model`, mỗi mặt 17 slider đơn ở ±100 và 3 tổ hợp; px ở `face_w` = 1500. Chưa đo trên ảnh có model release (BLK-002) và chưa đo trên máy Tier B.

Slider đơn, hệ số theo contract. "Gập" là số trường hợp có det J ngoài [0,25; 4] trên 510 trường hợp, kiểm tại nút / giữa các nút. Các cột px và det lấy trên mặt có yaw ≤ 15°.

| Cấu hình | Năng lượng uốn p50 | Gợn giữa neo p95 (px) | det J giữa nút | Gập: nút / giữa nút | Sai lưới p95 (px) | `f∘b` MLS/TPS thuận p95 / max (px) | Giải p50 / p95 (ms) |
|---|---:|---:|---|---:|---:|---:|---:|
| Similarity 65², √ε = 0,002·W (khóa) | 2,8 | 5,4 | 0,31…1,97 | 0 / 14 | 9,7 | 15,7 / 23,8 | 1,36 / 1,65 |
| Rigid 65² | 2,9 | 5,3 | 0,14…2,04 | 0 / 29 | 11,8 | 23,2 / 28,6 | 1,26 / 1,37 |
| TPS 65² | 0,9 | 1,9 | 0,61…1,58 | 2 / 7 | 1,1 | 15,9 / 26,7 | chưa đo riêng |
| TPS 65², làm trơn 1e-4·W² | 0,9 | 1,9 | 0,62…1,57 | 1 / 5 | 1,0 | 15,7 / 25,5 | 2,71 / 3,98 |
| Similarity `w²` 65² | 2,8 | 1,9 | 0,33…2,15 | 0 / 13 | 4,3 | 10,3 / 17,7 | 1,41 / 1,70 |
| Similarity 33² | 1,1 | 5,0 | 0,42…1,77 | 0 / 1 | 21,6 | 13,6 / 21,2 | 0,34 / 0,48 |
| Similarity 129² | 5,5 | 5,4 | 0,26…2,15 | 17 / 31 | 3,1 | 16,2 / 25,6 | 5,03 / 5,60 |
| Similarity 65², √ε = 0,001·W | 2,9 | 5,4 | 0,31…1,98 | 0 / 14 | 9,8 | 15,7 / 23,9 | như dòng khóa |
| Similarity 65², √ε = 0,008·W | 2,2 | 5,4 | 0,38…1,90 | 0 / 8 | 8,2 | 15,2 / 23,1 | như dòng khóa |

% đổi bộ phận ở +100, trung vị 30 mặt, đo trên trường thật áp lên ảnh:

| Slider | Trần | Mô hình `d` (contract) | Similarity (khóa) | TPS làm trơn | TPS làm trơn, hệ số CHG-0093 |
|---|---:|---:|---:|---:|---:|
| `eye_size` | 15 | 15,0 | 12,5 | 14,3 | 14,3 |
| `eye_distance` | 6 | 6,0 | 5,7 | 6,0 | 6,0 |
| `face_width` | 10 | 10,5 | 10,1 | 10,5 | 9,8 |
| `jaw_vline` (thu hẹp) | 10 | 14,9 | 14,1 | 14,9 | 10,0 |
| `chin` | 9 | 7,3 | 7,1 | 7,3 | 9,0 |
| `nose_width` | 12 | 11,9 | 10,3 | 11,7 | 11,7 |
| `nose_length` | 6 | 5,9 | 4,8 | 6,0 | 6,0 |
| `mouth_size` | 10 | 10,0 | 8,9 | 9,8 | 9,8 |
| `smile` | 4 | 4,0 | 3,3 | 3,9 | 3,9 |

- `f` thuận theo contract không đạt ≤ 0,3 px với mọi phương pháp. Nghịch đảo số Newton của trường B-spline đạt 0,0000 px trên các trường hợp không gập; 478 landmark mất 0,12 ms (p95).
- Ảnh bàn cờ (`-- grid <thư-mục>`) của tổ hợp AC-R05-05 trên mặt chuẩn: Similarity có khía dọc hàm; TPS và Similarity `w²` trơn.
- Thời gian đo một luồng trên WSL khi máy tải 12–17. TPS ở lần đo trước có p95 2,76 ms nên chưa kết luận được với ngân sách 3 ms; T-R05-07 đo lại.

### 3.2 Trần tuyệt đối T-R05-03 (sau CHG-0093)
Lệnh: `cargo test -p literaw-retouch --test liquify_mls -- --nocapture`. Đo trên 478 landmark qua nghịch đảo số của trường B-spline áp lên ảnh, 50 mặt SYN-FACE tất định (`crates/literaw-testkit/tests/fixtures/syn_face/faces.rs`, yaw ≤ 15°, pitch ≤ 15°, roll ≤ 40°). Đạt khi trung vị trong trần ±5 % và không mặt nào vượt trần +10 % (tương đối).

| Slider | Trần (%) | Trung vị +100 / −100 (%) | Lớn nhất +100 / −100 (%) | Đạt |
|---|---:|---:|---:|---|
| `eye_size` | 15 | 14,35 / 14,42 | 14,65 / 14,70 | Có |
| `eye_distance` | 6 | 6,03 / 6,03 | 6,08 / 6,08 | Có |
| `face_width` | 10 | 9,82 / 9,82 | 9,97 / 9,97 | Có |
| `jaw_vline` | 10 | 10,00 / 10,00 | 10,01 / 10,01 | Có |
| `chin` | 9 | 9,01 / 9,00 | 9,03 / 9,03 | Có |
| `nose_width` | 12 | 11,90 / 11,89 | 11,97 / 11,99 | Có |
| `nose_length` | 6 | 6,03 / 6,00 | 6,13 / 6,05 | Có |
| `mouth_size` | 10 | 9,86 / 9,89 | 9,93 / 9,93 | Có |
| `smile` | 4 | 3,95 / — | 4,00 / — | Có |

Tổ hợp slider, `scale_to_caps` không kèm trần nào khác. Cột "trước" và "sau" là giá trị lớn nhất trên 50 mặt của bộ phận vượt trần nhiều nhất.

| Tổ hợp | Bộ phận | Trần (%) | Trước (%) | Sau (%) | λ nhỏ nhất |
|---|---|---:|---:|---:|---:|
| `mouth_size` +100, `smile` +100 | miệng | 10 | 11,93 | 10,00 | 0,838 |
| `face_width` −100, `jaw_vline` +100 | hàm | 10 | 18,89 | 9,99 | 0,529 |
| `chin` +100, `nose_length` −100 | cằm | 9 | 14,83 | 9,00 | 0,607 |
| Mọi slider +100 | miệng | 10 | 11,95 | 10,00 | 0,837 |
| Mọi slider −100, `smile` +100 | khoảng cách mắt | 6 | 6,06 | 6,00 | 0,990 |

- λ nhân chung mọi slider của mặt, nên tổ hợp `face_width` và `jaw_vline` ngược chiều mất gần nửa hiệu lực. So đúng trần cũng cắt nhẹ slider đơn vượt trần do sai số, ví dụ `nose_length` 6,13 %.
- Chưa có mã sản phẩm nào gọi `scale_to_caps`; T-R05-08 phải giải trường từ kết quả của nó khi kéo tay.

### 3.3 Bộ giữ hình học và ngưỡng `id_drift` T-R05-04
Lệnh: `cargo test --release -p literaw-retouch --test liquify_guard -- --ignored --nocapture`. 50 mặt SYN-FACE như mục 3.2, trường và ánh xạ thuận theo CHG-0093, chưa có liquify tay và chưa qua `scale_to_caps`. Mỗi ô là trung vị / lớn nhất; `id_drift` đo trước bộ giữ, `disp_max_pct` đo sau bộ giữ.

| Trường hợp | `id_drift` | `disp_max_pct` (% IOD) |
|---|---:|---:|
| `eye_size` +100 | 0,0111 / 0,0122 | 0,03 / 0,04 |
| `eye_distance` +100 | 0,0129 / 0,0132 | 0,03 / 0,04 |
| `face_width` +100 | 0,0221 / 0,0241 | 10,47 / 11,48 |
| `jaw_vline` +100 | 0,0162 / 0,0194 | 8,31 / 9,99 |
| `chin` +100 | 0,0141 / 0,0168 | 10,75 / 12,27 |
| `nose_width` +100 | 0,0092 / 0,0104 | 3,10 / 3,66 |
| `nose_length` +100 | 0,0193 / 0,0228 | 5,16 / 6,03 |
| `mouth_size` +100 | 0,0118 / 0,0137 | 3,77 / 4,61 |
| `smile` +100 | 0,0069 / 0,0075 | 3,13 / 3,78 |
| `face_width` −100, `jaw_vline` +100, `chin` −100 | 0,0350 / 0,0393 | 15,97 / 18,26 |
| Mọi slider +100 | 0,0387 / 0,0413 | 10,79 / 12,29 |
| Góc ±100 có trung vị `id_drift` lớn nhất trong 512 góc | 0,0523 / 0,0577 | 15,23 / 16,35 |

Không trường hợp nào gập. Góc xấu nhất bị giới hạn bởi identity ở 40/50 mặt.

- **Phần chưa làm được:** task yêu cầu tương quan giữa `id_drift` và đánh giá "nhận ra người". Chưa có ảnh người có model release (BLK-002), người đánh giá, hay model embedding đã qua `LicenseGate`. Ngưỡng 0,05 và trần level 0 / 0,015 / 0,025 / 0,035 vì vậy vẫn là giá trị khởi đầu; T-R05-11 (BAP) phải kiểm.
- **Trần tuyệt đối 0,05 chạm được bằng slider:** góc xấu nhất ở bảng đạt 0,0577 trước bộ giữ. Mặt nghiêng hơn 15° chưa đo.
- **Trần level của `id_drift` hiếm khi là trần quyết định với slider viền mặt:** quy tuyến tính, `face_width` ở trần level 3 (`disp_max_pct` 5 %) chỉ có `id_drift` khoảng 0,011.
- **`eye_distance` lọt trần level 1–3:** nó không đổi `disp_max_pct` (không gồm mắt) hay `eye_pct`, và `id_drift` ở +100 là 0,013, dưới trần level 1. `scale_to_caps` chỉ chặn được khi người gọi đặt trần riêng `part_pct["eye_distance"]`. Cần Trend Curator quyết định ở R06.
- **det J không đơn điệu theo λ:** có tổ hợp gập ở λ nhỏ dù không gập ở λ lớn hơn. Vì vậy mỗi bước nhị phân kiểm cả det J lẫn `id_drift` trên trường của đúng λ đó, không lấy min của hai lần tìm riêng.
- **Tái hiện lỗi CI n = 46.** Cùng bộ slider `[85, -100, -100, 100, 100, -23, 0, -24, 100]` và hệ số dịch `k = 1.8788831558369448` từ [log CI](https://github.com/badboizalai/literaw-studio/actions/runs/52938924662/job/163900464407). Trường MLS trả λ = 0,653924942. Tại λ + 0,002, det J nhỏ nhất là 0,249880. Tại λ + 0,01, det J lại hợp lệ trong [0,250874; 2,035407], với id_drift 0,047254, nên phép kiểm cực đại bị lỗi. Test `tc_unit_liq_006_007_ci_variant_46` phát lại đầu vào với TPS CHG-0093 và đạt tại λ = 0,686523438, det J trong [0,687504; 1,549016] và id_drift 0,049996. λ + 0,01 vi phạm bộ giữ TPS.
- **Hồi quy `scale_to_caps` n = 37, level 3.** Với `[100, 90, -100, -100, 100, 0, 10, -100, 100]`, lấy ước lượng tuyến tính làm cận trên trả λ = 0,412058. Tại λ + 0,01, mắt vẫn dưới trần 6 % (5,999578 %), và mọi trần khác cũng đạt. Tìm hai phía của ước lượng bằng số đo TPS sau khi cắt slider cho λ = 0,429857. Test `tc_unit_liq_008_tps_caps_can_fit_above_the_linear_estimate` đạt cả kiểm trần và kiểm λ + 0,01.
- **AC-R05-05:** riêng ba slider cực đoan không gập ở cả 50 mặt. Kiểm trên lưới 257² cho thấy Pucker 16 dab của test cũ tự gập ở cả 50 mặt (đáy det 0,01), nên test dùng 12 dab, mức mạnh nhất đã đo mà riêng Pucker chưa gập (bán kính 0,25·W). Khi đó 1/50 mặt cần λ_fold, và trường tổng sau giới hạn đạt det J ∈ [0,25; 4].
- **Chi phí** (`guard_cost_report`, một luồng, WSL tải ~25, không phải Tier B, hai lần chạy, p50): giải trường 2,6–3,7 ms; det J 257² 0,9–1,4 ms; nghịch đảo 478 điểm 0,14–0,22 ms. Cả bộ giữ là 3,7–5,3 ms khi không giới hạn và **47–50 ms** (p95 59–64 ms) khi phải tìm λ_fold, vì mỗi bước giải lại hệ. Ngân sách giữ nguyên 3 ms; T-R05-07 đo lại trên Tier B.

### 3.4 Đoạn thẳng nền và `protect_lines` T-R05-05
Lệnh: `cargo test -p literaw-retouch --test liquify_lines -- --nocapture` và `cargo test --release -p literaw-retouch --test liquify_lines -- --ignored --nocapture`. Cảnh tổng hợp SYN-LINES (`crates/literaw-testkit/tests/fixtures/syn_lines/scene.rs`, mặt chuẩn trước khung cửa dọc cách viền mặt 0,05·W, 0,2·W, 0,5·W, đường chéo và các vạch tương phản trên mặt/cổ/vai), `face_width = -100`, quy về export 6000×4000.

- **Phát hiện & loại người:** với `MaskClass::Person` (ngưỡng ≥ 0,5, giãn đĩa 3 px), phát hiện đủ 4 đường nền và loại toàn bộ đường trên mặt/cổ/vai (kể cả dưới nhiễu cảm biến σ ≈ 0,015); với fallback thiếu mask `person` (`face_oval` giãn 0,1·W + dải cổ hình học xoay theo hệ mặt), loại toàn bộ đường trong mặt và dải cổ, giữ các đường nền ngoài vùng giãn. Gộp cộng tuyến nối khe nhỏ trên nền và không gộp băng qua vùng người.
- **Test chấp nhận (1024×682 → 6000×4000).** Đo qua nghịch đảo số của trường B-spline áp lên ảnh. Khi tắt bảo vệ, đoạn gần nhất cong 54,06 px và có ba đoạn được đếm. Bật với dải ω cũ cho 2,63 px và mất 56,5 % hiệu ứng rộng mặt. Với 81 neo [CHG-0098](../../changes/CHG-0098-r05-protect-lines/proposal.md), λ_eff = 1, cong 0,28 px và mất 0,28 %, đạt cả hai ngưỡng.
- **Cache & tất định:** khóa `(a01_hash, excl_hash)` hit khi đổi tham số liquify và miss khi đổi mask; hai lần chạy trực tiếp cho kết quả giống hệt từng bit.
- **Thời gian phát hiện (2048×1365, release, một luồng).** Lần trước trên WSL tải ~6,8 đạt p50/p95 26,10/30,36 ms. Hai lần đo CHG-0098 có tải biên dịch cho 56,30/74,46 ms và 55,60/88,07 ms, vượt mục tiêu 40 ms. Recall ≥ 0,9 trên ảnh thật G3 "kiến trúc nền" (TC-GOLD-LIQ-002) thuộc T-R05-10.

**Đo mở rộng CHG-0098.** `cargo test --release -p literaw-retouch --test liquify_lines chg_0098_yaw_combinations_and_near_lines_report -- --nocapture` đo 36 ca với yaw 0°, 15°, 22,5°, 30°, khoảng cách danh nghĩa 0,05·W, 0,035·W, 0,015·W và ba tổ hợp. Cả ba đều dùng `face_width = -100`. Tổ hợp hàm/cằm thêm `jaw_vline = 100, chin = -100`. Tổ hợp mắt/miệng thêm `eye_size = 100, mouth_size = 100, smile = 100`. Dùng bộ giữ hình học, trước khi áp `scale_to_caps`. Đo độ cong trên các đoạn phát hiện và đường chuẩn gần nhất, quy về export 6000×4000.

34/36 ca đạt cả hai ngưỡng. Mọi ca đều qua kiểm Jacobian và phát hiện được đường gần nhất. Độ cong cao nhất là 0,95 px. Hai ca vượt ngưỡng mất 20 % độ đổi rộng mặt đều ở yaw 30°.

| Tổ hợp | Khoảng cách thực (`W`) | Cong (px) | Hao hụt (%) | λ_eff khi bật |
|---|---:|---:|---:|---:|
| Mắt/miệng | 0,0488 | 0,30 | **27,95** | 1,000 |
| Hàm/cằm | 0,0158 | 0,65 | **32,54** | 0,747 |

Mỗi ca thêm 81–94 neo. WSL có tải biên dịch cho p50/p95 giải một trường là 3,30/3,89 ms khi tắt và 5,82/6,98 ms khi bật, chưa tính tìm λ. Chưa đặt trần số neo vì ngay cả khi tắt bảo vệ, thời gian trên WSL đã vượt ngân sách Tier B. Kết quả Tier B và các cảnh có nhiều đoạn hơn còn chờ T-R05-07.

### 3.5 Liquify tay (`ManualGrid`, dab, codec, ghép trường) T-R05-06
Lệnh: `cargo test -p literaw-retouch --test liquify_manual` (10/10 Pass).

- **Dab & giới hạn:** kiểm quy ước dấu ngược `b_manual(v) = v + U_m(v)` cho `Push`/`Pucker`/`Bloat`, phạm vi cắt `r_b`, `Reconstruct` theo `1 − p'·0,35·K` (5 lượt quét trên lưới 24MP `750×500` giảm `‖U_m‖` ≥ 95 %); kẹp biên độ `0,15·cạnh ngắn` giữ hướng vector trên khung 3:2, 2:3 và 1:1; kiểm Jacobian cục bộ (vùng dab ± 2 ô, nhị phân 6 bước) giữ `det J ∈ [0,25; 4]` cho dab cực đoan và 64 chuỗi dab ngẫu nhiên (`proptest`).
- **Codec `f16q64+zstd+base64url`:** lưu 16-bit điểm cố định `i16` bước `1/65536` cạnh dài chuẩn hóa (`1/64 px` ở cạnh dài 1024 px), nén zstd mức 3, base64url chuẩn tắc không đệm. Sai số round-trip ≤ `1/128 px chuẩn hóa` (`≤ 1/64 px chuẩn hóa`) trên toàn dải `[-0,15; +0,15]` và trên lưới 24MP sau 50 dab; tái mã hóa giống hệt từng byte; cảnh báo `size_warning` khi nén > 0,75 MiB và từ chối `TooLarge` khi > 1 MiB.
- **Ghép trường:** xác minh `b(v) = b_faces(b_manual(v))` khớp đúng thứ tự (khác `b_manual(b_faces(v))`), lưới 0 là đồng nhất tuyệt đối, và `map_forward` nghịch đảo `map_inverse` sai < `1e-6`. Từ CHG-0093, trường mặt trong phép ghép lấy mẫu bằng cùng B-spline với số đo. Chưa nối vào GPU warp / IPC (thuộc T-R05-07 và T-R05-08).

### 3.6 Trường CPU sau CHG-0102 (T-R05-07)
- TC-UNIT-LIQ-005 chạy bằng `cargo test -p literaw-retouch --bench liquify -- --nocapture`. Trước khi thêm trọng số, probe tái hiện 0,00356539 px tại biên và 0,00352767 px ngoài elip. Sau khi thêm trọng số, dịch chuyển ngoài elip bằng đúng 0. Dịch chuyển và độ dốc tại biên đều dưới 5e-9 theo độ chính xác in của probe. Độ nhảy gradient qua ô là 0,00000329 px/px; chênh 24 MP và 61 MP là 0,00000043 điểm %.
- TC-UNIT-LIQ-006/007/008 đạt trên trường đã nhân trọng số. Jacobian giải tích khớp sai phân trong dải chuyển tiếp. Ca n = 46 có det J trong [0,687504; 1,549016]; bộ giữ chặn gập ở 1/50 ca slider cực đoan kết hợp Pucker. TC-UNIT-LIQ-003 đạt lại cho slider đơn và tổ hợp qua `scale_to_caps`; phần CPU của TC-UNIT-LIQ-011 có sai số nghịch đảo tối đa 1,3e-6 px.
- TC-UNIT-LIQ-009 đạt trên SYN-LINES: cong 54,0596 px khi tắt và 0,2815 px khi bật, mất khoảng 0,28 % hiệu ứng đổi rộng mặt. Báo cáo mở rộng CHG-0098 vẫn đạt 34/36 ca, với cùng hai ca yaw 30° mất 27,95 % và 32,54 % (mục 3.4).

### 3.7 WGSL warp/dab, tích hợp N15 và đo hiệu năng T-R05-07
- **WGSL layout & parity** (`cargo test -p literaw-gpu --test warp_parity -- --nocapture`, adapter `llvmpipe (LLVM 22.1.2, 256 bits)` trên Vulkan): `WarpUniforms` đúng 48 B và khớp offset từng trường qua `naga`; sai lệch trường GPU so với CPU tham chiếu tối đa `0,000016 px` (≤ 0,02 px); sai số nghịch đảo tối đa `0,000016 px` (≤ 0,3 px); hai lần chạy giống nhau từng byte và dịch chuyển 0 giữ nguyên bit gốc; Lanczos2 kẹp chống ringing nằm trọn trong `[−0,25; 1,5]` trên biên bậc thang và khớp CPU `< 0,001`; tile với halo `⌈max‖u‖⌉ + 3` khớp full-frame từng byte; `manual_dab.wgsl` (Push/Pucker/Bloat/Reconstruct) khớp `ManualGrid::apply_dab` `< 1e-6`.
- **N15 & halo** (`cargo test -p literaw-core --lib n15_liquify`): `DevelopExecutor::with_liquify_warp` áp R05 cuối N15 theo khóa snapshot `retouch`, cộng halo R05 vào `pre_n17_halo`, và tile export khớp full-frame settled từng byte. Việc nối `FaceSet`/`face_ref`/lưới thật từ tầng app sang executor thuộc T-R05-12.
- **Probe hiệu năng release** (`cargo test --release -p literaw-retouch --bench liquify -- --include-ignored --nocapture` và `cargo test --release -p literaw-gpu --test warp_parity -- --include-ignored --nocapture`, WSL có tải worker song song, không phải Tier B thật):
  - Lần 1 (tải ~24): `65² TPS` (173 điểm điều khiển) p95 `3,677 ms`, nghịch đảo 478 landmark + `id_drift` p95 `0,105 ms`; `llvmpipe` `1500×1000` bilinear p95 `6,300 ms`, `dab + preview` p95 `7,621 ms`, export 24 MP tile `512²` Lanczos2 p95 `288,602 ms`.
  - Lần 2 (tải ~26,8): `65² TPS` p95 `15,828 ms`, nghịch đảo + `id_drift` p95 `0,118 ms`; `llvmpipe` preview p95 `29,106 ms`, `dab + preview` p95 `45,067 ms`, export 24 MP p95 `1124,464 ms`.
- **Phần còn mở:** parity trên 3 lớp adapter phần cứng (DX12/Vulkan/Metal) và đo ngân sách §5 + VRAM đỉnh @61 MP trên phần cứng Tier A/B/C thật (không tải).

### 3.8 Số đo và IPC T-R05-08
- **Số đo (`crates/literaw-retouch/src/liquify/metrics.rs`):** `solve_and_measure_face`, `measure_face`, `measure_image_lines`, `overlay_geometry`, trait `FaceEmbedder` (mặc định tắt ở v1). `cargo test -p literaw-retouch --lib liquify::metrics` (3/3 Pass).
- **IPC & Session (`crates/literaw-app/tests/retouch_liquify_ipc.rs`, 5/5 Pass):**
  - `TC-INT-LIQ-001`: validate `liquify_face`/`liquify_manual`, thứ tự lớp `liquify_face` → `liquify_manual`, `ret_liquify_brush_{begin,append,end,cancel}` (1 History/nét, cancel không ghi), `ret_liquify_overlay` không đổi `paramsVersion`, custom `Debug` che toạ độ và log `tracing` không rò rỉ toạ độ.
  - `TC-INT-LIQ-002`: `ret_get_metrics` trả `LiquifyMetrics` thật (có `disp_max_pct` theo IOD, không gồm mắt) + `imageLineBendMaxPx`/`imageLineBendCount`, phối hợp `scale_to_caps` qua `literaw_retouch::guard::limit` (`LimitSource::Sync`).
  - `TC-INT-LIQ-003`: `ret_apply_auto` (Studio trên 3 mặt) không tạo/sửa lớp liquify; `liquify_apply_external` yêu cầu xác nhận rõ ràng trước khi ghi, áp quy tắc 1 mặt DEC-106 cho đồng bộ và áp trần cứng qua `scale_to_caps`.
  - `TC-INT-LIQ-004`: mặt `profile`/`too_small`/`cut_by_frame`/thiếu landmark báo `liquifyNotices` và không tạo lớp mới; lớp `unbound` giữ nguyên trong sidecar khi sửa lớp khác, không áp và báo `unbound`.
  - `TC-INT-LIQ-006`: v1 luôn trả `embed_sim: None` với bộ giữ hình học hoạt động; trait mock `FaceEmbedder` khi bật cờ trả giá trị trong bộ nhớ và không lưu sidecar/log.
- **Hợp đồng & quyền:** `API_VERSION` tăng lên `0.57.0`, `gen-contracts` và `capability-audit` sạch; UI `bootstrap.test.ts` và `SkinPanel.test.ts` xanh (9/9). `SkinBackend` sản phẩm đã được gắn khi mở ảnh (`session/skin/production.rs`, bổ sung cho T-R01-10), chưa kiểm liquify bằng model thật. UI `LiquifyPanel.svelte` đã nối ở T-R05-09 (PR #778).

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key (khớp `locale.schema.json` F05)  - [ ] tooltip (thang mới Q6)  - [ ] guide `07-tao-dang-khuon-mat-va-co-the#liquify-mat` (9 slider v1)  - [ ] bàn phím/tương phản

**T-R05-09 (UI, WSL):** `pnpm check`, `pnpm lint`, `pnpm i18n:check` xanh; `retouch/*.spec.ts` 12/12 trên Chromium với IPC giả (CI `pnpm e2e` không chạy thư mục này). Còn mở:
- Vạch trần ngữ cảnh + lực cản mới có ở `eye_size` (33 ≈ 5 %). Các trần khác tính theo `disp_max_pct`, và trần Context Profile chưa có IPC.
- `SkinBackend` sản phẩm đã cung cấp mặt/đường nền/kích thước phân tích cho R05 (`session/skin/production.rs`), kiểm trên DNG tổng hợp (`open_image_ipc`); chưa kiểm bằng model thật trên ảnh thật (T-R05-12).
- `perf.spec.ts` (JS ban đầu ≤ 250 000 byte gzip) đã đỏ sẵn trên `origin/main` (287 924); task này thêm khoảng 1,8 KB chuỗi i18n.

## 5. Hiến chương
- [ ] Điều 1, 2, 3, 4, 5, 6, 7.1, 7.3, 7.4, 8, 9, 10, 11, 12 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Đã duyệt Gate S1/S2 tại [CHG-0089](../../changes/CHG-0089-approve-face-liquify/proposal.md) (Q1–Q12 đã đóng).
- Bằng chứng còn chờ trước khi bật cờ phát hành `retouch_liquify_v1`:
  1. **FTO RISK-018 (DEC-082):** xác nhận bằng văn bản của Legal cho MLS (Schaefer 2006) và Hough xác suất.
  2. **Spike T-R05-02 & đo hiệu năng Windows/GPU (T-R05-07):** đo TPS lưới 65² và chi phí tìm λ_fold so với ngân sách §5 theo tier thật; TPS trên 3 ms thì dùng phương án thay thế của CHG-0093.
  3. **BLK-002 / Monk / BAP (T-R05-04, T-R05-10, T-R05-11):** đủ ≥ 30 mặt hợp lệ có model release cho mỗi nhóm Monk và đạt gate công bằng + BAP "tự nhiên"/"nhận ra người".
  4. **Đợt đồng bộ tài liệu sau:** cập nhật `specs/README.md`, `06_CONSISTENCY_DECISIONS.md` và mô tả BR-012 (chuyển mẫu số `disp_max_pct` theo IOD — DEC-080).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
