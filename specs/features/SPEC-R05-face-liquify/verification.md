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
| AC-R05-01 | REQ-R05-01, REQ-R05-26 | TC-UNIT-LIQ-001, TC-INT-LIQ-001 | Một phần: TC-UNIT-LIQ-001 Pass (T-R05-01); TC-INT-LIQ-001 chưa chạy. Kiểu tham số chưa được mã sản phẩm nào gọi | `crates/literaw-retouch/tests/liquify_params.rs` |
| AC-R05-02 | REQ-R05-02, REQ-R05-03 | TC-UNIT-LIQ-002 | Pass (T-R05-03). Chưa có mã sản phẩm nào gọi | `crates/literaw-retouch/tests/liquify_mls.rs` |
| AC-R05-03 | REQ-R05-04 | TC-UNIT-LIQ-003, TC-GOLD-LIQ-001 | **Không đạt**: 6/9 slider đạt trần; `face_width`, `jaw_vline`, `chin` và tổ hợp mọi slider không đạt (mục 3.2), test giữ nguyên dung sai và đang `#[ignore]` chờ CHG-0093. TC-GOLD-LIQ-001 chưa chạy | `crates/literaw-retouch/tests/liquify_mls.rs` |
| AC-R05-04 | REQ-R05-05, REQ-R05-06 | TC-UNIT-LIQ-004, TC-UNIT-LIQ-005 | Một phần: TC-UNIT-LIQ-004 Pass (T-R05-03); TC-UNIT-LIQ-005 chưa chạy | `crates/literaw-retouch/tests/liquify_mls.rs` |
| AC-R05-05 | REQ-R05-07 | TC-UNIT-LIQ-006, TC-E2E-LIQ-001 | Một phần: TC-UNIT-LIQ-006 Pass tại nút lưới (T-R05-04, mục 3.3); gập giữa các nút chưa được kiểm (CHG-0093); TC-E2E-LIQ-001 chưa chạy. Chưa có mã sản phẩm nào gọi | `crates/literaw-retouch/tests/liquify_guard.rs` |
| AC-R05-06 | REQ-R05-08 | TC-UNIT-LIQ-007 | Pass (T-R05-04). Chưa có mã sản phẩm nào gọi | `crates/literaw-retouch/tests/liquify_guard.rs` |
| AC-R05-07 | REQ-R05-09, REQ-R05-10 | TC-UNIT-LIQ-008, TC-INT-LIQ-002 | Một phần: TC-UNIT-LIQ-008 Pass (T-R05-04) với số đo dựng trong test; `LiquifyMetrics` thật và TC-INT-LIQ-002 thuộc T-R05-08 | `crates/literaw-retouch/tests/liquify_guard.rs` |
| AC-R05-08 | REQ-R05-11 | TC-INT-LIQ-003, TC-E2E-LIQ-002 | Chưa chạy | |
| AC-R05-09 | REQ-R05-12, REQ-R05-13, REQ-R05-14 | TC-UNIT-LIQ-009, TC-GOLD-LIQ-002 | Một phần: TC-UNIT-LIQ-009 Pass trên SYN-LINES (T-R05-05, mục 3.4); TC-GOLD-LIQ-002 (recall ≥ 0,9 trên G3 nền kiến trúc) thuộc T-R05-10. Chưa có mã sản phẩm nào gọi | `crates/literaw-retouch/tests/liquify_lines.rs` |
| AC-R05-10 | REQ-R05-15 | TC-INT-LIQ-004 | Chưa chạy | |
| AC-R05-11 | REQ-R05-16, REQ-R05-17 | TC-E2E-LIQ-003, TC-UNIT-LIQ-010 | Một phần: TC-UNIT-LIQ-010 Pass (T-R05-06, mục 3.5); TC-E2E-LIQ-003 (60 FPS, undo từng nét trên UI) thuộc T-R05-09. Chưa có mã sản phẩm nào gọi `ManualGrid` (chờ T-R05-07/08) | `crates/literaw-retouch/tests/liquify_manual.rs` |
| AC-R05-12 | REQ-R05-18, REQ-R05-19 | TC-GOLD-LIQ-003, TC-UNIT-LIQ-011 | Chưa chạy | |
| AC-R05-13 | REQ-R05-20 | TC-INT-LIQ-005, TC-GOLD-LIQ-004 | Chưa chạy | |
| AC-R05-14 | REQ-R05-21 | TC-PERF-LIQ-001, TC-PERF-LIQ-002 | Chưa chạy | |
| AC-R05-15 | REQ-R05-22 | TC-E2E-LIQ-004 | Chưa chạy | |
| AC-R05-16 | REQ-R05-23 | TC-INT-LIQ-006 | Chưa chạy | |
| AC-R05-17 | REQ-R05-24 | TC-GOLD-LIQ-005, TC-E2E-LIQ-005 | Chưa chạy | |
| AC-R05-18 | REQ-R05-25 | TC-E2E-LIQ-006 | Chưa chạy | |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Giải MLS lưới 65²/mặt | ≤ 3 ms CPU Tier B | p50 1,37 / p95 1,54 ms (gồm dựng điều khiển, một luồng) | WSL, không phải Tier B | Chưa kết luận |
| Warp preview fit-screen | ≤ 4 ms Tier B | | | |
| Liquify tay dab → frame | ≤ 16,7 ms Tier B (≥ 60 FPS) | | | |
| Export 24MP phần R05 | ≤ 0,12 s Tier B | | | |
| Phát hiện đoạn thẳng | ≤ 40 ms/ảnh | p50 26,10 / p95 30,36 ms (SYN-LINES 2048×1365, một luồng) | WSL, không phải Tier B | Chưa kết luận |
| VRAM đỉnh R05 @61MP | ≤ 64 MB | | | |
| Trần tuyệt đối (9 slider) | ± 5 % tương đối | | | |
| id_drift sau giới hạn | ≤ 0,05 | ≤ 0,05 trên 1000 tổ hợp ngẫu nhiên, dịch tới 4 lần trần | WSL, SYN-FACE | Đạt trên mặt tổng hợp |
| Độ cong đường nền (protect_lines) | ≤ 1 px | 0,00 px (f thuận) / 0,92 px (nghịch đảo lưới 65²), giảm rộng mặt 0,00 % | WSL, SYN-LINES | Đạt trên SYN-LINES |
| Bias Monk (% đổi bộ phận, tỉ lệ limited) | ≤ 5 điểm % | | | |

## 3. Golden/Ảnh
- Golden mới: `crates/literaw-testkit/tests/fixtures/{syn_face,syn_lines}/` và bộ golden `liquify` (50 mặt, SYN-LINES, G3 level 3) — người duyệt: ___
- Báo cáo spike T-R05-02 (similarity vs rigid vs TPS, lưới, ε): xem mục 3.1. Cấu hình khóa **không đạt**; [CHG-0093](../../changes/CHG-0093-r05-warp-field/proposal.md) (Draft) chờ Imaging Lead duyệt.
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

### 3.2 Trần tuyệt đối T-R05-03
Đo trên 478 landmark sau MLS thuận similarity (`f` của contract), 50 mặt SYN-FACE tất định (`crates/literaw-testkit/tests/fixtures/syn_face/faces.rs`, yaw ≤ 15°, pitch ≤ 15°, roll ≤ 40°), hệ số theo contract. Đạt khi trung vị trong trần ±5 % và không mặt nào vượt trần +10 % (tương đối). Mức −100 cho cùng số.

| Slider (+100) | Trần (%) | Trung vị (%) | Lớn nhất (%) | Đạt |
|---|---:|---:|---:|---|
| `eye_size` | 15 | 14,77 | 14,81 | Có |
| `eye_distance` | 6 | 5,98 | 5,98 | Có |
| `face_width` | 10 | 10,52 | 11,83 | Không |
| `jaw_vline` | 10 | 14,65 | 18,28 | Không |
| `chin` | 9 | 7,26 | 8,37 | Không |
| `nose_width` | 12 | 11,93 | 11,94 | Có |
| `nose_length` | 6 | 5,95 | 5,97 | Có |
| `mouth_size` | 10 | 9,92 | 9,94 | Có |
| `smile` | 4 | 3,95 | 3,97 | Có |

- Tổ hợp mọi slider +100: `mouth_size` lên 11,92 % (giới hạn 11 %), vì `smile` cũng kéo hai khóe ra ngoài 0,01·m_w mỗi bên. CHG-0093 chưa nêu điểm này.
- `f` không phải nghịch đảo của trường áp lên ảnh (mục 3.1), nên thay đổi thấy trên ảnh nhỏ hơn các số trên, ví dụ `eye_size` 12,5 %.

### 3.3 Bộ giữ hình học và ngưỡng `id_drift` T-R05-04
Lệnh: `cargo test --release -p literaw-retouch --test liquify_guard -- --ignored --nocapture`. 50 mặt SYN-FACE như mục 3.2, `f` thuận theo contract, chưa có liquify tay. Mỗi ô là trung vị / lớn nhất.

| Trường hợp | `id_drift` | `disp_max_pct` (% IOD) |
|---|---:|---:|
| `eye_size` +100 | 0,0078 / 0,0090 | 0,00 / 0,00 |
| `eye_distance` +100 | 0,0121 / 0,0124 | 0,00 / 0,01 |
| `face_width` +100 | 0,0187 / 0,0195 | 11,24 / 11,81 |
| `jaw_vline` +100 | 0,0191 / 0,0202 | 11,71 / 12,21 |
| `chin` +100 | 0,0098 / 0,0107 | 8,65 / 9,24 |
| `nose_width` +100 | 0,0060 / 0,0067 | 3,12 / 3,71 |
| `nose_length` +100 | 0,0121 / 0,0160 | 5,09 / 5,96 |
| `mouth_size` +100 | 0,0103 / 0,0121 | 3,79 / 4,60 |
| `smile` +100 | 0,0052 / 0,0060 | 3,11 / 3,78 |
| `face_width` −100, `jaw_vline` +100, `chin` −100 | 0,0348 / 0,0362 | 19,97 / 20,95 |
| Mọi slider +100 | 0,0291 / 0,0312 | 10,60 / 11,02 |
| Góc ±100 có trung vị `id_drift` lớn nhất trong 512 góc | 0,0446 / 0,0471 | 19,97 / 20,95 |

Không trường hợp nào trong bảng bị giới hạn bởi fold hay identity.

- **Phần chưa làm được:** task yêu cầu tương quan giữa `id_drift` và đánh giá "nhận ra người". Chưa có ảnh người có model release (BLK-002), người đánh giá, hay model embedding đã qua `LicenseGate`. Ngưỡng 0,05 và trần level 0 / 0,015 / 0,025 / 0,035 vì vậy vẫn là giá trị khởi đầu; T-R05-11 (BAP) phải kiểm.
- **Trần tuyệt đối 0,05 gần như không chạm bằng slider:** góc xấu nhất ở bảng đạt 0,0471. λ_id chủ yếu bảo vệ khi có thêm liquify tay hoặc mặt nghiêng hơn 15° (chưa đo).
- **Trần level của `id_drift` hiếm khi là trần quyết định với slider viền mặt:** quy tuyến tính, `face_width` ở trần level 3 (`disp_max_pct` 5 %) chỉ có `id_drift` khoảng 0,008.
- **`eye_distance` lọt trần level 1–3:** nó không đổi `disp_max_pct` (không gồm mắt) hay `eye_pct`, và `id_drift` ở +100 là 0,012, dưới trần level 1. `scale_to_caps` chỉ chặn được khi người gọi đặt trần riêng `part_pct["eye_distance"]`. Cần Trend Curator quyết định ở R06.
- **det J không đơn điệu theo λ:** có tổ hợp gập ở λ_id dù không gập ở λ lớn hơn. Vì vậy λ_fold được tìm từ λ_id trở xuống, không lấy min của hai lần tìm riêng.
- **AC-R05-05:** riêng ba slider cực đoan không gập tại nút ở cả 50 mặt. Thêm Pucker mạnh ở cằm (16 dab, bán kính 0,25·W) thì 3/50 mặt cần λ_fold, và trường tổng sau giới hạn đạt det J ∈ [0,25; 4].
- **Thời gian** (một luồng, WSL đang tải khoảng 8, không phải Tier B): bộ giữ gồm cả giải lưới 1,2 ms/mặt khi không giới hạn, 10,8 ms/mặt khi phải tìm λ_fold. Trường hợp sau vượt ngân sách 3 ms; T-R05-07 cần đo lại trên Tier B.

### 3.4 Đoạn thẳng nền và `protect_lines` T-R05-05
Lệnh: `cargo test -p literaw-retouch --test liquify_lines -- --nocapture` và `cargo test --release -p literaw-retouch --test liquify_lines -- --ignored --nocapture`. Cảnh tổng hợp SYN-LINES (`crates/literaw-testkit/tests/fixtures/syn_lines/scene.rs`, mặt chuẩn trước khung cửa dọc cách viền mặt 0,05·W, 0,2·W, 0,5·W, đường chéo và các vạch tương phản trên mặt/cổ/vai), `face_width = -100`, quy về export 6000×4000.

- **Phát hiện & loại người:** với `MaskClass::Person` (ngưỡng ≥ 0,5, giãn đĩa 3 px), phát hiện đủ 4 đường nền và loại toàn bộ đường trên mặt/cổ/vai (kể cả dưới nhiễu cảm biến σ ≈ 0,015); với fallback thiếu mask `person` (`face_oval` giãn 0,1·W + dải cổ hình học xoay theo hệ mặt), loại toàn bộ đường trong mặt và dải cổ, giữ các đường nền ngoài vùng giãn. Gộp cộng tuyến nối khe nhỏ trên nền và không gộp băng qua vùng người.
- **Độ cong & `protect_lines` (1024×682 → 6000×4000):** tắt `protect_lines` cho `line_bend_max_px = 26,25 px` (`door_005w = 26,25 px`, 2 đoạn cong); bật `protect_lines` (nhân trường với `1 − ω` trước kiểm Jacobian) cho `det J ∈ [0,25; 4]`, độ cong `0,00 px` qua `f` thuận và `0,92 px` (≤ 1 px) khi nghịch đảo lưới 65² thật, % đổi độ rộng mặt giảm `0,00 %` (≤ 20 % tương đối).
- **Cache & tất định:** khóa `(a01_hash, excl_hash)` hit khi đổi tham số liquify và miss khi đổi mask; hai lần chạy trực tiếp cho kết quả giống hệt từng bit.
- **Thời gian (2048×1365, release, một luồng, WSL tải ~6,8, không phải Tier B):** p50 `26,10 ms`, p95 `30,36 ms`, min `24,72 ms` (mục tiêu ≤ 40 ms). Recall ≥ 0,9 trên ảnh thật G3 "kiến trúc nền" (TC-GOLD-LIQ-002) thuộc T-R05-10.

### 3.5 Liquify tay (`ManualGrid`, dab, codec, ghép trường) T-R05-06
Lệnh: `cargo test -p literaw-retouch --test liquify_manual` (10/10 Pass).

- **Dab & giới hạn:** kiểm quy ước dấu ngược `b_manual(v) = v + U_m(v)` cho `Push`/`Pucker`/`Bloat`, phạm vi cắt `r_b`, `Reconstruct` theo `1 − p'·0,35·K` (5 lượt quét trên lưới 24MP `750×500` giảm `‖U_m‖` ≥ 95 %); kẹp biên độ `0,15·cạnh ngắn` giữ hướng vector trên khung 3:2, 2:3 và 1:1; kiểm Jacobian cục bộ (vùng dab ± 2 ô, nhị phân 6 bước) giữ `det J ∈ [0,25; 4]` cho dab cực đoan và 64 chuỗi dab ngẫu nhiên (`proptest`).
- **Codec `f16q64+zstd+base64url`:** lưu 16-bit điểm cố định `i16` bước `1/65536` cạnh dài chuẩn hóa (`1/64 px` ở cạnh dài 1024 px), nén zstd mức 3, base64url chuẩn tắc không đệm. Sai số round-trip ≤ `1/128 px chuẩn hóa` (`≤ 1/64 px chuẩn hóa`) trên toàn dải `[-0,15; +0,15]` và trên lưới 24MP sau 50 dab; tái mã hóa giống hệt từng byte; cảnh báo `size_warning` khi nén > 0,75 MiB và từ chối `TooLarge` khi > 1 MiB.
- **Ghép trường:** xác minh `b(v) = b_faces(b_manual(v))` khớp đúng thứ tự (khác `b_manual(b_faces(v))`), lưới 0 là đồng nhất tuyệt đối, và `map_forward` nghịch đảo `map_inverse` sai < `1e-6`. Chưa nối vào GPU warp / IPC (thuộc T-R05-07 và T-R05-08).

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key (khớp `locale.schema.json` F05)  - [ ] tooltip (thang mới Q6)  - [ ] guide `07-tao-dang-khuon-mat-va-co-the#liquify-mat` (9 slider v1)  - [ ] bàn phím/tương phản

## 5. Hiến chương
- [ ] Điều 1, 2, 3, 4, 5, 6, 7.1, 7.3, 7.4, 8, 9, 10, 11, 12 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Đã duyệt Gate S1/S2 tại [CHG-0089](../../changes/CHG-0089-approve-face-liquify/proposal.md) (Q1–Q12 đã đóng).
- Bằng chứng còn chờ trước khi bật cờ phát hành `retouch_liquify_v1`:
  1. **FTO RISK-018 (DEC-082):** xác nhận bằng văn bản của Legal cho MLS (Schaefer 2006) và Hough xác suất.
  2. **Spike T-R05-02 & đo hiệu năng Windows/GPU (T-R05-07):** xác minh cấu hình lưới 65² / Similarity / ε và ngân sách §5 theo tier thật.
  3. **BLK-002 / Monk / BAP (T-R05-04, T-R05-10, T-R05-11):** đủ ≥ 30 mặt hợp lệ có model release cho mỗi nhóm Monk và đạt gate công bằng + BAP "tự nhiên"/"nhận ra người".
  4. **Đợt đồng bộ tài liệu sau:** cập nhật `specs/README.md`, `06_CONSISTENCY_DECISIONS.md` và mô tả BR-012 (chuyển mẫu số `disp_max_pct` theo IOD — DEC-080).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
