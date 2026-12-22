# Vùng landmark có tên — SPEC-M03 (dùng bởi M04, R01–R06)

| Mục | Nội dung |
|---|---|
| Mục đích | Định nghĩa **tên vùng** ổn định trên 478 landmark MediaPipe để M04 raster polygon (mắt/mày/môi/miệng) và R0x dùng thước đo (`face_w`, `iod`) — tách code tiêu thụ khỏi chỉ số thô |
| Nguồn chỉ số | Tập kết nối công khai của MediaPipe Face Mesh (`face_mesh_connections`: `FACEMESH_LIPS`, `FACEMESH_LEFT_EYE`, `FACEMESH_RIGHT_EYE`, `FACEMESH_LEFT_EYEBROW`, `FACEMESH_RIGHT_EYEBROW`, `FACEMESH_LEFT_IRIS`, `FACEMESH_RIGHT_IRIS`, `FACEMESH_FACE_OVAL`) và canonical face model — **Apache-2.0**, ghi attribution trong NOTICE |
| Trạng thái | Approved (CHG-0032). **Bảng chỉ số thực sinh tự động** trong T-M03-03 (`tools/gen-landmark-regions`) từ nguồn trên, commit thành `crates/literaw-ai/src/face/regions.rs` + snapshot `regions.json`; tài liệu này chỉ quy định tên, ngữ nghĩa, cách dựng polygon và cách kiểm |

## 1. Quy ước
- "Trái/phải" theo **chủ thể** (left = bên trái của người trong ảnh), giống MediaPipe. Kiểm bằng ảnh tổng hợp có đánh dấu (TC-UNIT-FACE-006).
- Mỗi vùng là **danh sách cạnh** (cặp chỉ số) từ nguồn; generator nối thành **vòng kín có thứ tự** (polygon) bằng duyệt đồ thị; vùng không tạo vòng kín → lỗi generator.
- Chỉ số mống mắt: 468–477 (10 điểm: mỗi mắt 1 tâm + 4 biên). Gán tâm/biên & bên trái/phải xác định từ nguồn, **không** hardcode trong tài liệu này (spec Q12).

## 2. Danh sách vùng
| Tên vùng | Nguồn | Hình học | Người dùng chính |
|---|---|---|---|
| `face_oval` | FACEMESH_FACE_OVAL | vòng kín viền mặt (trán–thái dương–hàm–cằm) | M04 gán da mặt theo mặt; R05 anchor; R06 |
| `eye_left`, `eye_right` | FACEMESH_*_EYE | vòng kín mí trên + mí dưới (khe mắt) | M04 `eye_*`, `sclera_*`; R04 |
| `iris_left`, `iris_right` | FACEMESH_*_IRIS | tâm + bán kính = trung bình khoảng cách 4 điểm biên tới tâm | M04 `iris_*`; R04; `iod` |
| `brow_left`, `brow_right` | FACEMESH_*_EYEBROW | vòng kín cạnh trên + cạnh dưới lông mày | M04 `brow_*`; R01 bảo vệ |
| `lips_outer` | FACEMESH_LIPS (vòng ngoài) | vòng kín viền môi ngoài | M04 `lip_*`; R04 |
| `lips_inner` | FACEMESH_LIPS (vòng trong) | vòng kín khe miệng | M04 `mouth_inner`, `teeth`; R04 |
| `lip_upper`, `lip_lower` | dựng: `lips_outer` − `lips_inner`, tách theo đường khóe miệng | 2 polygon | M04; R04 |
| `under_eye_left/right` | dựng: dải dưới `eye_*` (mí dưới dịch xuống 0,25·IOD, rộng = khe mắt) | polygon | M04 `under_eye_*`; R02 quầng thâm |
| `nose` | dựng từ điểm sống mũi/cánh mũi/đỉnh mũi (danh sách sinh từ canonical model) | polygon lồi | R01 D&B "tạo khối"; R05 |
| `nostrils` | dựng: lỗ mũi trái/phải từ điểm cánh mũi trong | 2 polygon nhỏ | M04 trừ khỏi da |
| `cheek_left/right` | điểm rộng nhất của `face_oval` ngang tầm gò má | 2 điểm | `face_w` |
| `skin_sample_patches` | dựng: má trái/phải (giữa mắt–khóe miệng, cách `face_oval` 0,1·face_w) + giữa trán | 3 polygon nhỏ | M04 skin cổ điển (mẫu màu da) |
| `eye_corner_outer_left/right` | điểm ngoài cùng `eye_*` | 2 điểm | ROI lần 2 (góc roll) |
| `nme34` | tập 34 điểm chấm NME (spec Q3): khóe mắt ×4, giữa mí ×4, tâm mống mắt ×2, mày ×6, khóe miệng ×2, giữa môi ×4, đỉnh + cánh mũi ×3, nasion ×1, subnasale ×1, cằm ×1, gò má/viền hàm ×6; kèm tập con `nme_eye` (8) và `nme_lips` (6) | danh sách điểm có tên | harness eval T-M03-12; Imaging duyệt bằng overlay |

## 3. Kiểm chứng
1. Generator chạy trên `canonical_face_model` (mặt chuẩn) → vẽ overlay → snapshot `insta` của `regions.json` + ảnh overlay PNG (golden người duyệt — Constitution 4.4).
2. Bất biến: mọi polygon không tự cắt; `eye_*` ⊂ `face_oval`; `lips_inner` ⊂ `lips_outer`; diện tích `iris` < diện tích `eye`; trên 50 mặt eval, `lip_upper ∩ lip_lower = ∅`.
3. Đối xứng: trên canonical model, vùng trái/phải đối xứng qua trục giữa với sai số < 1% `face_w`.
