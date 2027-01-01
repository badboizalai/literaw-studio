# Trend pack `trend-2026-1` — danh sách ứng viên, đổi tên, nguồn — SPEC-L04

Status: Approved · Pack `trend-2026-1.literaw-pack`, id `trend_2026_1`. Danh mục 40 ứng viên, phát hành khi ≥ 30 đã qua cả hai cổng. Kết quả thực tế chờ T-L04-09/10 trong `testdata/trend/gate_report.json`.

## 1. Đặt tên và chuyển đổi
- Tên hiển thị mô tả màu/cảm giác theo DEC-076/096. Dùng id research đổi `-` → `_` và thay id chứa thương hiệu/nền tảng bằng id trung tính vì History L01 có thể hiện id. Giữ id gốc trong `provenance.derived_from`.
- Chuyển tham số theo [L01](../../SPEC-L01-preset-engine/contracts/amount-rules.md), kiểm kiểu và lá với [P02](../../SPEC-P02-processing-graph-params/contracts/params.schema.json) và bảng lớp preset L01. `wb.relative` thuộc overlay L01; khi áp ghi `wb.mode`, `wb.temp_k`, `wb.tint` của P02. Dùng `vibrance`/`saturation` ở gốc; kênh grading trung gian là `grading.mids`. Trường research không được hỗ trợ ghi ở `provenance.dropped_fields`.
- `context` và `avoid_context` chỉ dùng id chuẩn trong danh mục; các tag research như `cafe`, `da-lat` được chuẩn hóa thành tag. Điều kiện da tối/sáng trong ghi chú research chỉ dùng để Curator đánh giá an toàn, không lưu dưới dạng id ngữ cảnh.
- Preset đổi tông da dùng `retouch_recipe.skin_tone` opt-in theo R03/L01, giữ mode mặc định của L01. Chỉ chấp nhận ứng viên khi đường áp thực thi đúng recipe đã ghi.

## 2. Ứng viên
Nguồn: VN = `presets_vn.json` (+ 07_TREND_VIETNAM, 11_VERIFIED_PARAMETERS), CN = `presets_cn.json` (+ 08_TREND_CHINA), INT = nội bộ. `vf` = `verified_from_source`. `intentional_cast` chỉ miễn tiêu chí hue ở cổng máy. Tên gốc trong bảng phục vụ Curator truy nguồn.

| # | id | Tên gốc research | Tên vi đề xuất / en | context (id profile) | avoid_context | skin_protect | amount_default | Nguồn · vf · confidence | Tag | Ghi chú / đổi tên |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | vn_kem_01 | Tone kem | Tone kem / Cream tone | prewedding, graduation, wedding, newborn | food | 70 | 80 | VN · F · medium | warm | skin_protect 70 vì newborn |
| 2 | vn_han_01 | Tone Hàn pastel | Hàn pastel / Korean pastel | graduation, prewedding | street | 70 | 80 | VN · T · medium | pastel | ghi chú kiểm an toàn, không đưa vào metadata ngữ cảnh |
| 3 | vn_nhat_01 | Nhật trong trẻo | Nhật trong trẻo / Clear Japanese | travel, graduation, street | — | 60 | 80 | VN · F · low | airy | |
| 4 | vn_film_am_01 | Film Kodak Portra/Gold-like | Film ấm cổ điển / Warm classic film | street, travel, wedding | beauty_ad | 70 | 80 | VN · F · medium | grain | **đổi tên** (thương hiệu) |
| 5 | vn_trong_lanh_01 | Tone Douyin trắng lạnh | Trong lạnh / Cool clear | beauty_ad, prewedding | street | 80 | 80 | VN · F · low | skin_tone | **đổi tên** (app + "trắng"); da qua R03 |
| 6 | vn_xanh_reu_01 | Xanh rêu / mint | Xanh rêu / Moss mint | travel | food | 70 | 80 | VN · F · medium | green | |
| 7 | vn_nau_tay_01 | Nâu tây / vintage | Nâu cổ điển / Vintage brown | aodai, graduation | product | 60 | 80 | VN · T · medium | warm | |
| 8 | vn_cam_dao_01 | Cam đào | Cam đào / Peach orange | prewedding, wedding, travel | — | 70 | 80 | VN · F · medium | warm | |
| 9 | vn_hong_01 | Tone hồng | Hồng dịu / Soft pink | graduation, wedding, newborn | street, mens | 70 | 80 | VN · F · medium | pink | |
| 10 | vn_cuoi_phongsu_01 | Cưới phóng sự tự nhiên | Cưới phóng sự / Wedding documentary | wedding | fashion | 90 | 80 | VN · F · low | natural | |
| 11 | vn_src_01 | Cam hoài niệm | Cam hoài niệm / Nostalgic orange | travel | — | 60 | 80 | VN · T · medium | warm | |
| 12 | vn_src_02 | Trắng sáng | Sáng trong / Bright clear | beauty_ad, fashion | night_neon | 70 | 80 | VN · T · medium | airy | **đổi tên** ("trắng") |
| 13 | vn_src_03 | Vintage ấm áp | Cổ điển ấm / Warm vintage | elderly, travel | product | 60 | 80 | VN · T · medium | warm | |
| 14 | vn_src_04 | Pastel dịu nhẹ | Pastel dịu / Gentle pastel | graduation, travel | night_neon | 60 | 80 | VN · T · medium | pastel | |
| 15 | vn_src_05 | Xanh biển mát mẻ | Biển mát / Cool sea | travel | — | 60 | 80 | VN · T · medium | blue | |
| 16 | vn_src_06 | Da nâu khỏe khoắn | Nắng khỏe khoắn / Sun-kissed | mens, travel | — | 60 | 80 | VN · T · medium | warm | không đổi tông da (không `skin_tone`) |
| 17 | vn_src_07 | Trà sữa ngọt ngào | Trà sữa / Milk tea | food, fashion | night_neon | 60 | 80 | VN · T · medium | warm | |
| 18 | vn_src_08 | Film hoài cổ (Gen Z) | Film hoài cổ / Retro film | street, travel | — | 60 | 80 | VN · T · medium | grain | |
| 19 | vn_src_09 | Đen trắng (Monochrome) | Đen trắng / Monochrome | street, elderly, corporate, mens | — | 80 | 80 | VN · T · medium | bw | skin_protect 80 vì corporate |
| 20 | vn_src_10 | Tím Lilac / Pastel Purple | Tím lilac / Lilac | fashion, aodai | — | 60 | 80 | VN · T · medium (tinhte) | pastel | |
| 21 | vn_src_11 | Light White Indoor trắng hồng | Trong nhà sáng hồng / Bright indoor pink | graduation | — | 70 | 80 | VN · T · low | pink | **đổi tên**; confidence low; vẫn cần hai cổng |
| 22 | cn_nhat_01 | 日系清新 | Nhật thanh mát / Fresh Japanese | travel, graduation | night_neon | 60 | 80 | CN · F · medium | airy | amount_default 100 → **80** (§4.4 ≤ 100, đồng bộ VN); trùng ý với #3 — chọn 1 nếu cả hai qua |
| 23 | cn_hongkong_01 | 港风/王家卫 | Phố cảng đêm retro / Retro harbour night | night_neon, fashion | wedding, newborn | 50 | 80 | CN · F · medium | intentional_cast, grain | **đổi tên** (tên người) |
| 24 | cn_film_01 | 胶片感 | Film đời thường / Everyday film | street, travel, mens | product | 60 | 80 | CN · F · high | grain | |
| 25 | cn_xinzhongshi_01 | 新中式 | Tân cổ điển Á Đông / Neo-oriental | aodai | night_neon | 70 | 80 | CN · F · low | warm | |
| 26 | cn_lengbai_01 | 冷白皮 | Da sáng lạnh trong / Cool luminous skin | beauty_ad | wedding, food | 90 | 80 | CN · F · medium | skin_tone | **đổi tên**; R03 recipe; avoid "ép da sẫm" |
| 27 | cn_naiyouji_01 | 奶油肌 | Da kem ấm / Warm creamy skin | beauty_ad, wedding | street | 90 | 80 | CN · F · medium | skin_tone | **đổi tên** |
| 28 | cn_meilade_01 | 美拉德 | Caramel ấm / Warm caramel | food, fashion | travel | 70 | 80 | CN · F · medium | warm | **đổi tên** (tên người) |
| 29 | cn_modi_01 | 莫兰迪 | Xám dịu trầm / Muted grey | fashion, product | — | 70 | 80 | CN · F · medium | muted | **đổi tên** (tên họa sĩ) |
| 30 | cn_ccd_01 | 复古CCD | Máy số đời cũ / Early digital | night_neon, street | wedding, corporate | 40 | 80 | CN · F · medium | grain, intentional_cast | |
| 31 | cn_qingcheng_01 | 青橙 | Xanh cam / Teal orange | street, travel, mens | beauty_ad | 80 | 80 | CN · T · medium (smzdm) | lut | |
| 32 | vn_tet_aodai_01 | (07_TREND, thiếu JSON) | Tết áo dài / Tet ao dai | aodai | night_neon | 70 | 80 | INT · — | warm | Q9: source internal, Curator tạo và ghi field tự tạo |
| 33 | cn_senxi_01 | 森系 | Rừng xanh dịu / Soft forest | travel | night_neon | 60 | 80 | CN (08 bảng) · F | green | tham số Curator (unsourced) |
| 34 | cn_qinglenggan_01 | 清冷感 | Thanh lạnh / Cool calm | fashion, travel | wedding | 70 | 80 | CN (08) · F | cool | |
| 35 | cn_fashi_01 | 法式 | Pháp lãng mạn / French romance | prewedding, fashion | — | 70 | 80 | CN (08) · F | warm, grain | |
| 36 | cn_dianyinggan_01 | 电影感 | Điện ảnh / Cinematic | prewedding, fashion, travel | corporate | 60 | 80 | CN (08) · F | lut | |
| 37 | cn_heijin_01 | 黑金 | Đen vàng đêm / Black gold night | night_neon | wedding, newborn | 40 | 80 | CN (08) · F | intentional_cast | |
| 38 | cn_duobaan_01 | 多巴胺 | Rực rỡ / Vivid pop | fashion, food | corporate, elderly | 70 | 70 | CN (08) · F | vivid | Q8: skin_protect ≥ 70, hai cổng bắt buộc |
| 39 | int_tu_nhien_01 | — | Tự nhiên sạch / Clean natural | corporate, product, food, newborn, elderly | — | 80 | 100 | INT | natural | chỉ tone/WB nhẹ, không LUT/grain |
| 40 | int_trung_tinh_01 | — | Trung tính chuẩn màu / Neutral accurate | corporate, product | — | 80 | 100 | INT | natural | |

Loại khỏi danh sách: 纯欲风 (gợi dục hóa — đạo đức, 08_TREND ghi nhạy cảm), 韩系 (trùng #2).

## 3. Định dạng pack
Dùng [PackManifest và PresetFile của L01](../../SPEC-L01-preset-engine/contracts/preset_types.rs), đúng với `literaw-preset::pack`.

```text
trend-2026-1.literaw-pack
├─ pack.json    # pack_schema_version: 1, id: "trend_2026_1", version, name, files[], min_app_version?
├─ pack.sig     # chữ ký nhà phát hành theo REQ-L01-21
├─ presets/<id>.literaw-preset.json
├─ assets/luts/<name>.cube    # tùy chọn, giấy phép CC0/nội bộ
└─ LICENSE.txt
```

- `version` là phiên bản nội dung. `name` của pack và `name`/`description` của preset dùng `PresetName::Text {vi, en}`. `files[]` liệt kê `{path, sha256, bytes}` cho mọi mục trừ manifest và chữ ký.
- Provenance preset dùng `source: research | internal`, `urls[]` (nguồn công khai đã kiểm cho research), `collected` (ngày ISO), `derived_from` (id research nếu có), `verified_from_source`, `unsourced_fields[]`, `dropped_fields[]`, `curator`, `confidence`, `bap_report`. Ghi cảm hứng nội bộ trong hồ sơ Curator và nguồn có URL nếu dùng. `verified_from_source` cho biết tham số nguồn đã xác minh; nhãn nguồn L01 dựa trên chữ ký.
- Nếu có LUT, khai `assets.lut.{file,sha256,input_space,license}` theo L01; không chứa texture hoặc tài sản chưa có quyền. L01 xử lý việc nhập LUT và id cài đặt.
- Cổng lưu ngoài archive trong `testdata/trend/gate_report.json`: id preset, fingerprint bản ứng viên, `machine: pass|fail|pending`, `bap: pass|fail|pending`, tham chiếu bằng chứng. Chỉ build tập ≥ 30 ứng viên trùng fingerprint và pass/pass, `provenance.experimental = false`. Kiểm 3–5 khuyến nghị hợp lệ cho từng profile tại phát hành. Biến thể thử nghiệm hoãn theo REQ-L04-16.
