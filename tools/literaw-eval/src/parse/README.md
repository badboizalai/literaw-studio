# Chạy đánh giá parsing offline

```sh
cargo run --offline --locked -p literaw-eval -- parse \
  --set labels.json --format internal --preds predictions.json \
  --capability full --provider cpu --date 2026-12-26 --out reports/full-cpu
```

Xuất A03 ở lưới mask và A04 đã refine ở lưới full-res từ lượt chạy cần đo. Trải plane toàn cục và cục bộ lên cùng khung analysis (§1 hợp đồng MaskSet), gộp nhiều mặt bằng max alpha theo lớp. Ghép nhãn và dự đoán bằng ID mẫu duy nhất. Dùng ID người giả danh ổn định giữa các mẫu để bootstrap. Nếu ảnh có nhiều người cần phân tầng theo Monk, chuẩn bị mẫu và hai lưới dự đoán cùng phạm vi cho từng chủ thể. Phân tầng dùng nhãn Monk do người gán.

### Manifest nhãn nội bộ

```json
{
  "images": [{
    "image_id": "sample-01",
    "person_id": "person-01",
    "monk": 5,
    "cohort": "asian",
    "lighting": "studio",
    "labels": {
      "width": 2, "height": 1,
      "planes": {"face_skin": [255, 0], "hair": "labels/sample-01-hair.r8"}
    }
  }]
}
```

### Manifest dự đoán

```json
{
  "capability": "full", "provider": "cpu",
  "images": [{
    "image_id": "sample-01",
    "mask_res": {"width": 1, "height": 1, "planes": {"face_skin": [0]}},
    "full_res": {"width": 2, "height": 1, "planes": {"face_skin": [255, 0]}}
  }]
}
```

- Plane là mảng byte R8 hoặc đường dẫn tới tệp byte R8 thô, theo hàng và tương đối với manifest. Dùng tệp thô cho full-res. Nhãn nội bộ ở full-res. Khi chấm lưới mask, lấy mẫu nhãn tại tâm pixel đích bằng nearest-neighbor.
- Tên lớp theo hợp đồng MaskSet. Có thể dùng nhãn hợp eyes, iris, brows, lips. Nhãn chỉ có hợp được chấm theo hợp. Accessories đi vào others, neck được gộp vào body_skin và skin_all lấy max các plane da.
- Trimap dùng hair_fg, hair_unknown, hair_bg (nền có thể để ngầm), và alpha ước lượng R8 hair_alpha. Gán dải unknown 8 px ở khâu gán nhãn. Alpha chuẩn là 255 ở fg, 0 ở bg và alpha ước lượng ở unknown. Lớp hair dùng được cho nhãn tóc thông thường.
- Cohort mặc định là asian. Giá trị khác gồm monk, hard, teeth, public. Nhánh quality của gate dùng ít nhất 200 mẫu asian, còn nhánh Monk dùng mọi cohort. Dùng public cho fixture tổng hợp.
- Lát cắt tuỳ chọn. Lighting nhận normal, low, backlit, warm, neon, daylight, studio, other. Gender nhận female, male, nonbinary, other, unknown. Age nhận under_18, 18-29, 30-44, 45-59, 60_plus, unknown. Makeup nhận none, light, heavy, bridal, other, unknown.

### Import

- `--format cvat` đọc JSON COCO Instances dạng polygon hoặc segmentation mask RLE. ID là tên tệp bỏ đường dẫn và đuôi. Đặt metadata người trong `images[].attributes` hoặc `annotations[].attributes` và dùng cùng một metadata cho mọi vùng của mẫu. Đặt `attributes.alpha` dạng R8 cho vùng polygon/RLE của lớp hair_alpha.
- `--format label-studio` đọc JSON export, dùng annotation đầu tiên còn hiệu lực của mỗi task. Hỗ trợ polygonlabels (tọa độ %) và brushlabels (RLE RGBA8). Đặt metadata người trong data. ID là `data.image_id` hoặc tên tệp từ `data.image`. Với task không có vùng, đặt `data.width` và `data.height`. Kết xuất vùng theo orientation của khung analysis. Có thể đặt `value.alpha` dạng R8 cho polygon của lớp hair_alpha.

### Kết quả

Tệp `bias-m04-YYYY-MM-DD.{json,md}` chỉ chứa số liệu tổng hợp. Dùng thư mục riêng cho từng cấp/provider để giữ các lượt chạy cùng ngày. IoU/soft-IoU bỏ qua trường hợp mẫu số bằng 0. Boundary-F so biên trong 4 láng giềng, dùng khoảng cách Euclid 1 px tại mask res và 2 px tại full-res. Leakage dùng hợp nhãn mắt, mày và môi. mIoU lấy trung bình trên các nhóm bộ phận có số đo. Mỗi chỉ số lấy trung bình ảnh của một người trước khi lấy trung bình theo người. CI95 là phân vị trên 1.000 lần lấy mẫu lại theo người, với seed mặc định 1.

Gate áp ngưỡng IoU/mIoU/leakage trên hai lưới và ngưỡng Boundary-F trên full-res. Số đo skin_all cấp Basic dùng floor 0,80 của face_skin vì hai plane đồng nhất ở cấp này. So chênh lệch IoU lớn nhất giữa nhóm Monk có ít nhất 30 người, đồng thời kiểm floor của từng nhóm đủ người. Nhóm thiếu người hoặc chỉ số thiếu dữ liệu hiện trong báo cáo. Báo cáo ngưỡng thiết kế riêng cho chênh lệch Monk và mục tiêu chất lượng Full.

Mã thoát 0 khi đạt gate tự động, 1 khi lỗi đầu vào/ghi báo cáo, 2 khi có số đo vi phạm gate, 3 khi thiếu dữ liệu để kết luận.
