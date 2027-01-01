# Danh mục 15 Context Profile (giá trị khởi tạo v1) — SPEC-L04

Status: Approved · Nguồn: `docs/06-research/context_profiles.json` (`confidence = estimate`). Cột retouch là snapshot theo SPEC-R06 `contracts/context-defaults.md` §2. Research đã có ba mức theo DEC-089; trần ΔL* lấy từ `global_skin_targets`. Chỉ ghi `provenance.overrides` khi giá trị thực sự khác nguồn hiện hành. Tone delta là điểm slider UI; warmth dùng −6 mired/đơn vị từ as-shot theo §9 Q4.

## 1. Tone & retouch
| id | Tên vi / en | contrast | sat | warmth | level | smoothing | liquify face/eye/body | max ΔL\* | grain | Luật đặc thù |
|---|---|---|---|---|---|---|---|---|---|---|
| wedding | Cưới / Wedding | 0 | −3 | +0,5 | 2 | 35 | 4/5/3 | 8 | 1 | — |
| prewedding | Pre-wedding / ảnh viện · Pre-wedding / studio | 0 | −3 | +0,5 | 2 | 45 → trần level 2 = 35 | 5/6/4 | 8 | 1 | — |
| graduation | Kỷ yếu / tốt nghiệp · Graduation yearbook | 0 | +5 | 0 | 1 (BR-009) | 25 → trần level 1 = 20 | 3/4/2 | 8 | 1 | G-10 |
| corporate | Doanh nghiệp / CCCD · Corporate / ID | 0 | 0 | 0 | 1 | 10 | 0/0/0 | 4 | 0 | G-07, G-11; giữ tông theo R06 |
| beauty_ad | Quảng cáo mỹ phẩm · Beauty / cosmetic ad | +5 | +5 | 0 | 3 | 50 | 4/5/0 | 8 | 0 | G-09 |
| fashion | Thời trang editorial · Fashion editorial | +10 | 0 | 0 | 2 | 30 | 5/6/5 | 8 | 2 | G-09 |
| street | Đường phố · Street | +8 | 0 | 0 | 0 | 0 | 0/0/0 | 8 | 2 | không lớp retouch |
| travel | Du lịch · Travel | +3 | +10 | 0 | 1 | 10 | 0/0/0 | 8 | 1 | — |
| food | Món ăn · Food | +3 | +12 | +1 | 0 | 0 | 0/0/0 | 8 | 0 | luật mặt chỉ khi có mặt |
| product | Sản phẩm · Product | −3 | 0 | 0 | 0 | 0 | 0/0/0 | 8 | 0 | như food |
| newborn | Sơ sinh · Newborn | −5 | −5 | +1 | 1 | 20 | 0/0/0 | 8 | 1 | không R02 (R02 §6.1) |
| elderly | Người lớn tuổi · Elderly portrait | +3 | 0 | +0,5 | 1 | 15 | 2/0/0 | 8 | 1 | không xóa nếp nhăn tự động |
| mens | Chân dung nam · Men's portrait | +5 | −3 | 0 | 1 | 15 | 3/3/0 | 8 | 1 | — |
| aodai | Áo dài / trang phục truyền thống · Ao dai / traditional costume | 0 | +3 | +0,5 | 1 (BR-009) | 30 → trần level 1 = 20 | 3/4/3 | 8 | 1 | — |
| night_neon | Đêm / neon · Night / neon | +15 | +10 | 0 | 1 | 20 | 2/3/0 | 8 | 2 | G-06 tắt |

Alias: `male → mens`, `studio → prewedding`, `co_phuc → aodai` (DEC-097), chuẩn hóa khi đọc; luôn ghi id chuẩn. `none` là giá trị dự phòng; sidecar ghi null khi xóa.. Trần level smoothing [0, 20, 35, 50] theo R06 §3.

## 2. Tránh (`avoid`, key `common.context.avoid.<id>_<n>`)
| id | avoid (vi, từ JSON) |
|---|---|
| wedding | da nhựa; váy trắng cháy |
| prewedding | mắt phóng; mặt trắng cổ đen |
| graduation | đồng loạt làm mặt giống nhau |
| corporate | liquify; làm đẹp rõ rệt |
| beauty_ad | da nhựa; sai màu sản phẩm; thiếu nhãn retouch ở một số thị trường |
| fashion | mất chất liệu vải |
| street | retouch da |
| travel | HDR halo; bão hòa quá mức |
| food | cast xanh; highlight cháy |
| product | sai màu so với thật |
| newborn | làm đều da quá mức; cast vàng/xanh |
| elderly | xóa nếp nhăn; trẻ hóa giả |
| mens | da quá mịn/hồng; V-line quá đà |
| aodai | biến dạng hoa văn; sai màu lụa |
| night_neon | nhiễu màu; da ám tím ngoài ý muốn |

## 3. Preset khuyến nghị (3–5, id trong `trend-pack-manifest.md`) và `skin_protect_min`
| id | recommended | skin_protect_min | avoid_tags |
|---|---|---|---|
| wedding | vn_cuoi_phongsu_01, vn_kem_01, cn_naiyouji_01, vn_cam_dao_01 | 60 | `high_contrast_bw`, `intentional_cast` |
| prewedding | vn_kem_01, vn_cam_dao_01, cn_fashi_01, cn_dianyinggan_01, vn_han_01 | 50 | — |
| graduation | vn_han_01, vn_nhat_01, vn_kem_01, vn_hong_01 | 60 | `intentional_cast` |
| corporate | int_tu_nhien_01, int_trung_tinh_01, vn_src_09 | 80 | `lut`, `grain`, `skin_tone` |
| beauty_ad | cn_lengbai_01, cn_naiyouji_01, vn_src_02, vn_trong_lanh_01 | 70 | `grain` |
| fashion | cn_dianyinggan_01, cn_modi_01, vn_src_10, cn_hongkong_01 | 40 | — |
| street | cn_film_01, vn_film_am_01, cn_qingcheng_01, vn_src_09, cn_ccd_01 | 40 | `skin_tone` |
| travel | vn_nhat_01, vn_xanh_reu_01, vn_src_05, cn_senxi_01, vn_src_01 | 40 | — |
| food | int_tu_nhien_01, cn_meilade_01, vn_src_07 | 40 | `cool_cast` |
| product | int_tu_nhien_01, int_trung_tinh_01, cn_modi_01 | 40 | `lut`, `intentional_cast` |
| newborn | vn_kem_01, vn_hong_01, int_tu_nhien_01 | 70 | `grain`, `skin_tone` |
| elderly | int_tu_nhien_01, vn_src_03, vn_src_09 | 60 | `skin_tone` |
| mens | cn_qingcheng_01, vn_src_06, vn_src_09, cn_film_01 | 50 | `pink_skin` |
| aodai | vn_tet_aodai_01, cn_xinzhongshi_01, vn_nau_tay_01, vn_src_10 | 60 | — |
| night_neon | cn_hongkong_01, cn_heijin_01, cn_ccd_01 | 40 | — |

Danh sách trên là thứ tự ứng viên. Tệp phát hành chỉ giữ mục đã qua cả hai cổng và thoả REQ-L04-06/07/10/17. Curator thay mục trượt bằng preset hợp lệ đã qua cả hai cổng để giữ 3–5 mục mỗi hồ sơ khi phát hành pack. Khi pack chưa cài, preset đã gỡ hoặc danh sách hết mục đủ điều kiện, runtime trả 0–5 mục, kể cả rỗng. Cài đặt L01 có thể cấp id thư viện mới khi trùng; phân giải theo đường tương đối trong pack chính thức trước khi dùng id thư viện.
