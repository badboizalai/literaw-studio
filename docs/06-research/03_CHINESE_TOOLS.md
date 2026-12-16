# 03 — Tool & plugin chỉnh ảnh của Trung Quốc (và cách "reverse" ý tưởng hợp pháp)

> ⚠️ Pháp lý: Rất nhiều nguồn CN phát tán bản crack/"汉化版"/"白金版" (cần keygen, sửa registry → rủi ro mã độc và vi phạm bản quyền). **Không copy code/model/binary.** Ta chỉ nghiên cứu *workflow, UX, danh sách tính năng, kết quả đầu ra* rồi tự triển khai bằng thuật toán/mô hình open-source có license thương mại.

## 1. Danh sách tool chính
| Tool | Loại | Vì sao được ưa chuộng | Tính năng cốt lõi cần học |
|---|---|---|---|
| **DR5 – Delicious Retouch 5** (gốc là panel phương Tây, nhưng phổ biến bậc nhất ở CN qua bản 汉化/白金/至臻) | Panel PS | "一键磨皮", ảnh viện (影楼) dùng hàng loạt | Quick smart retouch, làm trắng da, xoá khuyết điểm, D&B, làm sáng mắt, làm trắng răng, làm sắc nét, nhiều mức mịn |
| **像素蛋糕 PixCake** | App độc lập (Win/Mac/iPad) | AI batch cho studio/ảnh cưới, chuẩn hoá đầu ra | Nhận diện giới tính/tuổi → batch theo nhóm người; 中性灰磨皮 (mịn da kiểu neutral-gray D&B), xoá mụn/nếp nhăn/mạch máu đỏ, **đều màu da**, makeup AI, tạo hình mặt, thân, **chân dài/chân to-nhỏ**, liquify, đọc RAW, chụp tether, trợ lý ngôn ngữ tự nhiên ("像素助手"), lọc ảnh hỏng. Giá ~198–238 tệ/năm |
| **Portraiture (Imagenomic)** | Plugin | Mịn da 1 click, mask tự bỏ qua mắt/môi | Bộ lọc mịn đa tần số + mask màu da |
| **Retouch4me** (Heal, Dodge&Burn, Portrait Volumes, Skin Tone, Eye Vessels, White Teeth, Clean Backdrop, Fabric, Color Match…) | Plugin AI | Hay đi kèm "八合一" pack ở CN | Mỗi tool = 1 model AI làm 1 việc → **kiến trúc modular nên học theo** |
| **ACR 预设 / 后期强 ("光影神话")** | Bộ preset .xmp | Bán theo chủ đề: 日系, 港风, 胶片, 冷白皮, 航拍 | Preset ACR tương thích LR → app ta cần đọc .xmp |
| **PS光影博士** | Panel PS | Hiệu ứng ánh sáng/khối | Light/shadow, contour |
| **StartAI** | Plugin AI PS (CN) | 50+ chức năng AI tích hợp vào PS | Xu hướng "AI all-in-one" trong PS |
| **醒图 Xingtu / 美图秀秀 Meitu / 美颜相机** | App mobile | Chuẩn thẩm mỹ đại chúng (Douyin) | Slider đơn giản, filter theo chủ đề ("蓝调静谧", "森系清新"), beauty 1 chạm |
| **Zone System Express** | Panel | Kiểm soát vùng sáng/màu | Luminosity zones |

## 2. Phân rã tính năng "kiểu Trung" cần có (backlog)
**Da (皮肤):** 磨皮 (mịn da) 3 thuật toán: (a) high-pass/保留细节, (b) 中性灰 (neutral gray D&B — đặc sản CN: lớp xám 50% Soft Light + 2 lớp quan sát đen trắng), (c) AI. 祛斑祛痘 (xoá đốm/mụn), 去皱 (nếp nhăn, có slider giữ lại %), 去黑眼圈 (quầng thâm), 祛红血丝, 肤色统一 (đều màu), 冷白皮/暖白皮 (da trắng lạnh/ấm), 奶油肌 (da kem mờ lì).
**Mặt (五官):** 大眼, 瘦脸, V脸, 下巴, 鼻翼, 嘴型, 发际线, 眉毛; 亮眼 (sáng mắt), 美牙 (trắng răng), 口红/妆容 AI.
**Thân (美体):** 瘦腰, 长腿, 大小腿分别, 瘦手臂, 肩颈, 头身比.
**Ánh sáng/khối (光影):** 立体五官 (tạo khối mặt), 高光/阴影 tự động, 光效 (light rays/glow/漏光).
**Batch (批量):** đồng bộ theo nhóm người, preset theo người, kiểm tra ảnh nhắm mắt/mờ.
**Màu (调色):** 日系, 港风 (Vương Gia Vệ), 胶片, 莫兰迪 (Morandi lì xám), 韩系, 新中式, 冷白皮.

## 3. Mô hình open-source để tái hiện (cần kiểm tra license)
| Chức năng | Model/thuật toán gợi ý |
|---|---|
| Phân vùng mặt (da/mắt/môi/tóc…) | BiSeNet face parsing (bản LiteRT port: MIT, ~22ms/frame trên mobile GPU; yakhyo/face-parsing có ONNX ResNet18 ~43MB). Tránh SegFormer jonathandinu (non-commercial) |
| Landmark mặt (liquify) | MediaPipe Face Landmarker (Apache-2.0, 478 điểm) |
| Chủ thể/trời/người | RMBG/BiRefNet, MODNet (kiểm tra license), SAM-family nhỏ |
| Inpaint/xoá vật | LaMa (Apache-2.0) |
| Denoise RAW | Mô hình kiểu darktable neural restore (rawdenoise-nind), NAFNet/SCUNet (kiểm tra) |
| Demosaic X-Trans | X-veon (ONNX weights) — đáng thử cho Fujifilm |
| Blemish detect | Tự train detector nhỏ (YOLO-n) trên dataset da; hoặc heuristic (local contrast + màu đỏ) |

## Nguồn
- https://zhuanlan.zhihu.com/p/1918322783663952814 ; https://zhuanlan.zhihu.com/p/685006945 (DR5)
- https://apps.apple.com/cn/app/id6447539504 ; https://cj.sina.com.cn/articles/view/7624285856/1c6715ea002002dz2o (像素蛋糕)
- https://imagenomic.com/ ; https://retouch4.me/llms.txt ; https://www.ephotozine.com/article/retouch4me-heal-review-36862
- https://blog.csdn.net/hky218 (光影博士, 后期强 — nguồn blog, chưa xác thực)
- https://gitcode.csdn.net/69ce180e0a2f6a37c59c8362.html (StartAI — bài quảng cáo)
- https://huggingface.co/litert-community/BiSeNet-Face-Parsing-LiteRT ; https://yakhyo.github.io/blog/2024/11/face-parsing-bisenet/
- https://docs.darktable.org/usermanual/5.8/en/module-reference/utility-modules/shared/neural-restore/
- https://discuss.pixls.us/t/x-veon-a-better-demosaic-for-x-trans-100-less-worms/56196
