---
id: SPEC-M01
title: "Mask engine: mô hình mask (thành phần + phép kết hợp), brush vector, linear, radial, range luminance/color, feather/refine/invert/density, lưu sidecar, áp điều chỉnh cục bộ N14"
status: Approved            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.2
owner: Imaging Lead (A/R) · Tech Lead (C — graph/cache/IPC) · Frontend/UX (C — công cụ vẽ, overlay) · QA (C — golden/perf)
refs:
  fr: [FR-061, FR-062, FR-063, FR-064, FR-068, FR-069, FR-070, FR-071, FR-072]
  us: [US-048, US-049, US-050, US-054]
  nfr: [NFR-004, NFR-005, NFR-016, NFR-018, NFR-034, NFR-038, NFR-039, NFR-051, NFR-056, NFR-066]
  adr: [ADR-005, ADR-007]
  dec: [DEC-007, DEC-010, DEC-011, DEC-012, DEC-013, DEC-015, DEC-023, DEC-030, DEC-033, DEC-040, DEC-045, DEC-058, DEC-061, DEC-062, DEC-067, DEC-068, DEC-072, DEC-100, DEC-151]
  imp: [IMP-MSK-001, IMP-MSK-002, IMP-MSK-003, IMP-MSK-004, IMP-MSK-005, IMP-MSK-007]
  risk: [RISK-008, RISK-018]
  depends: [SPEC-P02, SPEC-P05, SPEC-P10, SPEC-P11, SPEC-P13, SPEC-F04, SPEC-F05]
  consumers: [SPEC-M04, SPEC-M05, SPEC-M06, SPEC-R01, SPEC-R02, SPEC-R03, SPEC-R04, SPEC-U04, SPEC-L01]
---
# SPEC-M01 — Mask engine & điều chỉnh cục bộ

> Thuật ngữ: Concept Clarity §2 (**Mask** = bản đồ trọng số α ∈ [0,1], không phải gamma). Hiến chương 2 (không phá hủy), 3 (ngân sách), 4.1–4.2 (float, CPU tham chiếu), 5–6 (i18n/tooltip), 10 (test trước), 11 (bàn phím). Kiến trúc: `04-architecture/02_IMAGE_PIPELINE.md` N14 (đọc kèm REQ của spec này — thay mô tả "atlas R8 1/2 res"), `06_DATA_MODEL_FORMATS.md` §1 (ví dụ `masks[]`). P02 sở hữu node N14, phong bì `mask_envelope` (`contracts/params.schema.json`, `additionalProperties: true`); M01 **không sửa** phong bì (P02 Approved) mà định nghĩa schema chi tiết là phép **tinh chỉnh** tương thích của nó (Q1). P10 sở hữu `GeomMap` (REQ-P10-15). P13 sở hữu ghi sidecar/History. M04/M05 sở hữu mask AI (`MaskSet`); spec này chỉ **tham chiếu và kết hợp** chúng.

## 1. Bối cảnh & mục tiêu
Chỉnh cục bộ là công cụ hằng ngày của cả 5 persona: làm tối trời bằng gradient (US-049), làm sáng mặt bằng radial, chấm cọ vùng nhỏ có bám biên (US-048), chọn vùng theo độ sáng/màu (US-050), và — từ M04/M05 — mask AI (da, chủ thể, trời) được tinh bằng cọ Thêm/Trừ. Spec này chốt **một** mô hình mask dùng chung cho N14 (chỉnh cục bộ), R01–R04 (retouch dùng mask người dùng), M06 (vùng tô xóa vật thể): biểu diễn số học, không gian toạ độ, dữ liệu nét cọ dạng **vector** (độc lập độ phân giải), phép kết hợp có tính chất đại số kiểm được bằng property test, feather định nghĩa theo đơn vị chuẩn hóa để preview ≡ export, cách lưu gọn trong sidecar (P13), và cách N14 áp điều chỉnh theo α.

Người hưởng lợi: photographer (chỉnh vùng nhanh, mượt 60 FPS), retoucher (mask chính xác, hoàn tác từng nét), QA (bất biến đo được), các spec R/M (một hợp đồng mask duy nhất).

## 2. Phạm vi
- **Trong phạm vi:**
  - Mô hình `Mask` = thành phần gốc + tối đa 15 thành phần tinh (`components[]`) với phép `add | subtract | intersect`; ≤ 32 mask/ảnh (REQ-P02-07).
  - Thành phần: `brush` (nét vector, flow/density/feather/pressure/erase, Auto Mask bám biên; tùy chọn raster đã gộp `raster`), `linear`, `radial`, `luminance` (range), `color` (range, ≤ 5 mẫu), `ai` (tham chiếu plane M04/M05).
  - Chuỗi xử lý mask: kết hợp → refine (contrast, smooth) → feather → invert → density.
  - Không gian toạ độ, độ chính xác (f32 khi tính; R16 cho raster cọ), cache raster theo level/tile, tất định CPU↔GPU.
  - N14: áp ≤ 32 mask tuần tự với bộ điều chỉnh cục bộ FR-072 (tái dùng kernel P05/P07/P09).
  - IPC `mask_*` (tạo/sửa/xóa/nhân bản/sắp xếp/đổi tên, nét cọ streaming), History (1 entry/nét), lưu sidecar + mã hóa nét gọn + ngân sách kích thước.
  - Overlay mask: dữ liệu α R8, chế độ (đỏ / trắng-đen / màu trên trắng-đen), nút và phím `O` (DEC-100); U04 ghép lên khung hiển thị. Luminosity zones (FR-071, Could).
  - UI bảng Mask (danh sách, công cụ, Thêm/Trừ/Giao, handle gradient, con trỏ cọ) + i18n/tooltip/guide.
- **Ngoài phạm vi (Out of scope):**
  - Suy luận AI tạo mask (M04 face/person parts, M05 subject/sky/person) — M01 chỉ tham chiếu `MaskSet` qua `mask_at`.
  - Thuật toán retouch dùng mask (R01–R04), vùng xóa/heal (M06 dùng lại mô hình nét cọ của spec này).
  - So sánh trước/sau, zoom 100 %, ghép overlay mask lên canvas (U04, DEC-100); thanh công cụ chung, phím tắt toàn cục (U01/U09).
  - Mask theo depth (L05, v1.1), mask đồng bộ hàng loạt (U08), mask chuyển động/video.
  - Liquify/brush D&B (R0x) — dùng engine cọ của spec này nhưng tham số và node thuộc R0x.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-M01-01 | Ubiquitous | Hệ thống SHALL biểu diễn mỗi mask là `Mask{id, name?, name_key?, type, <tham số thành phần gốc>, components[≤15], refine{contrast, smooth}, feather, invert, opacity, enabled, adjust}` theo `contracts/mask.schema.json`; `type` (thành phần gốc và thành phần tinh) ∈ {brush, linear, radial, luminance, color, ai} — đúng enum phong bì `mask_envelope` của P02 (không thêm `type` mới); mọi mask hợp lệ theo M01 SHALL hợp lệ theo `mask_envelope`; trường lạ của bản app mới hơn SHALL được giữ nguyên khi ghi lại (REQ-P13-04); mỗi phần tử `components[]` = `{cid, op: add\|subtract\|intersect, kind, invert, opacity, <tham số>}`; tối đa 32 mask/ảnh. | FR-068, REQ-P02-07, IMP-MSK-001 |
| REQ-M01-02 | Ubiquitous | Toạ độ của mọi thành phần SHALL ở **khung O** của `GeomMap` (đã xoay theo orientation, đã khử méo ống kính, trước phối cảnh/crop), chuẩn hóa `u = (x/W_O, y/H_O) ∈ [0,1]²`; khoảng cách và bán kính SHALL tính trong đơn vị đẳng hướng `ℓ = px_O / max(W_O, H_O)`; node chạy trên lưới khác (N14, N04R của M06) SHALL đánh giá mask tại `u = GeomMap(S→O)(p)`. | REQ-P10-15, 06_DATA_MODEL §1.2 |
| REQ-M01-03 | Ubiquitous | α SHALL được tính bằng f32 trong [0,1] (không NaN/Inf); raster nét cọ SHALL lưu R16Unorm (sai số lượng tử ≤ 1/65535); plane AI SHALL dùng R8 của `MaskSet` (M04); α cuối mỗi mask truyền cho N14 SHALL ≥ 8-bit hiệu dụng và không gây banding nhìn thấy trên gradient (NFR-038). | FR-062, NFR-038 |
| REQ-M01-04 | Ubiquitous | Thành phần `linear{p0, p1}` SHALL cho `t = clamp(((u−p0)·d)/|d|², 0, 1)` với `d = p1 − p0` tính trong đơn vị ℓ, và `α = 1 − smoothstep(0,1,t)`; `p0` = hiệu lực đầy đủ, `p1` = hết hiệu lực; khoảng chuyển tiếp chính là feather riêng của gradient. | FR-062, US-049 |
| REQ-M01-05 | Ubiquitous | Thành phần `radial{c, rx, ry, angle, feather}` SHALL cho khoảng cách elip chuẩn hóa `d = ‖R(−angle)(u−c) ⊘ (rx, ry)‖` (đơn vị ℓ) và `α = 1 − smoothstep(1 − f, 1, d)` với `f = max(feather, w_aa/min(rx,ry))`, `w_aa` = 1 pixel ở level đang render; mặc định hiệu lực **bên trong** elip (invert đổi sang bên ngoài). | FR-063 |
| REQ-M01-06 | Ubiquitous | Thành phần `luminance{lo, hi, smooth}` SHALL tính trên ảnh **đầu vào N14** (sau mọi chỉnh toàn cục, trước chỉnh cục bộ): `L = clamp(Oklab_L(rgb_linear_Rec2020), 0, 1)`, `α = smoothstep(lo − s, lo, L) · (1 − smoothstep(hi, hi + s, L))` với `s = 0,5·smooth`; tham số ∈ [0,1], `lo ≤ hi`. | FR-064, US-050 |
| REQ-M01-07 | Ubiquitous | Thành phần `color{samples[1..5]{L,a,b}, range, smooth}` SHALL tính `d_i = √(Δa² + Δb² + (0,25·ΔL)²)` trong Oklab so với mẫu i (lấy bằng eyedropper, trung bình 5×5 px ở level hiện hành) và `α = max_i(1 − smoothstep(r, r + s, d_i))` với `r = 0,30·range`, `s = 0,15·smooth + 0,005`; độ sáng có trọng số thấp để "chỉ đổi màu, không theo độ sáng". | FR-064 |
| REQ-M01-08 | Event | WHEN một nét cọ được vẽ, hệ thống SHALL chuyển polyline `pts[]{u, pressure}` thành chuỗi dab cách đều theo cung với bước `max(0,1·r_eff, 0,5 px L0)`; mỗi dab có trọng số `w(ρ) = 1` khi `ρ ≤ 1 − f`, `w = ½(1 + cos(π(ρ − 1 + f)/f))` khi `1 − f < ρ ≤ 1`, `0` khi `ρ > 1` (ρ = khoảng cách/`r_eff`); `r_eff = r·(pressure_size ? lerp(0,2,1,p) : 1)`; trong một nét `S ← S + flow·p_flow·w·(1 − S)`, rồi `s = min(S, density)`; nét `add` gộp `A ← A + s(1 − A)`, nét `erase` gộp `A ← A(1 − s)`, theo đúng thứ tự nét. | FR-061, US-048, IMP-MSK-002 |
| REQ-M01-09 | Optional | WHERE `auto_mask` của nét bật, hệ thống SHALL nhân trọng số dab với `g = exp(−‖c(p) − c_ref‖²/(2σ_c²))` (Oklab, σ_c = 0,04) và chặn lan qua biên mạnh bằng hệ số biên `e = 1 − smoothstep(0,08, 0,20, |∇L_guide|·r_eff_px)`; `c(p)` và `c_ref` (lấy tại tâm dab) SHALL lấy từ **ảnh guide trung tính** (biến đổi trung tính của A01, như M04 A04) để mask không đổi khi kéo slider develop. | FR-061 |
| REQ-M01-10 | Ubiquitous | Phép kết hợp thành phần SHALL theo đại số xác suất: `add(a,b) = a + b − ab`, `subtract(a,b) = a(1 − b)`, `intersect(a,b) = ab`; mỗi thành phần được `invert` (b → 1 − b) và nhân `opacity` trước khi kết hợp; áp tuần tự trái→phải bắt đầu từ thành phần gốc; kết quả SHALL ∈ [0,1], `add`/`intersect` giao hoán và kết hợp, `subtract(a,b) = intersect(a, 1 − b)`. | FR-068, US-050 |
| REQ-M01-11 | Ubiquitous | α của mask SHALL được tính theo thứ tự cố định: kết hợp thành phần → `refine.contrast` (`α' = clamp(0,5 + (α − 0,5)·(1 + 3c), 0, 1)`, c ∈ [0,1]) → `refine.smooth` (làm mượt có giữ biên bằng ảnh guide trung tính, sau trait `EdgeAwareSmoother`; hiện thực mặc định 1.0 = **joint bilateral** — Q6, không dùng guided filter) → `feather` → `invert` → nhân `opacity/100`. | FR-069 |
| REQ-M01-12 | Ubiquitous | `feather` ∈ [0,100] SHALL là Gauss σ = `0,02·(feather/100)²` (đơn vị ℓ); khi σ ở L0 ≥ 4 px, hệ thống SHALL tính feather ở level k nhỏ nhất của pyramid mask sao cho σ_k ≥ 4 px (toàn ảnh, một lần cho mỗi bộ tham số mask) rồi nội suy bicubic; ngược lại tính trực tiếp ở level render với halo ⌈3σ⌉; kết quả giữa preview (mọi level) và export SHALL khớp |Δα| p99 ≤ 2/255. | FR-069, REQ-P11-15 |
| REQ-M01-13 | State | WHILE một thành phần `ai` tham chiếu plane chưa sẵn sàng (đang tính, cache trống, model vắng), hệ thống SHALL coi plane đó α = 0, gắn cờ `pending`/`unavailable` cho mask (UI hiển thị trạng thái), không chặn khung hình, và SHALL cập nhật render khi tín hiệu mask AI sẵn sàng tới (`job://done` với `kind = "ai.mask"` — DEC-068, DEC-030); thành phần `ai` SHALL lấy mask qua `mask_at(class, face?, level, roi)` của M04/M05 (A04). | REQ-M04-07, FR-065, FR-067, DEC-068 |
| REQ-M01-14 | Ubiquitous | N14 SHALL áp các mask đang bật **tuần tự theo thứ tự danh sách**: `I ← I + α_i·(F_i(I) − I)` với `F_i` = bộ điều chỉnh cục bộ của mask i (exposure ±4 EV, contrast, highlights, shadows, whites, blacks, temp, tint, saturation, texture, clarity, dehaze ±100, sharpness 0..100, noise 0..100, color tint {h, s}) tái dùng hàm thuần CPU/WGSL của P05/P07/P09 (dehaze cục bộ dùng thống kê airlight toàn cục đã tính 1 lần ở 1/8 độ phân giải — DEC-045, không thêm pass toàn cục); `adjust` trung tính SHALL là đồng nhất (|Δ| ≤ 1e-6) và mask có α ≡ 0 SHALL không đổi ảnh. Ở chất lượng `interactive` (REQ-P02, T-P02-13) chỉ **4 mask đầu** có điều chỉnh "nặng" (texture/clarity/dehaze/sharpness/noise ≠ 0) được áp đủ; mask nặng còn lại chỉ áp phần nhẹ và được áp đủ ở khung `settled`/export (Q9; con số 4 đo lại ở T-M01-15). | FR-072, US-048, IMP-MSK-005 |
| REQ-M01-15 | Event | WHEN một command `mask_*` hợp lệ được gọi, hệ thống SHALL cập nhật tài liệu nguyên tử, tăng `paramsVersion`, ghi **một** entry History (một nét cọ = một entry; kéo handle gradient/radial gộp theo `coalesce_key = mask:<id>:geom` trong 800 ms), và phát `dev://preview-frame` cho vùng bẩn. | FR-068, REQ-P13-17, REQ-P13-18, DEC-013 |
| REQ-M01-16 | Unwanted | IF command `mask_*` có tham số sai kiểu/ngoài khoảng/NaN, mask hoặc thành phần không tồn tại, hoặc vượt giới hạn (32 mask, 15 thành phần, 4 096 điểm/nét, 2 000 nét/thành phần, payload nét REQ-M01-18) THEN hệ thống SHALL từ chối toàn bộ thao tác, không đổi `paramsVersion`, trả `E_INVALID_ARG{path, reason, max?}` hoặc `E_NOT_FOUND`. | REQ-P02-07, Constitution 12.1 |
| REQ-M01-17 | Ubiquitous | `masks[]` SHALL được lưu ở gốc tài liệu sidecar (REQ-P13-03), sparse theo default; điểm nét SHALL mã hóa `pts:"lrs1:<base64url>"` theo `contracts/stroke-encoding.md` (u16 toạ độ khung O, delta + zigzag varint, pressure u8); đọc→ghi→đọc SHALL bất biến (round-trip) và sai số toạ độ ≤ 1/65535. | REQ-P13-03, NFR-066, ADR-007 |
| REQ-M01-18 | Unwanted | IF tổng payload nét đã mã hóa của một ảnh vượt 1,5 MiB THEN UI SHALL cảnh báo và đề xuất "Gộp nét"; IF vượt 2 MiB THEN nét mới SHALL bị từ chối (`E_INVALID_ARG{reason:'stroke_budget'}`) cho tới khi người dùng gộp: thao tác **Gộp nét** SHALL nướng các nét của một thành phần `brush` vào trường `raster` của chính thành phần đó (R8, cạnh dài ≤ 2 048, nén zstd, base64url) và xóa `strokes` — `type` vẫn là `brush`; nét vẽ sau gộp tích lũy lên α khởi đầu `A₀ = raster`; là 1 entry History hoàn tác được. | REQ-P13-26 (8 MB), NFR-066, DEC-062 |
| REQ-M01-19 | Ubiquitous | Raster của thành phần `brush`/`ai` (sau feather) SHALL được cache theo khóa `blake3(mask_geom_hash ‖ level ‖ tile ‖ guide_ctx)` trong `NodeCache` (nhóm ưu tiên evict "mask atlas (A04/N14)" — REQ-P02-13); đổi tham số develop toàn cục SHALL không rasterize lại nét/AI (chỉ đánh giá lại thành phần `luminance`/`color` trên shader); thêm nét SHALL chỉ cập nhật vùng bẩn (dirty rect của các dab mới). | REQ-P02-12, REQ-P02-13, NFR-004 |
| REQ-M01-20 | Ubiquitous | Mọi thành phần và chuỗi xử lý mask SHALL có hiện thực CPU f32 tham chiếu; GPU (WGSL) SHALL khớp CPU |Δα| ≤ 1/1024 tại mọi pixel; cùng tham số, render mask SHALL bit-identical giữa các lần chạy trên cùng adapter, và export tile 512²/1024² SHALL khớp toàn khung theo DEC-045 (ΔE00 max ≤ 0,1 khi N14 không có điều chỉnh `global`). | Constitution 4.2, NFR-034, REQ-P11-17, DEC-045 |
| REQ-M01-21 | Event | WHEN người dùng bật overlay (phím O, hoặc giữ phím khi kéo tham số mask), hệ thống SHALL cung cấp α R8 của mask đang chọn qua `literaw://mask/{sessionId}/{maskId}?v=` và chế độ `red` (màu phủ đỏ, độ phủ 50 % × α), `bw` (α dưới dạng xám) hoặc `color_on_bw` để U04 ghép lên canvas (DEC-100); overlay SHALL phản ánh đúng α (sai khác ≤ 1/255 sau lượng tử 8-bit) và không đổi ảnh export. | FR-070, US-048, DEC-100 |
| REQ-M01-22 | Optional | WHERE người dùng bật Luminosity zones, hệ thống SHALL chia L (REQ-M01-06) thành 10 vùng đều và hiển thị bản đồ zones; chọn preset `Lights 1–4`/`Darks 1–4` SHALL tạo thành phần `luminance` với `[lo, hi]` tương ứng bảng `contracts/mask.schema.json#zones` và `smooth = 0,2`. | FR-071, US-054 |
| REQ-M01-23 | Ubiquitous | Mọi control M01 SHALL có `ToolKey` 4 trường (DEC-007) dưới `edit.mask.*`, tooltip ngắn ≤ 80 ký tự (DEC-010), thao tác đầy đủ bằng bàn phím (chọn mask, đổi công cụ K/M/Shift+M, Thêm/Trừ/Giao, di chuyển handle bằng phím mũi tên 1 px/10 px), và nhãn trình đọc màn hình cho handle. | Constitution 5, 6, 11, NFR-051, NFR-056 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-M01-01** (REQ-M01-01, REQ-M01-16)
  - Given sidecar có 32 mask, When `mask_create`, Then `E_INVALID_ARG{max:32}` và `paramsVersion` không đổi; Given mask có 15 thành phần, When thêm thành phần thứ 16, Then `E_INVALID_ARG{max:15}`; Given patch có `radial.rx = NaN`, Then từ chối nguyên tử.
  - Kiểm chứng: TC-UNIT-MASK-001, TC-INT-MASK-001
- **AC-M01-02** (REQ-M01-02)
  - Given ảnh có orientation 6 và profile méo ống kính, When đặt radial tại tâm khung O và render ở N14 (khung S), Then tâm α cực đại nằm cách vị trí kỳ vọng (`GeomMap` O→S) ≤ 0,5 px L0; elip `rx = ry` cho đường đồng mức tròn trong khung O (lệch trục ≤ 0,5 %).
  - Kiểm chứng: TC-UNIT-MASK-002, TC-GOLD-MASK-001
- **AC-M01-03** (REQ-M01-03, REQ-M01-04, REQ-M01-05)
  - Given linear p0→p1 và radial có feather 0..1, When đánh giá CPU, Then α khớp công thức tham chiếu ≤ 1e-6, đơn điệu theo t/d, α(p0) = 1, α(p1) = 0; gradient 4 000 px áp exposure −2 EV, Then không có bậc thang > 1 mức 10-bit trên ảnh export 16-bit.
  - Kiểm chứng: TC-UNIT-MASK-003, TC-GOLD-MASK-002
- **AC-M01-04** (REQ-M01-06, REQ-M01-22)
  - Given thang xám 0..1 (256 bậc Oklab L), When `luminance{lo:0,4, hi:0,6, smooth:0,2}`, Then α = 1 trong [0,4; 0,6], = 0 ngoài [0,3; 0,7], đơn điệu ở hai sườn; zones `Lights 2` tạo đúng `[lo,hi]` theo bảng.
  - Kiểm chứng: TC-UNIT-MASK-004
- **AC-M01-05** (REQ-M01-07)
  - Given ảnh tổng hợp có patch xanh lá ở 5 mức sáng (L 0,3..0,8) và patch cam cùng L, When `color` lấy mẫu patch xanh L 0,5, `range 0,5`, Then α ≥ 0,95 trên cả 5 patch xanh và ≤ 0,05 trên patch cam (chọn theo màu, không theo sáng).
  - Kiểm chứng: TC-UNIT-MASK-005, TC-GOLD-MASK-003
- **AC-M01-06** (REQ-M01-08, REQ-M01-17)
  - Given nét thẳng 1 000 px L0, `r = 20 px`, `feather 0,5`, `flow 0,3`, `density 0,8`, When rasterize ở L0 và L2, Then α tâm nét = min(1 − (1 − 0,3)^n_eff, 0,8) ± 1/1024 (n_eff theo bước dab), profile ngang khớp công thức; L2 so với L0 thu nhỏ |Δα| p99 ≤ 2/255; nét `erase` sau nét `add` cho α = A(1 − s); serialize→deserialize cho raster bit-identical.
  - Kiểm chứng: TC-UNIT-MASK-006, TC-UNIT-MASK-007
- **AC-M01-07** (REQ-M01-09)
  - Given ảnh tổng hợp nửa trái đỏ, nửa phải xanh (biên cứng), When vẽ nét `auto_mask` có tâm cách biên 0,3·r phía đỏ, Then α phía xanh ≤ 0,05 (Auto Mask không tràn qua biên rõ); When đổi exposure/WB toàn cục, Then raster nét không đổi (cache hit).
  - Kiểm chứng: TC-UNIT-MASK-008, TC-INT-MASK-002
- **AC-M01-08** (REQ-M01-10)
  - Given proptest 10 000 bộ (a, b, c) ∈ [0,1]³, When kết hợp, Then kết quả ∈ [0,1]; add/intersect giao hoán, kết hợp (≤ 1e-6); `subtract(a,b) = intersect(a, 1−b)`; `add(a,0) = a`, `intersect(a,1) = a`; Given Intersect(Radial, Luminance) trên ảnh tham chiếu, Then α khớp tích tham chiếu ≤ 1e-6 (CPU) / ≤ 1/1024 (GPU).
  - Kiểm chứng: TC-UNIT-MASK-009, TC-GOLD-MASK-004
- **AC-M01-09** (REQ-M01-11, REQ-M01-12)
  - Given mask cạnh cứng, When feather 0/25/50/100, Then độ rộng chuyển tiếp 10–90 % = 2,563·σ ± 5 % (σ theo REQ-M01-12) và đơn điệu theo feather; invert là `1 − α` tức thì (≤ 1 khung); preview L1/L2/L3 so với export L0 |Δα| p99 ≤ 2/255; `contrast = 1` làm dải 10–90 % hẹp lại ≥ 3×.
  - Kiểm chứng: TC-UNIT-MASK-010, TC-GOLD-MASK-005
- **AC-M01-10** (REQ-M01-13)
  - Given mask có thành phần `ai{task:'sky'}` khi model chưa tải, When render, Then khung hình vẫn ra đúng hạn, mask có cờ `unavailable`, ảnh ≡ không có mask đó; When `job://done{kind:"ai.mask"}` tới (DEC-068), Then khung kế tiếp áp mask và cờ biến mất.
  - Kiểm chứng: TC-INT-MASK-003
- **AC-M01-11** (REQ-M01-14)
  - Given G1/G2 golden (≥ 10 ảnh) với 3 mask (linear exposure −0,7; radial exposure +0,4 & clarity +20; brush saturation −30), When render CPU tham chiếu và GPU, Then hồi quy golden ΔE00 mean ≤ 0,10, p99 ≤ 0,30, SSIM ≥ 0,997 (04_GOLDEN, "Mask local adjust"); ΔE00 trung bình trong vùng mask so với tham chiếu ≤ 0,3 (TC-INT-PIPE-007); `adjust` trung tính → ảnh bit-identical với không mask.
  - Kiểm chứng: TC-GOLD-MASK-006, TC-INT-PIPE-007, TC-UNIT-MASK-011
- **AC-M01-12** (REQ-M01-15)
  - Given 3 nét cọ liên tiếp, When `dev_undo` 2 lần, Then còn đúng nét 1 (một nét = một entry); Given kéo handle radial liên tục 2 s, Then History thêm 1 entry (coalesce); mọi entry có `label_key = common.history.mask_edit` hoặc `mask_add`.
  - Kiểm chứng: TC-INT-MASK-004
- **AC-M01-13** (REQ-M01-17, REQ-M01-18)
  - Given 200 nét × 150 điểm, When lưu sidecar, Then payload nét ≤ 100 KiB (≈ 3 byte/điểm), đọc lại bit-identical; Given payload 1,6 MiB, Then cảnh báo hiển thị; Given 2,1 MiB, Then nét mới bị từ chối `stroke_budget`; When "Gộp nét", Then thành phần `brush` có `raster` và `strokes` rỗng, IoU (α ≥ 0,5) với bản vector ≥ 0,99 ở L2, undo khôi phục vector.
  - Kiểm chứng: TC-UNIT-MASK-012, TC-INT-MASK-005
- **AC-M01-14** (REQ-M01-19)
  - Given ảnh có 8 mask (2 brush, 2 AI), When kéo exposure toàn cục 50 lần, Then span rasterize brush/AI = 0 (cache hit), chỉ shader N14 chạy; When thêm 1 dab, Then vùng rasterize lại ≤ bbox dab + halo.
  - Kiểm chứng: TC-INT-MASK-006
- **AC-M01-15** (REQ-M01-20)
  - Given 200 cấu hình mask ngẫu nhiên (proptest, seed cố định), When so GPU (dGPU, iGPU, WARP/llvmpipe) với CPU, Then |Δα| ≤ 1/1024 mọi pixel; Given export 61MP tile 512² vs 1024² vs toàn khung, Then ΔE00 max ≤ 0,1 và bit-identical giữa 2 lần chạy.
  - Kiểm chứng: TC-INT-MASK-007, TC-GOLD-MASK-007
- **AC-M01-16** (REQ-M01-21)
  - Given mask đã biết α, When bật overlay `bw`, Then giá trị xám của dữ liệu overlay = round(255·α) ± 1; `red` có độ phủ 0,5·α; ảnh export trước/sau khi bật overlay giống nhau byte-identical.
  - Kiểm chứng: TC-INT-MASK-008, TC-E2E-MASK-001
- **AC-M01-17** (REQ-M01-23, REQ-M01-08)
  - Given chế độ Chuyên sâu tiếng Việt và tiếng Anh, When chỉ dùng bàn phím tạo radial, di chuyển tâm 10 px, Thêm brush, đổi tên mask, Then hoàn thành không cần chuột; mọi control có tooltip vi/en; Given vẽ nét liên tục 3 s trên ảnh 24MP Tier B, Then FPS hiển thị ≥ 55 (p95 thời gian khung ≤ 18 ms).
  - Kiểm chứng: TC-E2E-MASK-002, TC-PERF-MASK-001

## 5. Ngân sách phi chức năng
Đề xuất — đo trên máy tham chiếu NFR-025; chốt sau T-M01-15. "Preview" = fit-screen (L2 điển hình), 24MP.
| Chỉ số | Tier A | Tier B | Tier C (iGPU) | CPU ref | TC |
|---|---|---|---|---|---|
| Nét cọ: thêm dab của 1 khung (≤ 64 dab) + cập nhật raster + N14 | ≤ 4 ms | ≤ 8 ms (IMP-MSK-002 ≤ 3 ms phần raster) | ≤ 16 ms | — | TC-PERF-MASK-001 |
| Kéo handle linear/radial → khung (8 mask) | ≤ 16 ms | ≤ 33 ms (NFR-004) | ≤ 60 ms | ≤ 250 ms | TC-PERF-MASK-002 |
| N14 với 8 mask đơn giản @L2 (không clarity/dehaze) | ≤ 3 ms | ≤ 8 ms (IMP-MSK-005) | ≤ 20 ms | ≤ 300 ms | TC-PERF-MASK-003 |
| N14 với 8 mask có clarity/dehaze cục bộ @L2 | ≤ 8 ms | ≤ 20 ms | ≤ 45 ms | ≤ 900 ms | TC-PERF-MASK-003 |
| Feather σ lớn (pass toàn ảnh ở level k) | ≤ 4 ms | ≤ 10 ms | ≤ 25 ms | ≤ 120 ms | TC-PERF-MASK-004 |
| Export: chi phí N14 thêm mỗi tile 1024² (8 mask) | ≤ 3 ms | ≤ 8 ms | ≤ 20 ms | ≤ 250 ms | TC-PERF-MASK-005 |
| Gộp nét (2 000 nét → raster 2 048) | | ≤ 300 ms | | ≤ 1,5 s | TC-PERF-MASK-006 |
- **Bộ nhớ:** cache raster mask thuộc nhóm ưu tiên "mask atlas (A04/N14)" của `NodeCache` (REQ-P02-13), không cộng thêm ngân sách; mỗi mask brush ở L2 24MP (1500×1000 R16) ≈ 3 MB; pass feather ≤ 4 MB/mask; tổng mask ≤ 128 MB VRAM ở 32 mask (evict theo level lớn trước). RAM sidecar: payload nét ≤ 2 MiB (REQ-M01-18).
- **Chính xác:** CPU vs công thức ≤ 1e-6; GPU vs CPU ≤ 1/1024; preview vs export α p99 ≤ 2/255; golden mask local adjust ΔE00 mean ≤ 0,10 / p99 ≤ 0,30 / SSIM ≥ 0,997 (TC-GOLD-MASK-006); tile vs toàn khung theo DEC-045.
- **Tất định:** CPU bit-identical; cùng adapter bit-identical; khác GPU ±1 LSB 8-bit trên ảnh export (NFR-034 — mask không AI thuộc phạm vi NFR-034; mask AI theo DEC-033).

## 6. UX, i18n, tooltip, hướng dẫn
- **Key hiện có (DEC-007):** `edit.mask.{brush, linear, radial, range_luma, range_color, invert, feather, density, add_subtract, luminosity_zones, subject, sky, background, person_skin, person_hair}`.
- **Key mới:** `edit.mask.{brush_size, brush_flow, brush_feather, brush_density, brush_erase, brush_auto_mask, brush_pressure, intersect, refine_contrast, refine_smooth, overlay_mode, rename, duplicate, delete, merge_strokes}` (tool-leaf 4 trường) và nhóm điều chỉnh cục bộ `edit.mask_adjust.{exposure, contrast, highlights, shadows, whites, blacks, temp, tint, saturation, texture, clarity, dehaze, sharpness, noise, color}` — mỗi key đủ `{label, tooltip_short, tooltip_long, guide_anchor}` (module `edit` chỉ cho phép `<module>.<tool>.<leaf>` — `tools/i18n-check`, DEC-007); chuỗi trạng thái thường (không tooltip) `common.mask.{stroke_budget_warn, ai_pending, ai_unavailable}`; History: `common.history.{mask_add, mask_edit, mask_delete}` (danh sách đề xuất của P13 §6; M01 thêm vào locale ở T-M01-14).
- **Tooltip mẫu:** `edit.mask.brush_auto_mask.tooltip_short` = "Cọ chỉ tô trong vùng cùng màu, dừng ở mép rõ." (≤ 80). `tooltip_long`: khi nào dùng (tô mặt, bầu trời quanh cây), giá trị (bật khi gần mép), lưu ý (vùng chuyển màu mềm có thể bị bỏ sót — tắt và tô lại).
- **Sổ hướng dẫn:** `05-mask-chinh-cuc-bo#cac-loai-mask` (mỗi thành phần + ví dụ), `#cong-thuc-mask` (Thêm/Trừ/Giao với hình minh họa đại số), `#mask-ai`, mục mới `#gop-net` (vì sao file lớn, gộp nét), `11-phim-tat` (K, M, Shift+M, O, Ctrl+I, Alt khi vẽ = xóa).
- **Phím tắt (01_UX §IA):** K brush, M linear, Shift+M radial, O overlay, Ctrl+I invert, giữ Alt khi vẽ = erase; `[`/`]` đổi kích thước cọ; Shift+`[`/`]` đổi feather. M01 đăng ký vào `ShortcutRegistry` (U01) phạm vi `edit` (và `retouch` cho `O`); đã đối chiếu `shortcuts.default.json` U01: không trùng (`KeyC` chỉ ở phạm vi `library`/`retouch` — Q12).
- **Rào chắn thẩm mỹ:** không áp dụng trực tiếp (M01 không đổi pixel nếu `adjust` trung tính); dải điều chỉnh cục bộ giống P05 (không mở rộng biên độ).
- **A11y:** handle có `aria-label` + giá trị (vị trí %, bán kính %); overlay có chế độ `bw` không dựa vào màu; danh sách mask điều hướng bằng phím; con trỏ cọ hiển thị hai vòng (r và r·(1−f)) tương phản ≥ 3:1 trên mọi nền (viền kép đen/trắng).

## 7. Dữ liệu & hợp đồng
- `contracts/mask.schema.json` — JSON Schema 2020-12 của `Mask`/thành phần/`adjust`/zones; là phép tinh chỉnh tương thích của `mask_envelope` (P02 — không sửa), sinh từ Rust bằng `gen-contracts` vào chính tệp này; `literaw-core::params::mask::validate` áp ở command `mask_*` và khi nạp sidecar.
- `contracts/mask_types.rs` — kiểu Rust (serde/schemars) + trait `MaskEval`, `StrokeRasterizer`, `EdgeAwareSmoother`, `MaskSource` (cầu nối `mask_at` M04/M05); struct WGSL (bytemuck) `MaskGpuParams`, `DabGpu`.
- `contracts/stroke-encoding.md` — mã hóa `lrs1` (u16 + delta zigzag varint + pressure), giới hạn, ví dụ, fuzz.
- `contracts/ipc-mask.md` — command `mask_*`, nét streaming, overlay, lỗi, event (`dev://mask-state` mới — đăng ký vào `events.md` F04 qua CHG cộng thêm ở T-M01-10); ánh xạ History.

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** P02 (N14, cache, phong bì mask — giữ nguyên `mask_envelope`, Q1), P10 (`GeomMap` S↔O), P11 (pyramid, tile, `GlobalPasses` cho feather toàn ảnh), P05/P07/P09 (kernel điều chỉnh), P13 (sidecar, History), F04 (IPC/event), F05 (i18n), M04/M05 (plane AI), U04 (trước/sau).
- **Rủi ro:** (1) Nét dài/nhiều làm sidecar phình → mã hóa gọn + ngân sách + gộp nét (REQ-M01-17/18). (2) Feather σ lớn cần halo lớn ở tile → tính ở level thô (REQ-M01-12). (3) Guided filter nằm trong rà soát FTO (RISK-018, DEC-040, DEC-067) → `refine.smooth` mặc định joint bilateral sau trait `EdgeAwareSmoother`; Auto Mask không dùng bộ lọc giữ biên (Q6). (4) Clarity/dehaze cục bộ trên nhiều mask vượt 33 ms Tier C → giới hạn số mask có điều chỉnh "nặng" được tính ở level interactive, đo ở T-M01-15. (5) Áp lực bút (Windows Ink qua Pointer Events của WebView2) chưa kiểm — suy giảm về pressure = 1 (Q7). (6) Đổi profile ống kính làm nội dung ảnh dịch so với mask khung O (P10 chấp nhận; Q2).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q1 — Mô hình "thành phần gốc + `components[]`" giữ `type` của `mask_envelope` (P02) nhưng thêm trường; 02_IMAGE_PIPELINE N14 lại mô tả `combine` ở mức mask (giữa các mask). Spec chọn kết hợp **trong** mask (như ví dụ 06 §1.1, mỗi mask có `adjust` riêng). Cần Tech Lead xác nhận và cập nhật 02 + `mask_envelope` (P02 Draft: sửa trực tiếp; nếu Approved: CHG). Đề xuất DEC mới. — Tech Lead — S3 → **Quyết định (CHG-0028):** kết hợp **trong** mask (1 thành phần gốc + ≤ 15 thành phần, mỗi mask một `adjust`) — đã chốt bởi DEC-061, không cần DEC mới. P02 đã Approved nên **không sửa** `mask_envelope` (`additionalProperties: true`): `mask.schema.json` của M01 là phép tinh chỉnh tương thích, không thêm giá trị `type` (Gộp nét lưu `raster` trong thành phần `brush`, REQ-M01-18). Ghi chú cho 02_IMAGE_PIPELINE N14 (`combine` trong mask) đưa vào đợt sync tài liệu (T-M01-16).
- [x] Q2 — Khung toạ độ mask = khung O (đã khử méo). Đổi profile ống kính sau khi vẽ làm nội dung dịch tương đối mask tới ~2 % ở góc (P10 §8 coi là "đúng ý"). Có cần neo mask vào khung S thay vì O? Spec giữ O để thống nhất với M04 analysis space. — Imaging Lead + P10 owner — S3 → **Quyết định (CHG-0028):** giữ **khung O** (DEC-061, thống nhất analysis space M04; P10 §8 coi dịch khi đổi profile là đúng ý). Không neo khung S.
- [x] Q3 — `luminance`/`color` tính trên đầu vào N14 (đã chịu chỉnh toàn cục) nên kéo exposure toàn cục làm vùng chọn dịch. Đúng kỳ vọng người dùng Lightroom? Phương án khác: tính trên ảnh guide trung tính (ổn định nhưng không khớp cái người dùng thấy). — UX + Imaging — S3 → **Quyết định (CHG-0028):** giữ phương án spec/plan — `luminance`/`color` tính trên **đầu vào N14** (khớp cái người dùng thấy, hành vi kiểu Lightroom); guide trung tính chỉ dùng cho Auto Mask/`refine.smooth`. Feather pass của mask có range tính lại khi đầu vào N14 đổi (plan §2).
- [x] Q4 — 02_IMAGE_PIPELINE ghi atlas brush "R8 1/2 res"; spec chọn **vector rasterize theo level/tile, R16** (độc lập độ phân giải, tránh banding flow thấp). Cần cập nhật 02 (ghi chú). — Tech Lead — S3 → **Quyết định (CHG-0028):** chọn **vector rasterize theo level/tile, R16Unorm** (plan §3; tránh banding flow thấp). Ghi chú thay mô tả "atlas R8 1/2 res" của 02_IMAGE_PIPELINE đưa vào đợt sync tài liệu (T-M01-16); REQ của spec này là chuẩn.
- [x] Q5 — Ngân sách payload nét 2 MiB/ảnh và cơ chế Gộp nét (raster R8 ≤ 2 048) — PM/Tech Lead chấp nhận mất tính độc lập độ phân giải sau khi gộp? Đề xuất DEC mới. — PM + Tech Lead — S3 → **Quyết định (CHG-0028):** chấp nhận ngân sách 1,5 MiB cảnh báo / 2 MiB trần và Gộp nét thành raster R8 zstd ≤ 2 048 (DEC-062 — không cần DEC mới); mất tính độc lập độ phân giải sau gộp là chấp nhận được vì thao tác do người dùng chủ động, hoàn tác được (1 entry History) và nét mới sau gộp vẫn là vector.
- [x] Q6 — Guided filter (He et al.) cho `refine.smooth` và Auto Mask thuộc rà soát FTO (RISK-018/DEC-040); domain transform (Gastal & Oliveira 2011) và bilateral grid cũng cần Legal kiểm. Chọn mặc định nào cho 1.0? — Legal + Imaging — trước Beta → **Quyết định (CHG-0028):** `refine.smooth` mặc định 1.0 = **joint bilateral** (range kernel trên guide trung tính) sau trait `EdgeAwareSmoother`; **không** dùng guided filter (DEC-067/RISK-018, nhất quán DEC-072); Auto Mask không dùng bộ lọc giữ biên (chỉ trọng số màu + hệ số gradient, REQ-M01-09). Legal vẫn rà joint bilateral trong RISK-018 trước Beta; nếu không đạt, thay hiện thực sau cùng trait (không đổi hợp đồng).
- [x] Q7 — Áp lực bút: WebView2 Pointer Events có trả `pressure` cho Windows Ink/Wacom (WinTab không hỗ trợ)? Spike 0,5 ngày ở T-M01-12. — Frontend — S4 → **Quyết định (CHG-0028):** spike 0,5 ngày ở T-M01-12 (Pointer Events `pressure`); không có áp lực thật (WinTab, chuột) ⇒ suy giảm `pressure = 1` (công thức REQ-M01-08 không đổi); `PressureMap` giữ trong schema.
- [x] Q8 — `add` = tổng xác suất `a + b − ab` (mượt, ≥ max) thay vì `max(a,b)`. Hai nét feather chồng nhau sáng hơn từng nét — Imaging Lead xác nhận khớp "tính toán tham chiếu" FR-068. — Imaging Lead — S3 → **Quyết định (CHG-0028):** `add = a + b − ab` (đại số xác suất) — đã chốt bởi DEC-061; nét feather chồng nhau sáng hơn là hành vi mong muốn (tích lũy như cọ flow).
- [x] Q9 — Điều chỉnh cục bộ `texture/clarity/dehaze/sharpness/noise` dùng kernel có halo (P05/P09); dehaze cục bộ cần airlight toàn cục (DEC-045 node `global`). Xác nhận P05/P09 cung cấp hàm thuần cho "áp theo α" và giới hạn số mask "nặng" ở interactive. — P05/P09 owner — S4 → **Quyết định (CHG-0028):** N14 dùng hàm thuần CPU/WGSL của P05/P07/P09 áp theo α; dehaze cục bộ dùng thống kê airlight toàn cục 1/8 (DEC-045); ở `interactive` chỉ 4 mask đầu có điều chỉnh nặng được áp đủ, phần còn lại áp đủ ở `settled`/export (REQ-M01-14); con số 4 đo lại ở T-M01-15.
- [x] Q10 — Ranh giới UI: overlay (FR-070) đặt ở M01 (engine + nút) hay U04 (spec map: "mask overlay")? Spec: engine + nút trong bảng Mask ở M01; U04 chỉ trước/sau và zoom. — PM + UX — S3 → **Quyết định (CHG-0028):** theo DEC-100 — M01 sở hữu dữ liệu α R8 (`literaw://mask/…`), chế độ overlay và nút/phím `O`; U04 ghép overlay lên canvas (REQ-M01-21, T-M01-13).
- [x] Q11 — FR-061 "Brush mượt 60 FPS" đo ở đâu (khung hiển thị hay cập nhật N14)? Spec đo thời gian khung hiển thị (TC-PERF-MASK-001). — QA — S4 → **Quyết định (CHG-0028):** đo **thời gian khung hiển thị** khi vẽ (TC-PERF-MASK-001, p95 ≤ 18 ms ⇒ ≥ 55 FPS), không đo cập nhật N14 export.
- [x] Q12 — Phím `C` dùng cho Clone (Retouch) và So sánh (Thư viện) — phụ thuộc ngữ cảnh module; xác nhận không xung đột với `O` overlay ở Retouch. — UX — S4 → **Quyết định (CHG-0028):** không xung đột — đối chiếu `SPEC-U01 contracts/shortcuts.default.json`: `KeyC` chỉ ở phạm vi `library` (So sánh), Clone ở `retouch`; `O`, `K`, `M`, `[`/`]`, `Ctrl+I` chưa bị dùng. M01 đăng ký `O` ở phạm vi `edit` và `retouch` (§6).
