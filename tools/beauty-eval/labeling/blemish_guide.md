# Hướng dẫn gán nhãn QA khuyết điểm — SPEC-R02

- **Phạm vi:** Bộ nhãn kiểm thử precision/recall và công bằng theo thang Monk cho bộ dò khuyết điểm (`SPEC-R02`, `contracts/blemish-rules.md` §3, §4, §5, §8 và `SPEC-R01` `contracts/skin-common.md` §7).
- **Chủ sở hữu:** QA + Imaging Lead (tham vấn Legal về release dữ liệu).
- **Lưu ý quan trọng:** Các nhãn trong tài liệu này là **nhãn thẩm mỹ phục vụ retouch ảnh**, **không phải chẩn đoán y khoa/da liễu**.

---

## 1. Quy tắc dữ liệu & quyền riêng tư (bắt buộc)
1. **Chỉ dùng ảnh có release kiểm thử hợp lệ:** Mọi ảnh người thật phải có `release_id` còn hiệu lực với phạm vi `testing` trong sổ đăng ký `releases/` (`docs/08-qa/07_TEST_DATA_MANAGEMENT.md` §4.6, §5).
2. **Không dùng ảnh người dùng:** Tuyệt đối không dùng ảnh từ người dùng cuối, ảnh chưa rõ bản quyền hoặc ảnh thu thập từ internet.
3. **Không dùng để huấn luyện ở v1:** Bộ nhãn chỉ dùng để hiệu chỉnh heuristic (`tune_60`) và đánh giá giữ kín (`holdout_40`).
4. **Tự host & cục bộ:** Công cụ gán nhãn (CVAT hoặc Label Studio đã qua license gate) chạy hoàn toàn trên hạ tầng nội bộ; không tải ảnh lên dịch vụ đám mây bên thứ ba.
5. **Repo chỉ lưu metadata + hash:** Không commit ảnh, tên thật hay đường dẫn tuyệt đối vào repo; dùng `subject_id` ngẫu nhiên và `sha256`.

## 2. Quy trình 2 người gán + 1 người phân xử
1. **Gán độc lập:** Mỗi ảnh được **ít nhất 2 người gán nhãn độc lập** (`annotators` ≥ 2) gắn nhãn:
   - Thang **Monk Skin Tone (1–10)** cho từng mặt (gộp 4 nhóm: `1-3`, `4-5`, `6-7`, `8-10`).
   - Ngữ cảnh ánh sáng: `studio`, `outdoor`, hoặc `warm_indoor` (đèn vàng/trong nhà).
   - Danh sách khuyết điểm: tâm `(x, y)` chuẩn hóa trong khung O (`[0, 1]`), bán kính `r` chuẩn hóa theo `W_f`, và loại `kind`.
2. **Phân xử bất đồng:** Khi 2 người gán khác nhau về:
   - Sự tồn tại của một điểm (khoảng cách tâm > `max(r, 0.005 * W_f)`), hoặc
   - Loại `kind` của cùng một điểm, hoặc
   - Nhóm Monk (khác nhóm trong 4 nhóm `1-3`, `4-5`, `6-7`, `8-10`),
   thì **người thứ ba (`adjudicator`)** xem độc lập và chốt nhãn cuối cùng (`adjudicated = true`).

## 3. Định nghĩa 5 loại nhãn (`kind`)
Ưu tiên khi một điểm thỏa nhiều đặc điểm: `mole` > `scar` > `acne` > `dark_spot` (cụm chấm nhỏ đều → `freckle_field`).

| `kind` | Mô tả trực quan (thẩm mỹ) | Tự chọn ở v1? | Lưu ý gán nhãn |
|---|---|---|---|
| `acne` | Đốm/nốt tạm thời có sắc đỏ nổi rõ so với vành da xung quanh (mụn đỏ, nốt viêm tạm thời) | Có (level ≥ 1) | Đo tâm và bán kính phủ phần nổi rõ; không gán cho vùng đỏ lan tỏa lớn (thuộc R03). |
| `dark_spot` | Đốm thâm/tăng sắc tố tạm thời hoặc cục bộ, tối hơn vành da xung quanh, không đỏ rõ | Có (level ≥ 2) | Phân biệt với `mole`: đốm thâm thường biên mềm hơn hoặc phẳng hơn, không phải đặc điểm nhận dạng cố định. |
| `mole` | Nốt ruồi: chấm/nốt tối rõ, tròn, biên sắc nét, kích thước `r ≥ 0.006 * W_f`, là đặc điểm nhận dạng của người được chụp | **Không** (luôn giữ mặc định) | Rất quan trọng cho gate ≤ 2% nốt ruồi bị tự chọn nhầm. |
| `scar` | Vết sẹo: hình dạng thuôn dài/không tròn, hoặc sáng/lõm khác kết cấu da xung quanh | **Không** (luôn giữ mặc định) | Giữ nguyên theo mặc định; chỉ gán khi có ranh giới rõ trong vùng `face_skin`. |
| `freckle_field` | Cụm nhiều chấm tối nhỏ (`r ≤ 0.008 * W_f`, > 8 điểm trong bán kính `0.05 * W_f`) có màu đồng đều (tàn nhang, râu lún phún, lỗ chân lông to đều) | **Không** (luôn giữ mặc định) | Gán nhãn `freckle_field` cho từng chấm trong cụm; không suy luận giới tính khi gặp vùng râu lún phún. |

### 3.1 Miền gán nhãn & vùng loại trừ
- Chỉ gán nhãn trong vùng da mặt (`face_skin`).
- **Không** gán nhãn trong vùng bảo vệ (mắt, lông mày, môi, lỗ mũi), vùng dưới mắt (`under_eye_l/r`), và vùng tóc (`hair`).
- Phạm vi kích thước: `0.004 * W_f ≤ r ≤ 0.03 * W_f`.

### 3.2 Ví dụ tham chiếu tổng hợp
- Trước khi gán ảnh thật, người gán cần làm bài hiệu chuẩn trên bộ ảnh tổng hợp **SYN-BLEM** (`crates/literaw-testkit/tests/fixtures/syn_blem/`), bao gồm đủ 5 loại (`acne`, `dark_spot`, `mole`, `scar`, `freckle_field`) trên nhiều tông da và mức phơi sáng.

## 4. Phân chia 60/40 theo người & cỡ mẫu tối thiểu
- **Chia theo `subject_id` (không chia theo ảnh):**
  - `tune_60`: 60% số người dùng để hiệu chỉnh hệ số heuristic trước khi đóng băng `impl_version`.
  - `holdout_40`: 40% số người giữ kín hoàn toàn, chỉ đo một lần sau khi đóng băng `impl_version`.
- **Cỡ mẫu bắt buộc (`blemish-rules.md` §8):**
  - Tổng bộ: ≥ 250 ảnh.
  - Phần giữ kín `holdout_40`: ≥ 100 ảnh **và** ≥ 30 mặt có số đo hợp lệ cho **mỗi** nhóm Monk (`1-3`, `4-5`, `6-7`, `8-10`).
  - Nếu bất kỳ nhóm Monk nào chưa đủ 30 mặt hợp lệ trong `holdout_40`, báo cáo phải ghi rõ `"không đủ dữ liệu"` và gate công bằng chưa đạt.

## 5. Kiểm tra manifest trước khi bàn giao
Mọi bản cập nhật manifest phải hợp lệ theo `tools/beauty-eval/labeling/blemish_manifest.schema.json` và vượt qua kiểm tra tự động:
```bash
cargo test -p beauty-eval --test blemish_manifest
```
