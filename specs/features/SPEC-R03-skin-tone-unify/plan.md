---
id: PLAN-R03
spec: SPEC-R03
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-R03 (Đều màu da, khử đỏ, tông da)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Thống kê màu da chỉ cục bộ, không log (REQ-R03-23) |
| 2 Không phá hủy | ✔ | 3 lớp tham số trong `retouch.layers[]`; preset lưu bằng id |
| 3 Hiệu năng | ✔ | Thống kê một lần/ROI ≤ 1024 px; NG hữu hạn có halo và cache ở ROI chuẩn |
| 4 Chính xác | ✔ | CPU f32 tham chiếu; Oklab cho phép, Lab D50 cho đo; tile = full |
| 7.1 Rào chắn | ✔ | Mặc định `keep`; trần Δh/C*/ΔL*; mặt + cổ cùng biến đổi; hook G-05/G-06 |
| 7.2 Trung thực | ✔ | Preset mô tả là lựa chọn thẩm mỹ; BAP rút gọn trước phát hành |
| 7.4 Đa dạng da | ✔ | Biến đổi tương đối; preset không làm sáng (`honey`); gate Monk |
| 8 License | ✔ | Không model mới; không LUT/preset bên thứ ba |
| 9 Clean-room | ✔ | Công thức tự đặt từ Oklab (Ottosson), normalized convolution (Knutsson & Westin), nghiên cứu màu da ưa thích công khai |
| 10 Test-first | ✔ | SYN-TONE + test công thức trước code |
| 11 A11y | ✔ | Radio group bàn phím, mô tả văn bản |
| 12 Ổn định | ✔ | Fallback mặt khi thân không đủ tin cậy; mặt low_confidence bỏ qua tự động; dữ liệu legacy bảo toàn |

## 2. Thiết kế
### 2.1 Vị trí
- `literaw-retouch::tone` chứa CPU tham chiếu; `crates/literaw-gpu/shaders/retouch/` chứa kernel WGSL nối theo thứ tự lớp N15. Hoãn gộp pass: `skin_smooth` và `dnb_manual` nằm giữa phần đều màu và phần tông.
- Dùng `literaw_color::oklab::OklabWork` (P04), `literaw_color::skin::protect_weight(x_working, Some(alpha))` và shader `color/skin.wgsl` (P08). Helper đã nhân alpha. Dùng `literaw_testkit::skin_shift::skin_shift` để đối chiếu chất lượng trong test, ngoài runtime.
- Bảng `literaw_retouch::tone::preset::TABLE` cố định trong v1, phiên bản hiện thực tham gia cache key.
### 2.2 Luồng
1. N15 nhận N14 và mask A04. Sau các lớp R02, áp `skin_redness` → `skin_even` → `skin_smooth` → `dnb_manual` → `skin_tone` theo DEC-074 và R01. Gọi A04 trong khung O cho `FaceSkin`/`Neck` theo mặt và `BodySkin` toàn cục. R03 v1 chỉ áp thân trong ảnh một mặt và với plane đủ tin cậy. Dùng `Neck` của M04 Q10 để đo và làm tham chiếu ghép, Basic suy biến về mặt.
2. Tính `SkinColorStats` trên ROI giảm mẫu của lớp tiêu thụ theo R01 §4. Dùng vùng landmark đã đặt tên `skin_patch_left`, `skin_patch_right`, `skin_patch_forehead`. Khóa cache thống kê và NG theo mặt, ROI/thang chuẩn, mask, hash đầu vào lớp, trọng số đầu vào N15 nếu đã cache, `impl_version` và tham số ảnh hưởng trường. Cường độ của chính lớp có thể dùng lại thống kê khi đầu vào không đổi; lớp sau phải đổi khóa khi đầu vào đổi. Dùng chung ROI/thống kê preview và export, cùng halo của kernel hữu hạn khi render tile (DEC-045).
3. `skin_redness`/`skin_even` chỉnh (a, b), riêng `body_match` có ΔL giới hạn; `skin_tone` đổi LCh sau mịn/D&B. Với mask thiếu hoặc không còn gắn đúng mặt, lớp thiếu dữ liệu render identity theo hợp đồng.
4. Trần: ước lượng Amount theo ΔL* trên ROI, giảm Amount cho mặt/thân khi cần; đo lại Δh/chroma/ΔL* và ΔE mặt–cổ trong Lab D50 (MT-1 của P04) theo bảng preset. Retouch không tự thay WB.
5. Tính số đo Lab D50 cho `SkinMetrics` đúng phiên bản từ đầu vào N15 tới sau `skin_tone` trước R04/R05. R06 dùng R01 §5 và `ResolvedContext.max_delta_l` để đánh giá; số đo trước/sau lớp preset dùng riêng cho trần REQ-R03-09.
### 2.3 Quyết định thiết kế
| Vấn đề | Lựa chọn | Lý do |
|---|---|---|
| Preset bằng HSL toàn cục (FR-088) | LCh tương đối với mask da truyền vào `protect_weight` | Không đổi màu nền; tương đối giữ bản sắc tông da (Q2) |
| ΔL tuyệt đối | ΔL tỉ lệ theo L (`L·(1+A·ΔL/70)`) | Cùng % thay đổi cho mọi Monk; tránh da tối bị "xám" |
| Đều màu cả L | Chỉ chroma | L thuộc R01 (khối mặt); tránh "mặt phẳng" (Q4) |
| Guided filter | Không — normalized Gaussian | DEC-040 / RISK-018 |
| Khử đỏ triệt để | ≤ 90 % a*-dư + `keep_flush` | Giữ sắc sống, ửng hồng tự nhiên (09_BEAUTY §2.4) |
| Mạch mảnh trong `skin_redness` | Chi tiết lấy cặp đỏ hơn giữa NG 0,004·W_f và 0,001·W_f; giữ độ chói bằng `Y_trước/Y_sau` | Mức 0,004·W_f chỉ giữ khoảng 29 % biên độ mạch rộng 0,003·W_f; đổi `a, b` ở L Oklab cố định vẫn làm đổi L* (CHG-0088) |
| Phạm vi preset | Mặc định `all_skin` trên ảnh một mặt có mask đáng tin cậy | Giữ chênh màu mặt–cổ trong trần (DEC-076) |
| Nhãn tông da | Giữ key/id; nhãn trung tính vi/en theo spec §6.2 | DEC-076 và DEC-007 (Q3) |
| Tông mật ong | V1 sau gate Monk/BAP, giữ `keep` mặc định | Concept Q-11 (Q5) |
| Tự chọn tông | Chỉ chọn tông tường minh; hoãn phân loại và gợi ý của R03 | Giữ quyền chọn của người dùng (Q7) |
| Chỉ số công bằng | ≤ 1° cho góc, ≤ 5 điểm % cho tỉ lệ, mục tiêu ≤ 3 điểm % | DEC-072/031 (Q9) |

## 3. Contracts
- `contracts/tone-presets.md`, `contracts/skin_tone_types.rs`, `contracts/skin_tone.schema.json` và `contracts/ipc-retouch-tone.md`. P02 `params.schema.json` → `properties.retouch.properties.layers.items`; P13 `sidecar.schema.json` → `$defs.retouch_layer`. Cả ba type đã có trong phong bì P13; params/2 và sidecar/3 giữ nguyên. Lớp mới validate schema chuẩn hóa; đọc dữ liệu cũ qua migration P13 và giữ nguyên lớp không đủ dữ liệu để render.
- `SkinMetrics`, ROI, thứ tự lớp, giao thức Monk và phong bì IPC lấy từ hợp đồng R01. Wire vẫn nhận `cool|warm|keep`, thêm `cream|honey`. T-R03-09 mở rộng F04 và cập nhật API minor/bindings lúc hiện thực. R06 sở hữu cảnh báo; L01 dùng id recipe đã lưu.
- i18n key theo spec §6.2; control trong `retouch.skin`, chuỗi thường mới trong `common.retouch` theo schema F05. T-R03-10 cập nhật vi/en và guide trước khi sinh help catalog.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | bit-identical khi tắt; công thức LCh; trần; even L không đổi; redness a' ≥ a_b | TC-UNIT-SKIN-070…075 |
| Golden | even G3/SYN-TONE; body_match; redness; trần preset; dải DEC-037; Monk | TC-GOLD-SKIN-070…075 |
| Integration | ret_apply_auto + ngữ cảnh; SkinMetrics; tile/preview; Reduced/Basic/low_confidence; thiếu quyền sở hữu thân; riêng tư | TC-INT-SKIN-070…074 |
| E2E | BAP rút gọn; i18n/a11y/nội dung | TC-E2E-SKIN-070, TC-E2E-SKIN-071 |
| Perf | slider, thống kê, render | TC-PERF-SKIN-070 |
- SYN-TONE: nền SYN-SKIN (R01) + trường loang a/b biết trước (σ 0,01–0,03·W_f), mảng đỏ, mạch mảnh, lệch vùng, mặt–cổ lệch ΔE 7; sinh tất định cho 4 nhóm Monk (L* 75/62/48/32).

## 5. Rollout
- Chỉ bật lựa chọn preset đã qua golden, Monk và BAP rút gọn; `keep` luôn có. Một preset chưa đạt vẫn giữ dữ liệu đã lưu, còn UI và thao tác chọn mới chỉ dùng tông đã qua gate.
- Đổi bảng khóa v1 cần CHG, review golden, tăng `impl_version` và quyết định tương thích dữ liệu. Hoãn khảo sát 100+ người xem, gợi ý theo phân loại và khớp tông album.

## 6. Rủi ro & spike
- T-R03-03 đo ΔL*, Δh và C* của bảng v1 trên 30 mặt G3 + SYN-TONE (Q1/Q8). T-R03-12 kiểm công bằng trên ảnh có release, đủ mẫu mỗi nhóm, và chốt preset phát hành bằng BAP.
- Trần có thể hạ hiệu lực dưới Amount yêu cầu; kiểm các AC chất lượng cùng trần trên ảnh thật. Giới hạn cấp Reduced và thiếu plane cổ/thân cần test trên fixture M04; Basic và ảnh nhiều mặt dùng đường mặt theo spec.
- Ánh sáng màu mạnh → thống kê lệch; R03 tương đối, không chỉnh WB.
- Nhạy cảm đạo đức → mặc định `keep`, nội dung qua Content (Q3).
