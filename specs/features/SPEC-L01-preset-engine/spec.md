---
id: SPEC-L01
title: "Preset engine — định dạng `.literaw-preset.json` có version (JSON Schema), preset một phần (overlay + nhóm), bảng tham số preset được, Amount 0–200 nội suy theo loại tham số (lerp, lerp_mired, lerp_points, lerp_polar, scale, rời rạc), skin_protect, thư viện preset (system/user/pack), preview hover + thumbnail"
status: Approved         # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.2
owner: Tech Lead (A/R) · Imaging Lead (C — ngữ nghĩa Amount cho màu/curve/wheel) · UX (C — browser, nhóm, cảnh báo) · Trend Curator (C — trường provenance/context) · Legal (C — LUT/pack) · QA (C)
refs:
  fr: [FR-118, FR-119, FR-122, FR-123, FR-124, FR-125, FR-126, FR-127]
  us: [US-039, US-040, US-041, US-042, US-043, US-044]
  nfr: [NFR-004, NFR-029, NFR-032, NFR-034, NFR-039, NFR-046, NFR-056, NFR-057]
  br: [BR-003, BR-004, BR-005, BR-006, BR-036]
  imp: [IMP-IO-008, IMP-UI-013, IMP-I18N-007, IMP-SEC-003, IMP-TRD-002]
  adr: []
  dec: [DEC-007, DEC-010, DEC-011, DEC-012, DEC-013, DEC-030, DEC-037, DEC-053, DEC-058, DEC-059, DEC-060, DEC-076, DEC-085, DEC-090, DEC-091, DEC-092, DEC-093, DEC-132, DEC-154]
  risk: [RISK-006, RISK-011]
  depends: [SPEC-P02, SPEC-P05, SPEC-P06, SPEC-P07, SPEC-P08, SPEC-P13, SPEC-P11, SPEC-F04, SPEC-F05]
  consumers: [SPEC-L02, SPEC-L03, SPEC-L04, SPEC-U03, SPEC-U08]
---
# SPEC-L01 — Preset engine

> Thuật ngữ: Concept Clarity §2 ("**Preset = tập tham số**", Amount, Non-destructive), §4.4 (chuẩn trend preset). Hiến chương 2.1 (không phá hủy), 5.1 (tên preset qua i18n), 7.1–7.2 (mặc định an toàn, mô tả trung thực), 8 (license LUT/asset), 9.3 (định dạng preset công khai, không thương hiệu bên thứ ba), 12.1–12.2 (parser an toàn), 10 (test trước). Quyết định: **DEC-012** (Rust là nguồn, schema sinh tự động), **DEC-013** (History RFC 6902), **DEC-059** (`lerp_polar` cho wheel do L01 định nghĩa), **DEC-037/058** (`protect_weight` của SPEC-P08), **DEC-060** (LUT lưu gốc ≤ 65³ f32), **DEC-076** (preset tông da qua R03, nhãn trung tính). Dữ liệu tham số: SPEC-P02 `params.schema.json` (`x-literaw.amount`, `node`, khoảng), `path-to-node.md`; Amount theo node: SPEC-P05 REQ-P05-22 (WB theo mired), SPEC-P06 REQ-P06-11 (`lerp_points`), SPEC-P07 plan §2.11 (`lerp_wheel`), SPEC-P08 REQ-P08-08/10 (Amount LUT, `skin_protect`). History/sidecar: SPEC-P13 (entry `label_params`, `source = preset`, migration `migrate_params_vN`). Nguồn thiết kế: `04-architecture/06_DATA_MODEL_FORMATS.md` §3 (bản phác preset JSON — spec này thay thế phần mâu thuẫn, xem §9), `07-engineering/05_API_CONTRACTS.md` §8.
>
> **Clean-room:** định dạng preset là định dạng riêng của dự án (JSON, schema công bố trong repo). Ngữ nghĩa Amount 0–200 theo mô tả hành vi công khai (BR-003, tài liệu người dùng Lightroom về "Preset Amount" — chỉ mô tả hành vi). Không đọc/chép mã preset engine của darktable/RawTherapee/RapidRAW (`13-open-source/03` §0).

## 1. Bối cảnh & mục tiêu
Preset là cách người dùng VN/CN "có look" nhanh nhất (US-039, US-041) và là kênh phân phối giá trị chính của sản phẩm (trend pack, RISK-016). Preset engine phải: (1) có **định dạng file ổn định, có version**, đọc được preset cũ và an toàn với file lạ; (2) cho phép **preset một phần** — chỉ màu, chỉ tone, không đụng crop/retouch (US-043, BR-006); (3) **Amount 0–200** đúng nghĩa theo từng loại tham số (số, nhiệt độ màu, đường cong, bánh xe màu, LUT, rời rạc) với Amount 0 = **đúng trạng thái trước khi áp** và 100 = đúng preset (FR-119, BR-003); (4) **bảo vệ da** khi look mạnh (`skin_protect`, 03_COLOR §4.1); (5) thư viện có tìm kiếm, yêu thích, gói pack, preview hover ≤ 150 ms (FR-122, FR-125).

Người hưởng lợi: photographer cưới/kỷ yếu (áp look hàng loạt, giảm Amount 70–80 % giữ da), creator mới (hover chọn look), Trend Curator (đóng gói trend pack bằng dữ liệu, không cần code — RISK-011), SPEC-L02 (đích của import `.xmp`), SPEC-L04 (trend pack + gợi ý theo ngữ cảnh).

## 2. Phạm vi
- **Trong phạm vi:**
  - Định dạng `.literaw-preset.json` v1: JSON Schema 2020-12 sinh từ Rust (`contracts/preset.schema.json`), trường định danh, tên/mô tả (key i18n cho preset hệ thống, văn bản cho preset người dùng), `category`, `tags`, `context`/`avoid_context`, `provenance`, `amount_default`, `groups`, `params` (overlay), `params_schema_version`, `skin_protect`, `retouch_recipe`, `assets` (LUT `.cube`), `extra` (giữ trường lạ).
  - Bảng **tham số preset được** (`yes` / `opt_in` / `never`) và **nhóm** (tone, color, look, detail, effects, wb, retouch, optics, crop_aspect) — `contracts/amount-rules.md`.
  - **Amount engine**: nội suy theo loại (`lerp`, `lerp_mired`, `lerp_points`, `lerp_polar`, `scale`, `discrete`), kẹp theo schema khi > 100, không ngoại suy retouch/`skin_protect`.
  - Áp preset = 1 patch qua `ParamStore` (P02) = 1 entry History (P13); gộp chỉnh Amount trong 3 s (BR-004); chỉnh lại Amount sau khi mở lại ảnh (tái dựng trạng thái trước từ entry History).
  - `skin_protect` của preset → `look.skin_protect` + `presence.skin_protect` + `look.skin_protect_scope` (CHG-007, DEC-092).
  - WB tương đối trong preset (`temp_mired_delta`, `tint_delta`).
  - Thư viện: nguồn system/user/pack, thư mục, yêu thích, đổi tên, xóa (qua Thùng rác), sắp xếp kéo-thả, tìm kiếm không dấu; lưu preset từ ảnh; preview hover; thumbnail preset trên ảnh hiện tại; cài/gỡ `.literaw-pack` (kiểm toàn vẹn, chữ ký tùy chọn); preset kèm LUT (FR-127).
  - IPC `preset_*` (tauri-specta), lỗi `E_PRESET_INVALID`, sự kiện; fuzz parser preset/pack.
- **Ngoài phạm vi (Out of scope):**
  - Import/export `.xmp` Lightroom/ACR (SPEC-L02); nội dung trend pack, Context Profiles, gợi ý preset (SPEC-L04).
  - Thuật toán từng node (P05–P10, L03), toán `lerp_points` (P06) và `lerp_wheel` (P07) — L01 chỉ điều phối và định nghĩa quy tắc chọn loại.
  - Batch apply/sync nhiều ảnh, hàng đợi (SPEC-U08); copy/paste settings (IMP-IO-011).
  - UI panel Develop (SPEC-U03); bộ preset xuất (SPEC-P12); preset tông da R03 (`skin_tone` — SPEC-R03).
  - Marketplace, tải pack qua mạng, ký pack bởi bên thứ ba, khóa tin cậy do người dùng thêm (v2); `.lrtemplate` (v1.1).
  - **Hoãn v1.x (CHG-0051):** texture light leak trong `assets` (DEC-093: leak sinh thủ tục), LUT Hald trong preset (chờ T-P08-11; v1 chỉ `.cube`), lưu tham số lớp retouch dạng mẫu (Q5).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-L01-01 | Ubiquitous | Tệp preset `.literaw-preset.json` SHALL hợp lệ theo `contracts/preset.schema.json` (`$id` `https://literaw.app/schema/preset/1.json`, `schema_version = 1`) sinh từ kiểu Rust (`contracts/preset_types.rs`, DEC-012); trường bắt buộc: `schema_version`, `id` (`^[a-z0-9_]{1,64}$`), `version` (semver), `name`, `params_schema_version`, `params`, `groups`, `amount_default`. | FR-118, DEC-012 |
| REQ-L01-02 | Ubiquitous | `params` SHALL là **overlay thưa** cùng cấu trúc snake_case với `DevelopParams` (P02): path vắng mặt = **không chạm** (khác sidecar, nơi vắng = default); path có mặt, kể cả bằng default, = đặt giá trị đó. | FR-118, FR-123 |
| REQ-L01-03 | Ubiquitous | Mỗi lá của `params_schema()` (P02) SHALL có đúng 1 lớp preset (`yes` / `opt_in` / `never`), và mỗi lá `yes`/`opt_in` thuộc đúng 1 nhóm, theo `contracts/amount-rules.md`; path `never` (`geometry.crop.{x,y,w,h,angle}`, `geometry.{rotate,flip_h,perspective}`, `lens.profile_id`, `demosaic.method`, `tone.method`, `exposure.hl_reconstruct`, `ai.*`, `masks`, `heal.ops`, `retouch.layers`) SHALL không được ghi khi lưu và bị bỏ qua (có báo cáo) khi nạp; test SHALL fail nếu có lá chưa phân lớp. | FR-123, BR-006 |
| REQ-L01-04 | Event | WHEN `preset_apply{sessionId, presetId, amount, groups?}` với amount t = amount/100 ∈ [0, 2], hệ thống SHALL lấy A = tham số hiện tại, B = A ⊕ overlay(preset ∩ nhóm được chọn), tính P(t) từng path theo REQ-L01-05 và gửi **một** patch qua `ParamStore` (`source = preset`) tạo **một** entry History có `label_key = common.history.preset_apply`, `label_params = {preset_id, preset_hash, amount, groups}` (`preset_hash` = 64 hex blake3 của preset canonical; `groups` = tên nhóm nối bằng dấu phẩy theo thứ tự `PresetGroup`, vì `sidecar.schema.json` chỉ cho giá trị string/number/boolean). | FR-119, BR-004, REQ-P13-17, DEC-090 |
| REQ-L01-05 | Ubiquitous | Nội suy SHALL theo `x-literaw.amount` của path (`AmountRule` P02): `lerp` → `A + t(B − A)` làm tròn theo `step`; `lerp_mired` → `1/T = (1 − t)/T_A + t/T_B`; `lerp_points` → `lerp_points` (REQ-P06-11); `lerp_polar` → `lerp_wheel` cho cặp (h, s) của wheel (DEC-059, P07 plan §2.11), `l` lerp số; `scale` (`look.amount`) → lerp nếu `look.lut_id` và `look.film_sim` của A = B, ngược lại `round(B·t)`; `discrete` (enum, bool, chuỗi, id) → A khi t = 0, B khi t > 0; mọi kết quả với t > 1 SHALL kẹp vào [min, max] của schema. | FR-119, BR-003, DEC-059, DEC-092, REQ-P05-22, REQ-P02-42 (CHG-007) |
| REQ-L01-06 | Ubiquitous | Với t = 0 hệ thống SHALL trả thẳng A, không qua công thức (canonical bytes và `params_hash` P02 bằng nhau, ảnh bit-identical, không tạo entry History); với t = 1 SHALL trả thẳng B; với path `lerp` và t ∈ [0, 1] giá trị SHALL nằm giữa A và B. | FR-119, BR-003 |
| REQ-L01-07 | Event | WHEN người dùng đổi Amount của preset vừa áp trong vòng 3 s kể từ lần đổi trước và không có chỉnh sửa khác xen giữa, hệ thống SHALL tính lại P(t) từ cùng A, B và **gộp** vào cùng entry History (cập nhật `value` và `label_params.amount`, giữ `old`); sau 3 s, lần đổi SHALL tạo entry mới `common.history.preset_amount` cùng `label_params`. Đổi về 0 trong 3 s làm entry thành không-đổi và bị bỏ (REQ-P13-18); lần đổi khác 0 kế tiếp trong phiên SHALL ghi lại là `preset_apply`. | BR-004, DEC-090 |
| REQ-L01-08 | State | WHILE preset gần nhất còn "hoạt động", Amount SHALL chỉnh được, kể cả sau khi đóng/mở lại ảnh. Hoạt động = trong phần History đã áp (`entries[..head]`) có entry `preset_apply` gần nhất, mọi entry sau nó hoặc là `preset_amount` cùng `preset_hash`, hoặc không chạm path của preset; và tệp preset còn, hash khớp. A SHALL tái dựng từ giá trị `old` của patch RFC 6902 trong entry `preset_apply` đó (op `add` ⇒ mặc định theo loại nguồn; path của preset không có trong patch ⇒ giá trị hiện tại); B dựng lại từ tệp preset. Khi hết hoạt động hoặc entry gốc đã bị cắt, thẻ Amount SHALL hiển thị "đã tách" (`preset.card.detached`) và vô hiệu. | FR-119, DEC-013, DEC-090 |
| REQ-L01-09 | Event | WHEN người dùng chọn tập nhóm khi áp (FR-123), mọi path thuộc nhóm không chọn SHALL bit-identical với A, trừ `look.{skin_protect, skin_protect_scope}` đi cùng nhóm `color` (REQ-L01-10/11); nhóm `opt_in` (`wb`, `retouch`, `optics`, `crop_aspect`) SHALL mặc định **không chọn** trừ khi người dùng tích. WHEN nhóm `crop_aspect` được áp với t > 0 và tỉ lệ khác A, hệ thống SHALL tính lại `geometry.crop.{x,y,w,h}` bằng `geom::fit_crop` (REQ-P10-13) trong cùng patch để ảnh không méo (REQ-P10-11/12); `free`/`custom` SHALL bị bỏ qua có báo cáo. | FR-123, BR-006, US-043, DEC-091 |
| REQ-L01-10 | Ubiquitous | WHERE preset có trường gốc `skin_protect` = P ∈ [0, 100] và nhóm `color` hoặc `look` được áp, hệ thống SHALL đặt `look.skin_protect = P` (loại `lerp`, không ngoại suy khi t > 1) và, khi nhóm `color` được áp và P > 0, `presence.skin_protect = true`; trường gốc vắng = không chạm (DEC-091). Trường gốc là nguồn duy nhất: path `look.skin_protect`, `look.skin_protect_scope`, `presence.skin_protect` trong `params` SHALL bị bỏ qua có báo cáo. Preset nhóm `color`/`look` không có P > 0 SHALL bị cảnh báo khi lưu vào pack (Concept §4.4 (3)). | 03_COLOR §4.1, Concept §4.4, REQ-P08-10 |
| REQ-L01-11 | Event | WHEN preset có P > 0 và nhóm `color` được áp, hệ thống SHALL đặt `look.skin_protect_scope = color_stack` (`discrete`; REQ-P02-43), để N13 trộn về **đầu vào N11** theo REQ-P08-30: `x_out = x₁₃ + (x₁₁ − x₁₃)·(P/100)·w(x₁₁)` với `w` = `protect_weight` (DEC-037/058); khi chỉ áp nhóm `look`, phạm vi SHALL giữ nguyên. | DEC-092, DEC-058, REQ-P08-30 (CHG-007) |
| REQ-L01-12 | Ubiquitous | Với t > 1, hệ thống SHALL không ngoại suy `retouch_recipe` (cường độ retouch nhân `min(t, 1)`) và `skin_protect`; khi t > 1,30 UI SHALL hiển thị cảnh báo không chặn `common.warning.preset_strong`; preset trong pack SHALL có `amount_default ≤ 100`. | Hiến chương 7.1, UX-006, Concept §4.4 |
| REQ-L01-13 | Ubiquitous | `params.wb` của preset SHALL nhận dạng tuyệt đối `{mode?, temp_k?, tint?}` (có `temp_k`/`tint` mà không có `mode` ⇒ `wb.mode = custom`) hoặc tương đối `{relative: {temp_mired_delta, tint_delta}}` (⇒ `wb.mode = custom`): B.`temp_k` = `1e6/(1e6/T_asShot + temp_mired_delta)` kẹp [2000, 50000], B.`tint` = `tint_asShot + tint_delta` kẹp [−150, 150]. Gốc là WB as-shot (`nodes::wb::resolve`), không phải WB đang chỉnh, để thử nhiều preset liên tiếp không cộng dồn. T_A/tint_A khi nội suy SHALL là giá trị **hiệu dụng** của A (với `mode = as_shot`/`auto`, `wb.temp_k` lưu trong params không phải nhiệt độ thật). | FR-119, REQ-P05-02, REQ-P05-22 |
| REQ-L01-14 | Event | WHEN nạp tệp preset (thư viện, kéo-thả, pack), hệ thống SHALL: kiểm kích thước ≤ 1 MiB, độ sâu ≤ 32, ≤ 4 096 lá; `params_schema_version` cũ hơn → migrate phần `params` theo chuỗi `migrate_params_vN` (P13 `migrations.md`; phiên bản nhỏ nhất hỗ trợ = 2 = `PARAMS_SCHEMA_VERSION` hiện tại nên 1.0 phát hành với chuỗi rỗng); < 2 → `E_PRESET_INVALID`; mới hơn → nạp chỉ-đọc, bỏ path lạ + báo cáo; giá trị ngoài khoảng → kẹp + báo cáo; trường lạ cấp gốc → giữ trong `extra` và ghi lại nguyên vẹn. | FR-118, NFR-032, REQ-P13-03, Q-P02-08 |
| REQ-L01-15 | Unwanted | IF tệp preset không phải JSON hợp lệ, thiếu trường bắt buộc, `id` sai mẫu, hoặc vượt giới hạn THEN hệ thống SHALL trả `E_PRESET_INVALID{reason, pointer}` (key `common.error.preset_invalid`, DEC-011), không panic, không thêm vào thư viện; parser SHALL có fuzz target `preset_parse`. | NFR-032, IMP-SEC-003, Hiến chương 12.1 |
| REQ-L01-16 | Event | WHEN `preset_save{sessionId, name, groups, category, tags, folder?}`, hệ thống SHALL ghi overlay gồm **mọi** lá lớp `yes`/`opt_in` của các nhóm được chọn (kể cả giá trị default), trường gốc `skin_protect` = `look.skin_protect` khi chọn `color`/`look`, `params_schema_version` hiện tại, `provenance.source = "user"`, ghi nguyên tử (tạm + rename) vào thư mục user, và preset SHALL xuất hiện trong `preset_list` ≤ 1 s. | FR-124, US-042, DEC-091, Hiến chương 2.3 |
| REQ-L01-17 | Ubiquitous | Thư viện SHALL gộp 3 nguồn: `system` (tài nguyên ứng dụng, chỉ-đọc), `user` (`%APPDATA%/LiteRAW/presets/user/`), `pack` (`%APPDATA%/LiteRAW/presets/packs/<pack_id>/`); hỗ trợ thư mục, yêu thích, đổi tên, xóa preset user qua Thùng rác hệ thống, sắp xếp kéo-thả lưu bền; tìm kiếm theo tên vi/en (bỏ dấu, NFC) và tag SHALL trả kết quả ≤ 100 ms p95 với 2 000 preset. | FR-122, Hiến chương 2.2 |
| REQ-L01-18 | Event | WHEN người dùng rê chuột lên preset (`preset_preview{sessionId, presetId, amount}`), hệ thống SHALL render P(t) trên ảnh hiện tại ở level L3 hoặc thô hơn mà không đổi params/History/sidecar/`paramsVersion`, frame đầu ≤ 150 ms p95 Tier B, và hủy (latest-wins) khi rời chuột hoặc chuyển preset khác. | FR-125, US-040 |
| REQ-L01-19 | Ubiquitous | Thumbnail preset trong browser SHALL render trên ảnh hiện tại (cạnh dài ≤ 256 px) với ưu tiên thấp qua `render_thumbnail` (P11), cache theo (`params_hash` ảnh, hash nội dung preset, amount, `impl_version` tổng hợp), ≤ 150 ms/preset Tier B; khi chưa mở ảnh SHALL dùng `thumbnail` đóng gói của preset (ảnh mẫu có license rõ, IMP-TRD-002), không có thì ô giữ chỗ. | FR-125, IMP-UI-013 |
| REQ-L01-20 | Event | WHEN preset có `assets.lut {file, sha256, input_space}` (`.cube`) được cài/nhập từ pack, hệ thống SHALL kiểm sha256, nhập qua thư viện LUT của P08 (`LutLibrary::import`, id `u_…`, DEC-060) và ghi lại `look.lut_id` trong overlay bằng id thư viện; LUT người dùng SHALL không được nhúng vào pack xuất khi người dùng chưa xác nhận; xuất `json` không bao giờ nhúng LUT. | FR-127, US-044, REQ-P08-13 |
| REQ-L01-21 | Event | WHEN `preset_import_pack{path}` với tệp `.literaw-pack` (zip), hệ thống SHALL kiểm: ≤ 2 000 mục, tổng giải nén ≤ 256 MiB, tỉ lệ nén ≤ 100, không đường dẫn tuyệt đối/`..`/liên kết, `pack.json` liệt kê sha256 mọi tệp khớp; cài **tất cả hoặc không** (thư mục tạm + rename); chữ ký ed25519 `pack.sig` (nếu có) xác minh **chỉ** bằng khóa công khai của nhà phát hành nhúng trong ứng dụng → nhãn "đã xác minh", không có/không khớp → nhãn "không rõ nguồn" và chỉ cài sau khi người dùng xác nhận; gỡ pack SHALL chỉ xóa tệp của pack, không chạm preset user. | FR-126, US-041, Hiến chương 12.3 |
| REQ-L01-22 | Unwanted | IF preset tham chiếu LUT/model không có, `retouch_recipe` khi `ret_apply_auto` (SPEC-R01…R03) chưa có, hoặc path không hỗ trợ ở phiên bản này THEN áp preset SHALL bỏ qua phần đó, áp phần còn lại, trả `ApplyReport{skipped[]}` và UI hiển thị toast một lần; params hiện có SHALL không bị hỏng. | FR-127, Hiến chương 12.1 |
| REQ-L01-23 | Ubiquitous | Tên preset hệ thống SHALL lấy từ key `preset.builtin.<id>.{label, tooltip_short, tooltip_long, guide_anchor}` (DEC-007; id hệ thống bắt đầu bằng chữ, ≤ 40 ký tự theo `Segment` của F05); preset user/pack lưu tên dạng văn bản `{vi, en?}` (nội dung người dùng) hiển thị theo locale với fallback vi → en → `id`; tag/category hệ thống hiển thị qua key `common.preset.tag.<tag>`/`common.preset.category.<cat>`, tag không có key hiển thị nguyên văn. | Hiến chương 5.1, IMP-I18N-007, FR-118 |
| REQ-L01-24 | State | WHILE người dùng kéo Amount, frame preview SHALL p95 ≤ 16/33/60 ms (Tier A/B/C); tính P(t) cho preset ≤ 200 path SHALL ≤ 0,5 ms; áp preset tới frame đầu SHALL trong cùng ngân sách. | NFR-004, DEC-023 |
| REQ-L01-25 | Ubiquitous | Kết quả P(t) SHALL tất định: cùng (A, preset, t, groups) → cùng canonical bytes trên mọi máy/OS; ghi preset SHALL dùng JSON canonical (khóa sắp xếp, số theo `step`) để snapshot ổn định. | NFR-034 |
| REQ-L01-26 | Ubiquitous | Tệp preset SHALL không chứa đường dẫn ảnh, EXIF, `fast_hash`, dữ liệu khuôn mặt hay mask; `preset_save` SHALL lọc mọi path `never` và metadata ảnh. | Hiến chương 1.3–1.4, NFR-046 |
| REQ-L01-27 | Ubiquitous | Mọi control của browser/thẻ preset SHALL có key i18n 4 trường (DEC-007), tooltip ngắn ≤ 80 ký tự (DEC-010), điều khiển bằng bàn phím (mũi tên chọn, Enter áp, Shift+mũi tên đổi Amount 5 %), `aria-label`, và mục hướng dẫn `09-preset-va-ngu-canh`. | Hiến chương 5–6, 11, NFR-056, NFR-057 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-L01-01** (REQ-L01-01, 14, 15)
  - Given bộ PRESET-SET (≥ 40 tệp hợp lệ: đủ nhóm, có/không LUT, `params_schema_version` cũ, trường lạ) + 60 tệp hỏng (JSON sai, thiếu trường, id sai, sâu 64, 5 MiB, NaN dạng chuỗi), When nạp, Then tệp hợp lệ round-trip bằng nhau (Eq) và trường lạ giữ trong `extra`; chuỗi migrate (giả lập trong test, như P13) nâng đúng `params_schema_version`; bản mới hơn → chỉ-đọc; `params_schema_version` < 2 → từ chối; tệp hỏng → `E_PRESET_INVALID` đúng `reason`/`pointer`; fuzz `preset_parse` 1 h không crash/OOM.
  - Kiểm chứng: TC-UNIT-PRESET-001, TC-UNIT-PRESET-005, TC-UNIT-PRESET-006, TC-UNIT-PRESET-020
- **AC-L01-02** (REQ-L01-02, 03)
  - Given preset chỉ có `tone.shadows = 0` và `hsl.orange.s = −15`, When áp 100 lên ảnh có `tone.shadows = 30`, `tone.highlights = −20`, crop 4:5, Then `shadows = 0`, `orange.s = −15`, `highlights = −20` và crop không đổi; Given tệp chứa `geometry.crop.x`, When nạp, Then path bị bỏ + báo cáo; mọi lá của `params_schema()` P02 (kể cả `curve.*` không có `neutral`, `ai.*`, `heal.ops`) có lớp preset (test liệt kê).
  - Kiểm chứng: TC-UNIT-PRESET-021
- **AC-L01-03** (REQ-L01-04, 05, 06)
  - Given A ngẫu nhiên hợp lệ và preset ngẫu nhiên (proptest 10 000 ca), When t = 0 / 0,5 / 1 / 2, Then t = 0 ⇒ `params_hash` = A và không entry History; t = 1 ⇒ = B; `lerp` ở t = 0,5 nằm giữa; t = 2 ⇒ trong [min, max]; `temp_k` 3 000 → 6 000 ở t = 0,5 ⇒ 4 000 K (mired); wheel (30°, 10) → (190°, 8) ở 0,5 ⇒ theo `lerp_wheel` P07; curve theo REQ-P06-11; `look.lut_id` A ≠ B, B.`look.amount` = 80 ⇒ `look.amount = round(80·t)` với t > 0, và t = 0 giữ nguyên `look.*` của A.
  - Kiểm chứng: TC-UNIT-PRESET-003, TC-UNIT-PRESET-004, TC-UNIT-PRESET-022
- **AC-L01-04** (REQ-L01-07, 08)
  - Given đã áp preset 80, When đổi Amount 60 sau 1 s rồi 40 sau 2 s nữa, Then History có 1 entry với `amount = 40`; When đổi 30 sau 4 s, Then có thêm entry `preset_amount`; Given đóng/mở lại ảnh, When đổi Amount, Then kết quả = P(t) với A tái dựng từ entry `preset_apply` gốc chuỗi (không phải từ entry `preset_amount`); Given undo qua entry preset, hoặc tệp preset đã xóa/sửa (hash khác), Then thẻ "đã tách"; Given sau đó chỉnh `tone.shadows` (path của preset), Then thẻ hiển thị "đã tách", slider vô hiệu.
  - Kiểm chứng: TC-INT-PRESET-001, TC-INT-PRESET-002
- **AC-L01-05** (REQ-L01-09)
  - Given preset đủ nhóm (gồm wb, retouch_recipe), When áp với nhóm mặc định, Then `wb.*` và `retouch.*` bit-identical; When bỏ chọn `color`, Then mọi path nhóm color bit-identical với A; When tích `wb`, Then WB đổi theo preset; When tích `crop_aspect` (preset 4:5) trên ảnh crop 3:2, Then `geometry.crop` mới = `fit_crop` tỉ lệ 4:5, không méo ảnh, cùng 1 entry History; Given preset `skin_protect = 60` và chỉ chọn `color`, Then nhóm `look` chỉ đổi `skin_protect` và `skin_protect_scope`.
  - Kiểm chứng: TC-UNIT-PRESET-023, TC-E2E-PRESET-001
- **AC-L01-06** (REQ-L01-10, 11)
  - Given preset LUT teal-orange (SYN-LOOK của P08) `skin_protect = 60` trên G3, When áp 100, Then `look.skin_protect = 60`, `presence.skin_protect = true`, pixel trong mục tiêu DEC-037(1) có Δh_ab ≤ 8°; Given preset kèm HSL orange −30 và nhóm `color` được áp, Then `look.skin_protect_scope = color_stack` và Δh_ab da giảm ≥ 50 % so với `lut`, nền (w = 0) bit-identical.
  - Kiểm chứng: TC-GOLD-PRESET-001, TC-UNIT-PRESET-024
- **AC-L01-07** (REQ-L01-12)
  - Given preset có `retouch_recipe{level:2}` và `skin_protect = 60`, When Amount 200, Then cường độ retouch = mức t = 1, `look.skin_protect = 60`; When Amount 131, Then cảnh báo `common.warning.preset_strong` hiển thị (không chặn); Given lưu preset vào pack với `amount_default = 120`, Then bị từ chối với lý do.
  - Kiểm chứng: TC-UNIT-PRESET-025, TC-E2E-PRESET-002
- **AC-L01-08** (REQ-L01-13)
  - Given ảnh as-shot 5 000 K, tint +5, preset `relative{temp_mired_delta: −24, tint_delta: 5}`, When áp 100 / 50, Then `temp_k` = 1e6/(200 − 24) ≈ 5 682 K (theo step 50 ⇒ 5 700), tint 10; ở 50 theo mired giữa A hiệu dụng (5 000 K, dù `wb.temp_k` lưu trong params là mặc định 5500) và B; áp lại cùng preset lần hai ⇒ cùng kết quả (không cộng dồn); Given `{temp_k: 60 000}`, Then kẹp 50 000 + báo cáo.
  - Kiểm chứng: TC-UNIT-PRESET-026
- **AC-L01-09** (REQ-L01-16, 26)
  - Given ảnh đã chỉnh (tone, HSL, crop, mask, retouch), When lưu preset nhóm tone + color, Then tệp chứa mọi lá nhóm tone/color (kể cả 0), không có crop x/y, mask, retouch layer, đường dẫn, EXIF; xuất hiện trong danh sách ≤ 1 s; kill tiến trình khi ghi ⇒ không có tệp hỏng.
  - Kiểm chứng: TC-INT-PRESET-003
- **AC-L01-10** (REQ-L01-17)
  - Given 2 000 preset (system + user + 3 pack, tên vi có dấu), When tìm "tone kem", "tone kém", "kem", tag `film`, Then kết quả đúng (không dấu), p95 ≤ 100 ms; đổi tên, yêu thích, kéo-thả sắp xếp còn sau khởi động lại; xóa preset user đi vào Thùng rác; preset system không xóa được.
  - Kiểm chứng: TC-INT-PRESET-004, TC-PERF-PRESET-001
- **AC-L01-11** (REQ-L01-18, 19)
  - Given ảnh 24MP đang mở trên Tier B, When hover 20 preset liên tiếp, Then frame preview đầu ≤ 150 ms p95, params/History/sidecar không đổi (hash), rời chuột trả ảnh cũ; thumbnail 256 px mỗi preset ≤ 150 ms, cache trúng khi quay lại; không ảnh ⇒ thumbnail mẫu.
  - Kiểm chứng: TC-PERF-PRESET-002, TC-INT-PRESET-005
- **AC-L01-12** (REQ-L01-20, 22)
  - Given preset kèm `.cube` 33³ (sha256 đúng) và preset khác sha256 sai, When cài, Then preset 1: LUT nhập 1 lần (cùng nội dung ⇒ cùng id `u_…`), `look.lut_id` được ghi lại, áp ra ảnh = áp LUT trực tiếp (ΔE00 ≤ 0,05); preset 2: asset bị từ chối, báo cáo; Given LUT bị xóa sau đó, When áp, Then phần LUT bỏ qua, toast 1 lần, phần khác áp đủ.
  - Kiểm chứng: TC-INT-PRESET-006, TC-GOLD-PRESET-002
- **AC-L01-13** (REQ-L01-21)
  - Given pack hợp lệ có chữ ký, pack không chữ ký, và 20 pack độc (zip bomb, `../evil`, symlink, sha256 sai, 3 000 mục), When cài, Then pack 1 "đã xác minh", pack 2 "không rõ nguồn" (vẫn cài sau xác nhận), pack độc bị từ chối không để lại tệp; gỡ pack giữ nguyên preset user; fuzz `pack_parse` 1 h sạch.
  - Kiểm chứng: TC-INT-PRESET-007, TC-UNIT-PRESET-027
- **AC-L01-14** (REQ-L01-23, 27)
  - Given locale vi/en, When `i18n:check` và lint, Then mọi preset system có 4 trường vi/en, tooltip ngắn ≤ 80 ký tự, key đúng regex DEC-007; preset user tên "Cưới mộc" hiển thị nguyên văn ở cả 2 locale; điều khiển browser bằng bàn phím và NVDA đọc tên + Amount.
  - Kiểm chứng: TC-E2E-PRESET-003, TC-UNIT-PRESET-028
- **AC-L01-15** (REQ-L01-24, 25)
  - Given preset 200 path, When kéo Amount 60 Hz 5 s trên Tier A/B/C, Then P(t) ≤ 0,5 ms, frame p95 ≤ 16/33/60 ms; cùng đầu vào trên Windows/Linux ⇒ canonical bytes giống hệt; snapshot JSON preset "Tone kem" ổn định.
  - Kiểm chứng: TC-PERF-PRESET-003, TC-UNIT-PRESET-002

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Tính P(t) (≤ 200 path) | ≤ 0,5 ms (CPU, Tier B) | criterion | TC-PERF-PRESET-003 |
| Kéo Amount → frame | p95 ≤ 16 / 33 / 60 ms (Tier A/B/C) | e2e (NFR-004) | TC-PERF-PRESET-003 |
| Hover preview → frame đầu | ≤ 150 ms p95 Tier B (24MP, ≤ L3) | e2e | TC-PERF-PRESET-002 |
| Thumbnail preset 256 px | ≤ 150 ms/preset Tier B | criterion + e2e | TC-PERF-PRESET-002 |
| Tìm kiếm 2 000 preset | ≤ 100 ms p95 | criterion | TC-PERF-PRESET-001 |
| Nạp thư viện 2 000 preset khi khởi động | ≤ 300 ms (luồng nền, không chặn UI) | criterion | TC-PERF-PRESET-001 |
| RAM thư viện | ≤ 20 MB cho 2 000 preset (không gồm thumbnail) | đo | TC-PERF-PRESET-001 |
| Chính xác ảnh (preset đủ chuỗi) | ΔE00 mean ≤ 0,15 · p95 ≤ 0,5 · SSIM ≥ 0,995 (04_GOLDEN "Preset trend") | golden | TC-GOLD-PRESET-001 |

## 6. UX, i18n, tooltip, hướng dẫn
- **Key có sẵn:** `preset.card.{amount, apply, skin_protect}`, `preset.import.xmp`, `common.menu.preset`, `common.toast.preset_applied`, `common.warning.preset_strong`, `common.error.preset_invalid`, `common.empty.presets.{title, body}`.
- **Key mới, tool-leaf (4 trường — `locale.schema.json` F05 chỉ cho module `preset` chứa tool-leaf):** `preset.card.groups`, `preset.card.favorite`, `preset.card.detached`, `preset.browser.search`, `preset.browser.sort`, `preset.browser.folder_new`, `preset.browser.source_filter`, `preset.save.name`, `preset.save.groups`, `preset.save.folder`, `preset.pack.install`, `preset.pack.uninstall`, `preset.group.{tone, color, look, detail, effects, wb, retouch, optics, crop_aspect}`.
- **Key mới, chuỗi đơn (module `common`):** `common.preset.{pack_verified, pack_unverified, pack_confirm_unverified, lut_embed_confirm}`, `common.preset.report.{skipped, clamped, migrated, readonly_newer}`, `common.preset.category.<cat>` (12 giá trị `Category`), `common.preset.tag.<tag>` (tag hệ thống do SPEC-L04 cấp), `common.history.{preset_apply, preset_amount}` (nhóm `common.history` chưa có trong `locales/*.json`). Lỗi pack dùng chung `E_PRESET_INVALID` ⇒ không thêm key lỗi.
- Tooltip mẫu `preset.card.detached.tooltip_short` = "Bạn đã chỉnh tay các thanh của preset; Mức độ không còn áp dụng." (≤ 80).
- Mặc định an toàn: Amount mặc định theo `amount_default` (UX: 80 %), cảnh báo > 130 %, nhóm WB/Retouch/Quang học/Tỉ lệ crop mặc định không chọn.
- **Sổ hướng dẫn:** `09-preset-va-ngu-canh#preset`, `#amount`, `#ap-mot-phan`, `#luu-preset`, `#goi-preset`.
- **A11y:** lưới preset là `listbox` có `aria-activedescendant`; Amount là slider chuẩn; nhãn "đã xác minh/không rõ nguồn" có chữ, không chỉ màu.

## 7. Dữ liệu & hợp đồng
- `contracts/preset.schema.json` — JSON Schema v1 (artefact sinh, CI so diff — DEC-012).
- `contracts/preset_types.rs` — `PresetFile`, `PresetGroup`, `PresetClass`, `WbOverlay`, `RetouchRecipe`, `PresetAssets`, `Provenance`, `ApplyPlan`, `ApplyReport`, `LoadReport`, `PackManifest`, hàm `resolve(plan, t)`; loại Amount dùng lại `literaw_core::params::AmountRule`.
- `contracts/amount-rules.md` — bảng lá → (lớp preset, nhóm, loại Amount), quy tắc rời rạc/kẹp, ánh xạ nhóm FR-123.
- `contracts/ipc-preset.md` — `preset_list`, `preset_get`, `preset_preview[_end]`, `preset_apply`, `preset_set_amount`, `preset_amount_state`, `preset_save`, `preset_delete/rename/favorite/move/reorder`, `preset_import_file`, `preset_import_pack`, `preset_uninstall_pack`, `preset_export{format:'json'|'pack'}`; URL `literaw://preset-thumb`; lỗi.
- Sidecar: không thêm section; dùng entry History `label_params` (P13). Loại Amount `lerp_mired`, `lerp_polar`, `discrete` đã merge (CHG-007, REQ-P02-42, T-P02-24).
- Vị trí mã: crate `literaw-preset` (01_REPO_STRUCTURE §1, 06_DATA_MODEL §Phạm vi); `literaw-app` chỉ giữ IPC và nối session.

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** P02 (schema, `ParamStore`, canonical/hash, `AmountRule`), P05 (`nodes::wb::{resolve, lerp_temp_mired}`), P06 (`lerp_points` — T-P06-09), P10 (`geom::fit_crop`), P07 (`lerp_wheel` — T-P07-12), P08 (`look.*`, thư viện LUT, `protect_weight`), P11 (`render_thumbnail`, level ≤ L3), P13 (History `old`, migration), F04 (IPC, Job), F05 (i18n).
- **Rủi ro:** (1) 06_DATA_MODEL §3 còn ghi công thức Amount "từ neutral", trái DEC-090 → sửa ở đợt sync, spec này thắng; (2) `color_stack` cũng giảm chỉnh HSL tay của người dùng trên da (chấp nhận — DEC-092), hiệu lực ảnh chờ T-P08-16; (3) pack độc (zip) → giới hạn + fuzz; (4) tái dựng A từ History thất bại khi entry gốc đã bị cắt (sidecar chỉ lưu 50 entry cuối — REQ-P13-20) → "đã tách"; (5) tên preset người dùng/pack không qua i18n — chấp nhận là nội dung người dùng (Q6); (6) gộp History 3 s (BR-004) rộng hơn cửa sổ 800 ms của REQ-P13-18 → CHG cộng thêm P02/P13 (T-L01-01) phải duyệt trước T-L01-05; (7) khóa công khai ký pack chưa có ⇒ tới khi chủ dự án cấp, mọi pack hiện "không rõ nguồn" (Q7).

## 9. Câu hỏi mở (phải rỗng trước Approved)
> Đóng ngày 2026-12-24 theo ủy quyền của chủ dự án — chi tiết `specs/changes/CHG-0051-approve-preset-engine/proposal.md`.

- [x] Q1 — Loại Amount `lerp_mired`, `lerp_polar`, `discrete` trong P02? → **Đã có** (CHG-007, DEC-092, T-P02-24 merge): dùng lại `literaw_core::params::AmountRule`, không định nghĩa kiểu riêng. "Không ngoại suy" là luật L01 cho `look.skin_protect` và `retouch_recipe`, không phải loại mới. Lớp/nhóm lá giữ trong bảng của `literaw-preset`, không thêm `x-literaw.preset/group` vào P02.
- [x] Q2 — `skin_protect` giảm chỉ LUT hay toàn chuỗi màu? → **Toàn chuỗi** khi nhóm `color` được áp (`look.skin_protect_scope = color_stack`, DEC-092, REQ-P08-30). Chấp nhận việc nó cũng giảm chỉnh HSL tay trên da.
- [x] Q3 — Gốc của Amount? → **A = trạng thái trước khi áp** (DEC-090, FR-119/BR-003). AC-P05-16 là trường hợp riêng A = trung tính. 06_DATA_MODEL §3 sửa ở đợt sync.
- [x] Q4 — Đơn vị WB "relative" của dữ liệu nghiên cứu? → Định dạng preset chỉ lưu **mired** (`temp_mired_delta`) và `tint_delta`; hệ số `−3·temp` là `[ƯỚC LƯỢNG]`, chỉ nằm trong công cụ chuyển đổi của L04 và hiệu chỉnh ở đó bằng golden G3/G4. Không chặn L01.
- [x] Q5 — Lưu tham số lớp R01–R03 dạng mẫu? → **Không ở v1**, chỉ `retouch_recipe` (đề xuất của spec); hoãn v1.x.
- [x] Q6 — Tên preset qua locale? → **Hệ thống qua key; user/pack là văn bản `{vi, en?}`** (nội dung người dùng, IMP-I18N-007).
- [x] Q7 — Khóa tin cậy của pack? → **Chỉ khóa của nhà phát hành**; người dùng thêm khóa và marketplace hoãn v2 (cần ADR). Khóa thật do chủ dự án cấp trước phát hành.
- [x] Q8 — Key lỗi preset? → `common.error.preset_invalid` (DEC-011, DEC-154); 05_API_CONTRACTS §2 đã sửa.
- [x] Q9 — Quy tắc chuyển curve 0–255? → **Xác nhận P06 §7** (Q-P06-06 đã chốt), áp trong công cụ chuyển đổi L04.
