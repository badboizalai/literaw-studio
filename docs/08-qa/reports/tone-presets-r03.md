# Đo preset tông da v1 trên CPU — T-R03-03

## Phương pháp

- SYN-TONE với seed 2026 và bề rộng mặt 96 px. Bốn nhóm có nhãn L\* 75/62/48/32, mỗi nhóm 8.470 pixel với `face_skin` bằng 1. Dùng phân vị gần nhất 90 của Oklab L trong từng nhóm và trọng số hiệu chỉnh bằng 1.
- Đo trước và sau bằng MT-1 của P04 qua `Mt0::mt1` trên pixel Rec.2020 tuyến tính. Dải dưới đây gộp bốn nhóm. Góc và tỉ lệ C\*ab đo theo pixel. ΔL\*, C\*ab và hue của mặt lấy trên ROI. Hue của mặt là góc của cặp a*, b* trung bình.
- Chạy bằng `cargo test -p literaw-retouch --test tone_caps every_preset_stays_within_the_caps -- --nocapture`. Chạy cả tệp `tone_caps` để kiểm 101 mức Amount với ROI sinh tất định, alpha và trọng số thay đổi, cũng như pixel trung tính, sàn chroma trung bình và hạ Amount theo trần ΔL\*.

## Kết quả SYN-TONE

| Preset | Amount yêu cầu | Amount hiệu lực (%) | Δh_ab tuyệt đối lớn nhất (°) | Tỉ lệ C\*ab sau/trước | ΔL\* trung bình | C\*ab trung bình sau | Mặt giữ hue 42–55° |
|---|---:|---:|---:|---:|---:|---:|---:|
| keep | 40/100 | 0 | 0,0000 | 1,0000–1,0000 | 0,0000 đến 0,0000 | 24,5512–38,8868 | 2/2 |
| cool_white | 40 | 40 | 2,3857 | 0,8839–0,9429 | +1,3186 đến +1,7287 | 21,8008–35,9113 | 2/2 |
| cool_white | 100 | 100 | 4,0000 | 0,8500–0,8901 | +2,0820 đến +3,3539 | 20,8694–33,0548 | 2/2 |
| warm_white | 40 | 40 | 0,5782 | 0,9421–0,9830 | +1,0044 đến +1,3137 | 23,1720–37,6868 | 2/2 |
| warm_white | 100 | 100 | 1,4338 | 0,8591–0,9564 | +2,5149 đến +3,2287 | 21,1882–35,8856 | 1/2 |
| cream | 40 | 40 | 0,9437 | 0,9248–0,9568 | +0,6642 đến +0,9042 | 22,8003–36,6939 | 2/2 |
| cream | 100 | 100 | 2,1145 | 0,8500–0,8901 | +1,5331 đến +1,9511 | 20,8690–33,5101 | 1/2 |
| honey | 40 | 40 | 1,7111 | 1,0391–1,0627 | −0,4460 đến −0,3220 | 26,0099–40,7556 | 1/2 |
| honey | 100 | 100 | 3,5258 | 1,0989–1,1000 | −0,8608 đến −0,6751 | 27,0059–42,7748 | 1/2 |

Amount 40 đo với ngữ cảnh mặc định. Ở Amount 100, ngữ cảnh mặc định và `corporate` cho cùng kết quả vì mức tăng ΔL\* trung bình lớn nhất là +3,3539, trong trần +6 và +4. Kiểm thử riêng dùng giới hạn ΔL\* +0,5 để xác nhận bộ giải hạ Amount và đo lại. C\*ab trung bình thấp nhất sau hiệu chỉnh là 20,8690. Kiểm thử mặt có chroma thấp xác nhận giữ sàn ngay cả khi C\*ab đầu vào dưới 12.

Cột hue chỉ tính hai nhóm có hue gốc trong dải của DEC-037. Hai nhóm L\* 62 và 75 có hue gốc 56,46° và 58,19°. Mẫu L\* 48 có hue gốc 54,27° và ở Amount 100 tăng lên 55,34° với `warm_white`, 55,90° với `cream` và 56,49° với `honey`. Ngưỡng 95% và góc skin line trên vectorscope cần xác minh bằng TC-GOLD-SKIN-074 trên G3.

## Xác nhận trước phát hành

- G3 đã đo 0/30 mặt. BLK-002 còn mở và worktree chưa có bộ G3 kèm quyền sử dụng. TC-GOLD-SKIN-073/074 và xác nhận của Imaging, Trend Curator còn chờ.
- Bảng v1 giữ theo CHG-0078. Quyết định phát hành từng preset cần kết quả golden, Monk và BAP theo hợp đồng.
