---
id: PLAN-L04
spec: SPEC-L04
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-L04 (Context Profiles + trend pack)

## 1. Kiểm tra hiến chương
| Điều | Áp dụng |
|---|---|
| 1, 2 | Dữ liệu, preset và xếp hạng cục bộ; thao tác chọn chỉ đổi metadata; áp patch có Undo. |
| 3, 4 | Đo theo spec; dùng renderer Develop chung, đo Lab D50 và golden. |
| 5, 6, 11 | Locale vi/en theo F05, tooltip bốn trường, bàn phím và huy hiệu chữ. |
| 7, 8, 9 | Retouch và preset là opt-in; trần R06, tên trung tính, nguồn/giấy phép kiểm trước phát hành. |
| 10, 12 | Test trước; kiểm schema, dự phòng dữ liệu lỗi, lưu nguyên tử; không panic. |

## 2. Thiết kế
### 2.1 Vị trí và chủ sở hữu
- `resources/context/profiles.v1.json` do Trend Curator sở hữu. `crates/literaw-io/src/context/` đọc tệp, chuẩn hóa id và chuyển dữ liệu retouch cho R06 qua hình dạng hợp đồng; R06 phân giải/kẹp, tránh phụ thuộc ngược.
- `crates/literaw-app/src/context/` điều phối các command trong contract, sidecar P13, phiên mở và tích hợp thư viện L01. Đăng ký commands trong IPC hiện có, build manifest/capability và sinh bindings. UI đặt bộ chọn, thẻ và dialog trong `ui/src/lib/context/`; dùng thư viện preset và wizard U07 hiện có.
- `tools/pack-build/` chuyển research và đóng gói bằng L01. `tools/trend-gate/` điều phối render Develop chung P11, phân tích mặt A02 (M03), vùng da A03/A04 (M04), đo và cập nhật bằng chứng. Golden trong `crates/literaw-testkit/tests/`.

### 2.2 Áp ngữ cảnh
1. Đọc ngữ cảnh đã phân giải; dựng delta từ snapshot hiện tại. Dùng các lá của [params.schema.json P02](../SPEC-P02-processing-graph-params/contracts/params.schema.json) bên dưới. Làm tròn/kẹp theo schema hiện hành.
2. Với warmth khác 0, `temp_mired_delta = −6 × warmth_delta` từ WB as-shot P05; dùng phép đổi mired L01, giữ tint as-shot và chuyển mode thành custom. Nguồn thiếu WB dùng D65 theo P05. Warmth 0 giữ nguyên cả mode, nhiệt độ và tint. Hệ số −6 cho profile độc lập với −3 khi chuyển WB research thành `WbOverlay::Relative` L01.
3. Nếu bật kèm preset, tái sử dụng bước lập `ApplyPlan` và `literaw_preset::resolve` trên ứng viên đang dựng, Amount lấy `amount_default`. Giá trị preset thắng trên lá trùng; nhóm opt-in WB, retouch, optics và crop_aspect theo mặc định L01. Nếu bật kèm làm đẹp và level > 0, dựng lớp qua logic của `ret_apply_auto` và R06 trên cùng ứng viên. Nếu không thể thực hiện một phần đã được yêu cầu, trả lỗi trước khi commit.
4. Commit một merge patch qua `ParamStore` và History P13, source `auto`, `coalesce_key` riêng cho từng lần áp và bỏ patch rỗng. Dùng `common.history.context_apply` với id ngữ cảnh trong `label_params`; ghi giá trị tuyệt đối để Undo và mở lại dùng dữ liệu đã lưu.

| JSON Pointer / dữ liệu | Node hoặc chủ sở hữu |
|---|---|
| `/tone/contrast` | N08, i16 theo kiểu P02, −100..100, step 1 |
| `/saturation` | N11, i16 theo kiểu P02, −100..100, step 1 |
| `/wb/mode`, `/wb/temp_k`, `/wb/tint` | N05; `custom`, u16 2 000..50 000 K step 50, i16 −150..150 |
| `/look/lut_id`, `/look/skin_protect`, `/look/skin_protect_scope` | N13; xử lý theo L01 |
| `/presence/skin_protect` | N10; quy tắc nhóm màu L01 |
| `/retouch/layers` | N15; loại lớp do P02/R01–R04 sở hữu |
| `/effects/grain/amount` | N16 |
| `meta.context_id` | P13 v3, ngoài `DevelopParams`; không làm dirty graph |

### 2.3 Xếp preset
- Lấy danh sách đã lọc theo L01, xếp ổn định theo REQ-L04-12. Dùng id chuẩn khi so metadata `context`/`avoid_context`; chuẩn hóa alias khi đọc. Giữ các preset tránh trong kết quả, kể cả khi có huy hiệu.
- Resolve mục trong danh mục theo pack `trend_2026_1` đã xác minh và đường tương đối `presets/<id>.literaw-preset.json`. Dùng id phiên bản cài đặt mà L01 trả về vì importer có thể cấp id khác khi trùng. Lọc theo context, avoid_context, avoid_tags, mức bảo vệ da và quy tắc level 0/`corporate`; không khuyến nghị preset ngoài pack thay thế khi thiếu mục. Toast ngoài pack dùng lý do chung từ locale.
- `settings.context.suggested_profiles` do U07 ghi, chuẩn hóa bằng loader trước khi chọn mặc định cho ảnh chưa có sidecar. Luồng này chỉ đọc dữ liệu, áp dụng theo REQ-L04-22.

### 2.4 Build và phát hành pack
1. Chuyển ứng viên sang `PresetFile` theo [quy tắc Amount L01](../SPEC-L01-preset-engine/contracts/amount-rules.md); kiểm các path phát sinh bằng schema P02 và lớp/nhóm bằng L01.
2. Render qua đường Develop thực tế bằng cơ chế chung P11/P04 với cấu hình đã ghim; đo cổng máy theo giao thức. BAP ghi kết quả ẩn danh cho các ứng viên qua máy.
3. Tạo pack từ bản ứng viên trùng bản có bằng chứng pass/pass. Dùng manifest và `pack.sig` chuẩn L01. Release chỉ phát hành khi đủ ≥ 30 preset, có bằng chứng nguồn/giấy phép và app xác minh được chữ ký bằng khóa nhà phát hành; kiểm đủ 3–5 mục khuyến nghị hợp lệ mỗi hồ sơ trong bản phát hành.

## 3. Contracts
- `context_profile.schema.json`, `context_profile_types.rs`, `profiles-catalog.md`, `ipc-context.md`.
- `trend-pack-manifest.md`, `bap-lite-protocol.md`, `i18n-keys.md`.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit | Schema, snapshot, alias, dự phòng, locale, pack gate | TC-UNIT-CTX-001…004, TC-UNIT-CTX-006, TC-UNIT-TRD-001 |
| Integration | Sidecar và phiên mở, thứ tự apply, History/Undo, mặc định R06 và xếp preset cục bộ | TC-INT-CTX-001…003, TC-INT-CTX-005 |
| Golden | Bất biến pixel khi chọn/cập nhật danh mục, khi áp/Undo; cổng máy và ảnh preset | TC-GOLD-CTX-001, TC-GOLD-TRD-001 |
| E2E | Selector, thư viện, locale/a11y, thời gian mở → xuất; BAP | TC-E2E-CTX-001…003, TC-E2E-TRD-001 |

## 5. Rollout
- v1 có danh mục, chọn và áp ngữ cảnh, xếp preset theo hồ sơ, tái sử dụng mặc định từ U07.
- Pack là gói cục bộ cài/gỡ qua L01 và có cổng phát hành riêng. Việc triển khai danh mục/selector độc lập với kết quả BAP.
- Profile tùy chỉnh, gợi ý dựa vào đặc trưng ảnh, tự nhận ngữ cảnh, bộ chọn trong hộp xuất lô và cài đặt mặc định riêng hoãn sau v1.

## 6. Rủi ro
| Rủi ro | Giảm thiểu |
|---|---|
| BLK-002, < 30 preset đạt hoặc thiếu khóa nhà phát hành | Giữ pack chờ phát hành; Curator sửa ứng viên và chạy lại. |
| Đường render còn thiếu node, hoặc đường apply chưa thi hành recipe R03 | Loại ứng viên khỏi tập đủ điều kiện cho tới khi render thực thi đầy đủ và có golden/biên bản. |
| Lệch snapshot R06 hoặc WB so với giá trị hữu hiệu của ảnh | Test snapshot R06 chung và golden as-shot/mired với ảnh có/thiếu metadata P05. |
| Mất chỉnh sửa khi ghi context vào ảnh đang mở | Dùng chung trạng thái session và writer; integration test race với autosave/mở lại. |
