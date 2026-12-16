# 05 — Glossary Việt / Anh / Trung (Thuật ngữ nhiếp ảnh & retouch)

| Mục | Nội dung |
|---|---|
| Mục đích | Bảng thuật ngữ chuẩn VN/EN/CN; **là nguồn thuật ngữ cho UI, tooltip, sổ hướng dẫn và locale** |
| Phạm vi | Thuật ngữ nhiếp ảnh, xử lý RAW, retouch, quy trình, hệ thống |
| Chủ sở hữu | BA/Product + Trend Curator + Frontend (i18n) |
| Trạng thái | Draft v0.1 |
| Liên kết liên quan | ../03-requirements/03_I18N_L10N_REQUIREMENTS.md, 04_USE_CASES_BUSINESS_RULES.md (BR-026) |

## Cách dùng
- Cột **Việt** là nhãn UI mặc định. Cột **Anh** là nhãn `en.json`. Cột **Trung** là nhãn tham khảo cho `zh.json` (cần người bản ngữ rà soát trước khi phát hành).
- Mỗi thuật ngữ có ID `GL-xxx`; key i18n gợi ý theo quy ước `<module>.<section>.<name>.label` (xem 03_I18N_L10N_REQUIREMENTS.md).
- Khi tên Việt khác nhau theo ngữ cảnh, giữ thuật ngữ gốc tiếng Anh trong ngoặc ở tooltip dài (ví dụ "Kết cấu (Texture)").
- Các thuật ngữ Trung cho retouch lấy từ thực tế công cụ CN (PixCake, DR5; xem 06-research/03). Một số cách dịch Việt (ví dụ "Hóa lỏng" cho Liquify, "Tách tần số") là quy ước đề xuất — **cần xác nhận với photographer VN** (RG-05).
- Quy tắc: viết hoa chữ đầu, không viết tắt không cần thiết; giữ nguyên tên riêng (Lightroom, LUT, ICC).

## A. Cơ bản (Basic)

| ID | Việt (UI mặc định) | English | 中文 | Giải thích ngắn |
|---|---|---|---|---|
| GL-001 | Phơi sáng | Exposure | 曝光 | Độ sáng tổng thể của ảnh, tính bằng EV |
| GL-002 | Tương phản | Contrast | 对比度 | Chênh lệch giữa vùng sáng và tối |
| GL-003 | Vùng sáng | Highlights | 高光 | Phần sáng của ảnh |
| GL-004 | Vùng tối | Shadows | 阴影 | Phần tối của ảnh |
| GL-005 | Điểm trắng | Whites | 白色色阶 | Giới hạn điểm trắng |
| GL-006 | Điểm đen | Blacks | 黑色色阶 | Giới hạn điểm đen |
| GL-007 | Cân bằng trắng | White balance | 白平衡 | Chỉnh để màu trắng đúng màu |
| GL-008 | Nhiệt độ màu | Temperature | 色温 | Slider xanh–vàng |
| GL-009 | Sắc thái | Tint | 色调 | Slider xanh lá–hồng tím (Temp/Tint) |
| GL-010 | Kết cấu | Texture | 纹理 | Chi tiết tần số trung |
| GL-011 | Độ rõ nét cục bộ | Clarity | 清晰度 | Tương phản cục bộ |
| GL-012 | Khử sương mù | Dehaze | 去朦胧 | Giảm mờ khí quyển |
| GL-013 | Độ rực màu | Vibrance | 自然饱和度 | Tăng màu nhạt, bảo vệ da |
| GL-014 | Độ bão hòa | Saturation | 饱和度 | Cường độ màu |
| GL-015 | Tự động | Auto | 自动 | Đề xuất thông số |
| GL-016 | Đặt lại | Reset | 重置 | Về giá trị mặc định |
| GL-017 | Trước/Sau | Before/After | 对比前后 | So sánh |
| GL-018 | Biểu đồ phân bố sáng | Histogram | 直方图 | Phân bố độ sáng |
| GL-019 | Cắt xén sáng | Clipping | 溢出/剪切 | Mất chi tiết ở đầu thang |
| GL-020 | Cháy sáng | Overexposure (blown highlights) | 过曝 | Mất chi tiết vùng sáng |
| GL-021 | Thiếu sáng | Underexposure | 欠曝 | Ảnh quá tối |

## B. Tone & màu (Tone & Color)

| ID | Việt (UI mặc định) | English | 中文 | Giải thích ngắn |
|---|---|---|---|---|
| GL-022 | Đường cong tông màu | Tone curve | 色调曲线 | Đường ánh xạ độ sáng |
| GL-023 | Đường cong tham số | Parametric curve | 参数曲线 | Curve chia 4 vùng |
| GL-024 | Đường cong điểm | Point curve | 点曲线 | Curve chỉnh theo điểm |
| GL-025 | Mờ phim (fade) | Fade | 褪色/雾化 | Nâng điểm đen |
| GL-026 | Hỗn hợp màu (HSL) | HSL / Color mixer | 混色器 (HSL) | Hue/Sat/Lum theo dải màu |
| GL-027 | Sắc độ | Hue | 色相 | Vị trí trên vòng màu |
| GL-028 | Độ sáng màu | Luminance | 明亮度 | Độ sáng của từng dải màu |
| GL-029 | Phân màu | Color grading | 颜色分级 | Chỉnh màu 3 vùng |
| GL-030 | Màu bóng tối | Shadows color | 阴影色彩 | Tint vùng tối |
| GL-031 | Màu vùng giữa | Midtones color | 中间调色彩 | Tint vùng giữa |
| GL-032 | Màu vùng sáng | Highlights color | 高光色彩 | Tint vùng sáng |
| GL-033 | Cân bằng vùng | Balance | 平衡 | Điều hướng giữa shadows–highlights |
| GL-034 | Hòa trộn | Blending | 混合 | Mức chuyển tiếp |
| GL-035 | Màu điểm | Point color | 点颜色 | Chọn một màu cụ thể |
| GL-036 | Hồ sơ màu máy ảnh | Camera profile | 相机配置文件 | Profile màu theo máy |
| GL-037 | Mô phỏng phim | Film simulation | 胶片模拟 | Provia/Velvia/Classic Chrome |
| GL-038 | Bảng tra cứu màu (LUT) | LUT (Look-Up Table) | 查找表 (LUT) | File .cube |
| GL-039 | Cường độ | Amount | 强度/数量 | Mức áp dụng 0–200 cho preset |
| GL-040 | Không gian màu | Color space | 色彩空间 | sRGB/AdobeRGB/P3 |
| GL-041 | Hồ sơ ICC | ICC profile | ICC 配置文件 | Mô tả màu thiết bị |
| GL-042 | Soft-proof | Soft proofing | 软打样 | Xem trước màu in/thiết bị |
| GL-043 | Ngoài gam | Out of gamut | 超出色域 | Màu không hiển thị được |
| GL-044 | Độ lệch màu ΔE | Delta E (ΔE2000) | 色差 ΔE | Đo sai lệch màu |
| GL-045 | Thang xám trung tính | Neutral gray | 中性灰 | Xám 50% dùng trong D&B |
| GL-046 | Màu da | Skin tone | 肤色 | Tông da |
| GL-047 | Da trắng lạnh | Cool-white skin | 冷白皮 | Da trắng ánh hồng/lạnh |
| GL-048 | Da trắng ấm | Warm-white skin | 暖白皮 | Da trắng ánh vàng/ấm |
| GL-049 | Da kem mờ | Creamy skin (matte) | 奶油肌 | Da mịn lì kiểu kem |
| GL-050 | Da mật ong | Honey skin | 蜜糖肌 | Da nâu ấm |
| GL-051 | Tông kem | Cream tone | 奶油色调 | Sáng, ấm nhẹ, fade |
| GL-052 | Tông Hàn | Korean tone | 韩系 | Sáng, lạnh nhẹ, trong |
| GL-053 | Tông Nhật | Japanese tone | 日系 | Sáng, trong, ít bão hòa |
| GL-054 | Tông Hồng Kông | Hong Kong tone | 港风 | Phong cách phim Hồng Kông |
| GL-055 | Tông Morandi | Morandi tone | 莫兰迪 | Xám dịu, lì |
| GL-056 | Tông phim | Film look | 胶片感 | Màu và hạt giống phim |
| GL-057 | Tông Tết | Tet tone | 春节色调 | Đỏ cam, vàng ấm |
| GL-058 | Tông teal-orange | Teal & Orange | 青橙色调 | Bóng xanh ngọc, sáng cam |

## C. Chi tiết, ống kính & hình học (Detail, Optics, Geometry)

| ID | Việt (UI mặc định) | English | 中文 | Giải thích ngắn |
|---|---|---|---|---|
| GL-059 | Làm nét | Sharpening | 锐化 | Tăng độ sắc cạnh |
| GL-060 | Bán kính | Radius | 半径 | Phạm vi làm nét/blur |
| GL-061 | Chi tiết | Detail | 细节 | Slider chi tiết khi làm nét |
| GL-062 | Mặt nạ làm nét | Sharpening mask | 锐化蒙版 | Chỉ làm nét cạnh |
| GL-063 | Giảm nhiễu | Noise reduction | 降噪 | Giảm nhiễu hạt/màu |
| GL-064 | Nhiễu độ sáng | Luminance noise | 明度噪点 | Nhiễu hạt |
| GL-065 | Nhiễu màu | Color noise | 色彩噪点 | Đốm màu |
| GL-066 | Giảm nhiễu AI | AI denoise | AI 降噪 | Dùng mạng nơ-ron |
| GL-067 | Siêu phân giải | Super resolution | 超分辨率 | Nâng độ phân giải |
| GL-068 | Hiệu chỉnh ống kính | Lens correction | 镜头校正 | Méo/vignette/CA |
| GL-069 | Méo hình | Distortion | 畸变 | Cong ảnh |
| GL-070 | Quang sai màu | Chromatic aberration (CA) | 色差 | Viền màu tím/xanh |
| GL-071 | Khử viền màu | Defringe | 去边 | Loại viền |
| GL-072 | Tối góc | Vignette | 暗角 | Góc ảnh tối |
| GL-073 | Cắt ảnh | Crop | 裁剪 | Cắt khung |
| GL-074 | Nắn thẳng | Straighten | 拉直 | Xoay chỉnh ngang |
| GL-075 | Biến đổi phối cảnh | Transform | 变换 | Vertical/Horizontal/Rotate |
| GL-076 | Upright | Upright | 自动校正 | Tự nắn đường thẳng |
| GL-077 | Tỉ lệ khung | Aspect ratio | 宽高比 | 1:1, 4:5, 3:2, 16:9 |
| GL-078 | Quy tắc 1/3 | Rule of thirds | 三分法 | Bố cục |

## D. Mặt nạ & chỉnh cục bộ (Masking)

| ID | Việt (UI mặc định) | English | 中文 | Giải thích ngắn |
|---|---|---|---|---|
| GL-079 | Mặt nạ | Mask | 蒙版 | Vùng áp dụng điều chỉnh |
| GL-080 | Cọ | Brush | 画笔 | Vẽ mask |
| GL-081 | Cọ tự động biên | Auto mask | 自动蒙版 | Bám biên vật thể |
| GL-082 | Lưu lượng | Flow | 流量 | Độ đậm từng nét |
| GL-083 | Độ mềm biên | Feather | 羽化 | Làm mềm biên |
| GL-084 | Độ cứng | Hardness | 硬度 | Độ cứng cọ |
| GL-085 | Dải chuyển tuyến tính | Linear gradient | 线性渐变 | Chuyển sáng/tối tuyến tính |
| GL-086 | Dải chuyển hướng tâm | Radial gradient | 径向渐变 | Elip |
| GL-087 | Mặt nạ dải | Range mask | 范围蒙版 | Theo độ sáng/màu |
| GL-088 | Mặt nạ độ sáng | Luminosity mask | 亮度蒙版 | Chọn theo độ sáng |
| GL-089 | Chọn chủ thể | Select subject | 选择主体 | AI |
| GL-090 | Chọn bầu trời | Select sky | 选择天空 | AI |
| GL-091 | Chọn người | Select people | 选择人物 | AI |
| GL-092 | Phân vùng khuôn mặt | Face parsing | 人脸解析 | Phân vùng da/mắt/môi |
| GL-093 | Cộng/Trừ/Giao | Add/Subtract/Intersect | 添加/减去/相交 | Kết hợp mask |
| GL-094 | Đảo mask | Invert | 反相 | Đảo vùng chọn |
| GL-095 | Lớp phủ mask | Mask overlay | 蒙版叠加 | Hiện mask màu đỏ |

## E. Retouch da (Skin retouch)

| ID | Việt (UI mặc định) | English | 中文 | Giải thích ngắn |
|---|---|---|---|---|
| GL-096 | Làm mịn da | Skin smoothing | 磨皮 | Giảm nhám/khuyết điểm da |
| GL-097 | Làm mịn giữ chi tiết | Detail-preserving smoothing | 保留细节磨皮 | High-pass |
| GL-098 | Bộ lọc thông cao | High-pass | 高反差保留 | Giữ chi tiết cao |
| GL-099 | Tách tần số | Frequency separation | 高低频 | Tách chi tiết/màu |
| GL-100 | Tần số thấp | Low frequency | 低频 | Màu/độ sáng |
| GL-101 | Tần số cao | High frequency | 高频 | Texture |
| GL-102 | Làm mịn trung tính xám | Neutral gray smoothing | 中性灰磨皮 | D&B trên lớp xám |
| GL-103 | Lớp quan sát | Observation layer | 观察层 | Lớp kiểm tra D&B |
| GL-104 | Tạo khối sáng tối (D&B) | Dodge & Burn | 加深减淡 | Làm sáng/tối cục bộ |
| GL-105 | Làm sáng | Dodge | 减淡 | Làm sáng vùng |
| GL-106 | Làm tối | Burn | 加深 | Làm tối vùng |
| GL-107 | Tạo khối khuôn mặt | Portrait volumes | 立体五官 | Nhấn khối |
| GL-108 | Giữ kết cấu da | Texture retention | 保留质感 | % texture giữ lại |
| GL-109 | Xóa mụn | Blemish removal | 祛痘 | Xóa mụn, đốm |
| GL-110 | Xóa đốm | Spot removal | 祛斑 | Xóa đốm nâu |
| GL-111 | Xóa nếp nhăn | Wrinkle reduction | 去皱 | Giảm nếp nhăn |
| GL-112 | Giảm quầng thâm | Dark circle reduction | 去黑眼圈 | Làm sáng vùng dưới mắt |
| GL-113 | Giảm đỏ da | Redness reduction | 祛红血丝 | Khử đỏ |
| GL-114 | Đều màu da | Skin tone evening | 肤色统一 | Cân bằng màu da |
| GL-115 | Làm trắng da | Skin whitening | 美白 | Tăng độ sáng da |
| GL-116 | Sáng mắt | Eye brightening | 亮眼 | Làm sáng mắt |
| GL-117 | Trắng răng | Teeth whitening | 美牙/美白牙齿 | Làm trắng răng |
| GL-118 | Chỉnh môi | Lip adjustment | 唇色调整 | Màu môi |
| GL-119 | Mạch máu mắt | Eye vessels | 眼部红血丝 | Mạch đỏ lòng trắng |
| GL-120 | Điểm sáng trong mắt | Catchlight | 眼神光 | Phản chiếu ánh sáng |
| GL-121 | Da nhựa | Plastic skin | 塑料感皮肤 | Lỗi lạm dụng làm mịn |

## F. Tạo hình (Liquify & Body)

| ID | Việt (UI mặc định) | English | 中文 | Giải thích ngắn |
|---|---|---|---|---|
| GL-122 | Hóa lỏng | Liquify | 液化 | Biến dạng cục bộ |
| GL-123 | Liquify mặt | Face-aware liquify | 人脸液化 | Theo landmark |
| GL-124 | Điểm mốc khuôn mặt | Face landmarks | 人脸关键点 | 478 điểm MediaPipe |
| GL-125 | Mắt to | Eye enlarge | 大眼 |  |
| GL-126 | Thon gọn mặt | Face slim | 瘦脸 |  |
| GL-127 | Mặt chữ V | V-line face | V脸 |  |
| GL-128 | Chỉnh cằm | Chin adjust | 下巴调整 |  |
| GL-129 | Thu gọn cánh mũi | Nose wing narrow | 鼻翼 |  |
| GL-130 | Chỉnh miệng | Mouth shape | 嘴型 |  |
| GL-131 | Đường chân tóc | Hairline | 发际线 |  |
| GL-132 | Thon eo | Slim waist | 瘦腰 |  |
| GL-133 | Chân dài | Long legs | 长腿 |  |
| GL-134 | Tỉ lệ đầu thân | Head-body ratio | 头身比 |  |
| GL-135 | Đẩy/Co/Phồng | Push/Pucker/Bloat | 推/收缩/膨胀 | Cọ liquify |
| GL-136 | Khôi phục | Reconstruct | 恢复 | Hoàn nguyên biến dạng |

## G. Sửa chữa & hiệu ứng (Heal & Effects)

| ID | Việt (UI mặc định) | English | 中文 | Giải thích ngắn |
|---|---|---|---|---|
| GL-137 | Chấm sửa điểm | Spot heal | 污点修复 | Sửa điểm nhỏ |
| GL-138 | Nhân bản | Clone stamp | 仿制图章 | Sao chép vùng |
| GL-139 | Xóa vật thể | Object removal | 去除物体 | AI inpaint |
| GL-140 | Tô vá nội dung | Inpainting | 图像修复 | Điền vùng bị xóa |
| GL-141 | Hạt phim | Film grain | 胶片颗粒 | Hạt |
| GL-142 | Quầng sáng | Glow | 光晕/辉光 | Tỏa sáng |
| GL-143 | Bloom | Bloom | 泛光 | Tỏa sáng vùng sáng |
| GL-144 | Quầng đỏ phim | Halation | 光晕 (Halation) | Quầng đỏ quanh vùng sáng |
| GL-145 | Tia sáng | Light rays | 光线/丁达尔 | Tia sáng thể tích |
| GL-146 | Rò sáng | Light leak | 漏光 | Hiệu ứng phim rò sáng |
| GL-147 | Làm mờ ống kính | Lens blur | 镜头模糊 | Xóa phông |
| GL-148 | Hiệu ứng Orton | Orton effect | 奥尔顿效果 | Mơ màng |
| GL-149 | Làm mềm | Soft focus | 柔焦 | Mềm nét |

## H. Thư viện & quy trình (Library & Workflow)

| ID | Việt (UI mặc định) | English | 中文 | Giải thích ngắn |
|---|---|---|---|---|
| GL-150 | Thư viện | Library | 图库 | Duyệt ảnh |
| GL-151 | Thumbnail | Thumbnail | 缩略图 | Ảnh nhỏ |
| GL-152 | Sao đánh giá | Star rating | 星级 | 1–5 sao |
| GL-153 | Cờ chọn | Pick flag | 标记旗 | Chọn/Loại |
| GL-154 | Nhãn màu | Color label | 颜色标签 | 5 màu |
| GL-155 | Cull | Culling | 筛选 | Chọn ảnh |
| GL-156 | Loại ảnh nhắm mắt | Blink detection | 闭眼检测 | AI |
| GL-157 | Chế độ so sánh | Compare view | 对比视图 | 2–4 ảnh |
| GL-158 | Phim ảnh dải | Filmstrip | 胶片条 | Dải thumbnail |
| GL-159 | Sidecar | Sidecar file | 附属文件 | .literaw.json |
| GL-160 | Không phá hủy | Non-destructive | 非破坏性 | Giữ ảnh gốc |
| GL-161 | Lịch sử | History | 历史记录 | Danh sách thao tác |
| GL-162 | Snapshot | Snapshot | 快照 | Lưu trạng thái |
| GL-163 | Bản sao ảo | Virtual copy | 虚拟副本 | Phiên bản chỉnh khác |
| GL-164 | Đồng bộ cài đặt | Sync settings | 同步设置 | Áp cho nhiều ảnh |
| GL-165 | Sao chép/Dán cài đặt | Copy/Paste settings | 复制/粘贴设置 |  |
| GL-166 | Tự đồng bộ | Auto sync | 自动同步 |  |
| GL-167 | Khớp phơi sáng | Match exposure | 匹配曝光 |  |
| GL-168 | Nhóm theo người | Group by person | 按人物分组 | Nhận diện mặt |
| GL-169 | Hàng đợi | Queue | 队列 | Tác vụ nền |
| GL-170 | Preset | Preset | 预设 | Bộ thông số lưu sẵn |
| GL-171 | Gói trend | Trend pack | 趋势包 | Bộ preset theo mùa |
| GL-172 | Profile ngữ cảnh | Context profile | 场景配置 | Cưới/Kỷ yếu/Studio |
| GL-173 | Lan can an toàn làm đẹp | Beauty guardrail | 美颜护栏 | Cảnh báo lạm dụng |

## I. Xuất ảnh & hệ thống (Export & System)

| ID | Việt (UI mặc định) | English | 中文 | Giải thích ngắn |
|---|---|---|---|---|
| GL-174 | Xuất ảnh | Export | 导出 |  |
| GL-175 | Chất lượng JPEG | JPEG quality | JPEG 质量 | 0–100 |
| GL-176 | Cạnh dài | Long edge | 长边 |  |
| GL-177 | Làm nét đầu ra | Output sharpening | 输出锐化 | Screen/Matte |
| GL-178 | Hình mờ | Watermark | 水印 |  |
| GL-179 | Mẫu đặt tên | Naming template | 命名模板 | {original}_{seq} |
| GL-180 | Tile | Tile | 分块 | Xử lý theo mảnh |
| GL-181 | Pyramid xem trước | Preview pyramid | 预览金字塔 | Đa mức độ phân giải |
| GL-182 | Bộ nhớ đệm | Cache | 缓存 |  |
| GL-183 | Chế độ tương thích GPU | GPU backend | GPU 后端 | DX12/Vulkan |
| GL-184 | Giấy phép | License | 许可证 |  |
| GL-185 | Kích hoạt | Activation | 激活 |  |
| GL-186 | Dùng thử | Trial | 试用 |  |
| GL-187 | Cập nhật | Update | 更新 |  |
| GL-188 | Báo cáo lỗi | Crash report | 崩溃报告 |  |
| GL-189 | Thu thập ẩn danh | Telemetry | 遥测 |  |
| GL-190 | Tooltip | Tooltip | 提示 | Gợi ý khi di chuột |
| GL-191 | Sổ hướng dẫn | User guide | 用户指南 | Help tích hợp |
| GL-192 | Tour giới thiệu | Onboarding tour | 新手引导 |  |
| GL-193 | Phím tắt | Keyboard shortcut | 快捷键 |  |

---
Tổng số thuật ngữ: **193**.
