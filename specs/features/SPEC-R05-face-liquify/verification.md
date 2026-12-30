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
| AC-R05-05 | REQ-R05-07 | TC-UNIT-LIQ-006, TC-E2E-LIQ-001 | Chưa chạy | |
| AC-R05-06 | REQ-R05-08 | TC-UNIT-LIQ-007 | Chưa chạy | |
| AC-R05-07 | REQ-R05-09, REQ-R05-10 | TC-UNIT-LIQ-008, TC-INT-LIQ-002 | Chưa chạy | |
| AC-R05-08 | REQ-R05-11 | TC-INT-LIQ-003, TC-E2E-LIQ-002 | Chưa chạy | |
| AC-R05-09 | REQ-R05-12, REQ-R05-13, REQ-R05-14 | TC-UNIT-LIQ-009, TC-GOLD-LIQ-002 | Chưa chạy | |
| AC-R05-10 | REQ-R05-15 | TC-INT-LIQ-004 | Chưa chạy | |
| AC-R05-11 | REQ-R05-16, REQ-R05-17 | TC-E2E-LIQ-003, TC-UNIT-LIQ-010 | Chưa chạy | |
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
| Phát hiện đoạn thẳng | ≤ 40 ms/ảnh | | | |
| VRAM đỉnh R05 @61MP | ≤ 64 MB | | | |
| Trần tuyệt đối (9 slider) | ± 5 % tương đối | | | |
| id_drift sau giới hạn | ≤ 0,05 | | | |
| Độ cong đường nền (protect_lines) | ≤ 1 px | | | |
| Bias Monk (% đổi bộ phận, tỉ lệ limited) | ≤ 5 điểm % | | | |

## 3. Golden/Ảnh
- Golden mới: `crates/literaw-testkit/tests/fixtures/{syn_face,syn_lines}/` và bộ golden `liquify` (50 mặt, SYN-LINES, G3 level 3) — người duyệt: ___
- Báo cáo spike T-R05-02 (similarity vs rigid vs TPS, lưới, ε): xem mục 3.1. Cấu hình khóa **không đạt**; [CHG-0093](../../changes/CHG-0093-r05-warp-field/proposal.md) (Draft) chờ Imaging Lead duyệt.
- Báo cáo đánh giá ngưỡng nhận diện T-R05-04 (`id_drift`): ___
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
