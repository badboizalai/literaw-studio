# 06 — Quyết định thống nhất (Consistency Decisions Log)

Ghi các mâu thuẫn phát hiện khi viết spec và quyết định của Tech Lead/Opus. Quyết định ở đây **ghi đè** tài liệu cũ; tài liệu bị ảnh hưởng đã được sửa hoặc ghi chú.

| ID | Mâu thuẫn | Quyết định | Tài liệu đã sửa |
|---|---|---|---|
| DEC-001 | Tên manifest model: `models.lock.json` / `models/models.json` / `models/registry.json` | **Một tên duy nhất: `models/models.lock.json`** (schema: `specs/features/SPEC-F00-monorepo-ci/contracts/models.lock.schema.json`); chứa 3 license: code, weights, dataset | 04_AI_SUBSYSTEM, 05_IMPLEMENTATION_MASTER_PLAN, specs/README, SPEC-F00 |
| DEC-002 | ADR-004 vừa nói link tĩnh vừa nói DLL cho LibRaw | **LibRaw link động (DLL) trên Windows** (nghĩa vụ LGPL/CDDL dễ thoả, thay được DLL); Linux dev được phép tĩnh/hệ thống | ADR-004 (ghi chú) |
| DEC-003 | ADR-005, ADR-006 đã "Accepted" dù spike F02/F03 chưa chạy | Chuyển **Proposed — chờ SPEC-F02/F03**; kết quả spike → ADR-011..013 (đề xuất) hoặc cập nhật | ADR-005, ADR-006 |
| DEC-004 | BiSeNet còn trong kiến trúc dù BLK-008 | Thay bằng **MediaPipe Selfie Multiclass + Face Landmarker polygon** (Track A); BiSeNet chỉ tham khảo, không phân phối | 03_COLOR_SCIENCE, 04_AI_SUBSYSTEM, 05_RETOUCH_ENGINE (ghi chú) |
| DEC-005 | Phiên bản crate trong 01_REPO_STRUCTURE ≠ BOM | **BOM (13-open-source §16) là nguồn sự thật**; số phiên bản chốt ở T-F00 khi tạo `Cargo.lock`/`pnpm-lock.yaml`; 01_REPO_STRUCTURE chỉ minh hoạ | 01_REPO_STRUCTURE (ghi chú) |
| DEC-006 | Tên workflow/tool/crate khác nhau giữa tài liệu | Tên chuẩn: workflows `pr.yml`, `nightly.yml`, `release.yml`, `spec-gate.yml`; tool `speclint`, `rtm-gen`, `i18n-check`, `license-gate`; crate tiền tố `literaw-*` theo 01_REPO_STRUCTURE | bảng này là chuẩn |
| DEC-007 | 3 cách đặt key tooltip; I18N-T04 cấm `_` nhưng locale dùng `tooltip_short` | Chuẩn = **file locale thực tế**: `<module>.<group>.<control>.{label,tooltip_short,tooltip_long,guide_anchor}`; regex `^[a-z][a-z0-9_]*(\.[a-z0-9_]+)+$` (snake_case, chữ thường) | 03_I18N_L10N_REQUIREMENTS (I18N-T04) |
| DEC-008 | ONNX Runtime 1.20.1 vs `ort` rc.15 | Dùng **phiên bản ORT mà bản `ort` đã ghim hỗ trợ**; chốt cặp phiên bản trong SPEC-F03 và ghi vào BOM | BOM (chờ F03) |
| DEC-009 | RTM chưa có cột SPEC | `rtm-gen` (SPEC-F00) sinh RTM có cột **SPEC** và **TC**; CI fail nếu FR Must thiếu SPEC | 04_RTM (ghi chú) |

## Đợt 2 (sau khi viết SPEC-F04..F06, P01, P02, P13)
| ID | Mâu thuẫn | Quyết định |
|---|---|---|
| DEC-010 | Tooltip: 80 vs 90 ký tự; delay 400 vs 450 ms | **Ngắn ≤ 80 ký tự; delay 400 ms** (theo `05-ux/03_TOOLTIP_SYSTEM_SPEC.md`); key theo DEC-007 |
| DEC-011 | Key lỗi `error.*` vs `common.error.*` | **`common.error.<code>`** (khớp locale hiện có); mã lỗi IPC map 1-1 sang key này |
| DEC-012 | Nguồn sự thật của parameter model: JSON Schema file hay Rust | **Rust types (serde) là nguồn**; JSON Schema + TS types **sinh tự động** (schemars, tauri-specta); file schema trong repo là artefact sinh ra, CI kiểm không lệch |
| DEC-013 | Định dạng patch cho history | **RFC 6902 JSON Patch** giữa các snapshot tham số; snapshot đầy đủ mỗi 50 bước |
| DEC-014 | Undo: không giới hạn / 200 / N | **200 bước/ảnh trong bộ nhớ**; lịch sử đã lưu trong sidecar không giới hạn số snapshot do người dùng đặt tên |
| DEC-015 | Autosave 800 ms / 1 s / ≤ 2 s | **Debounce 800 ms, ghi nguyên tử (temp + rename); đảm bảo đã lưu ≤ 2 s** sau thao tác cuối |
| DEC-016 | ADR-004 "chỉ open_buffer" làm chậm thumbnail | Cho phép **open_file (memory-mapped) cho thumbnail/embedded preview**; open_buffer cho decode đầy đủ khi cần cô lập |
| DEC-017 | rawler là fallback phát hành? | **Không phát hành rawler trong 1.0**; chỉ đánh giá (dev) nếu SPEC-F01 No-Go |
| DEC-018 | NFR-040 yêu cầu cô lập tiến trình parser, kiến trúc single-process | **1.0 có tiến trình con `literaw-decoder`** (pool 1–2) chỉ chạy LibRaw decode/thumbnail; crash file hỏng không làm sập app. Cần **ADR-014 (đề xuất)**; thêm vào SPEC-P01 qua change proposal |
| DEC-019 | Working space ProPhoto vs Rec.2020 | **Linear Rec.2020 float16/32** (Concept Q-01) — chờ PO xác nhận ở Gate G0 |
| DEC-020 | Thiếu node creative sharpening | Thêm vào **SPEC-P09 Detail** (capture + creative); output sharpening ở **SPEC-P12 Export** |
| DEC-021 | Ví dụ sidecar dùng model BiSeNet (BLK-008) | Đổi sang `mediapipe-selfie-multiclass` + `mediapipe-face-landmarker` (DEC-004) |
| DEC-022 | FR-001 "5 hãng" vs "7" chưa định nghĩa | **Phạm vi = 6 hãng + DNG**: Fujifilm (RAF Bayer/X-Trans), Sony (ARW), Canon (CR2/CR3), Nikon (NEF/NRW), Panasonic (RW2), OM System/Olympus (ORF), và DNG (Leica, Pentax, điện thoại…). Bộ test 200 file phủ đủ 7 nhóm |
| DEC-023 | Slider 33 vs 66 ms | **p95 ≤ 33 ms GPU tầm trung (Tier B); ≤ 60 ms iGPU (Tier C); ≤ 16 ms Tier A** |
| DEC-024 | Thumbnail ≥150/s vs 25/s | **Lần đầu (trích embedded JPEG, SSD, Tier B): ≥ 50 ảnh/s; từ cache SQLite: ≥ 150 ảnh/s**; decode RAW đầy đủ không dùng cho thumbnail |
| DEC-025 | FR-195 che đường dẫn là tuỳ chọn, trái Constitution 1.4 | **Bắt buộc**: gói chẩn đoán luôn thay đường dẫn người dùng bằng `%USERPROFILE%`/hash; không tuỳ chọn tắt |
| DEC-026 | Trích dẫn NĐ 13/2023 cũ | Theo BLK-011: Luật 91/2025/QH15 + NĐ 356/2025 |
| DEC-027 | BOM thiếu crate lõi | Thêm nhóm "Core utility" vào BOM: serde, serde_json, thiserror, anyhow, rayon, crossbeam, parking_lot, blake3, memmap2, tracing, json-patch (RFC 6902) — license MIT/Apache; chốt ở T-F00 |
| DEC-028 | Tên event preview `dev://preview-frame` vs `preview://frame` | **`dev://preview-frame`** (khớp SPEC-F04 contracts); tiền tố `dev://` cho mọi event của module Develop |

## Đợt 3 (sau SPEC-M02..M04)
| ID | Mâu thuẫn | Quyết định |
|---|---|---|
| DEC-029 | Domain CDN `.app` vs `.vn` | Dùng placeholder **`cdn.<domain-thương-mại>`** cho tới khi chốt tên (BLK-003); spec viết `cdn.literaw.example` |
| DEC-030 | Event `ai://download-progress` vs `job://*` (F04) | Mọi tác vụ dài dùng **`job://progress`, `job://done`, `job://failed`** với trường `kind` (vd. `ai.model_download`, `export.batch`); không tạo namespace `ai://` |
| DEC-031 | Ngưỡng bias tông da 3 vs 5 điểm % | **Gate phát hành: chênh lệch giữa các nhóm Monk ≤ 5 điểm %**; mục tiêu thiết kế ≤ 3 |
| DEC-032 | IoU theo class: FR-067 vs TC-INT-AI-001 (còn BiSeNet) | **Ngưỡng trong SPEC-M04 thay thế**; FR-067 và TC-INT-AI-001 cập nhật theo Track A (DEC-004) |
| DEC-033 | NFR-034 (tất định) vs mask AI khác GPU | NFR-034 áp cho pipeline **không AI**. Mask AI: tính một lần, **cache theo (hash ảnh, model@version)** cục bộ; giữa các provider yêu cầu IoU ≥ 0.98 so với tham chiếu CPU |
| DEC-034 | Node đồ thị A01–A04 cần sửa SPEC-P02; `face_index` cần sửa SPEC-P13 | Chấp nhận; thực hiện bằng change proposal **CHG-001 (P02)**, **CHG-002 (P13)** trước khi P02/P13 Approved |
| DEC-035 | Tổng VRAM model có thể vượt NFR-018 | Scheduler M02 **nạp tuần tự + giải phóng LRU**, không bao giờ giữ đồng thời quá ngân sách NFR-018; quá ngân sách → chạy CPU cho model kém ưu tiên |

## Đợt 4 (sau SPEC-P03..P05)
| ID | Mâu thuẫn | Quyết định |
|---|---|---|
| DEC-036 | Highlight reconstruction ở N04 (demosaic) vs N07 (P02) | **Đặt cuối node demosaic N04** (cần dữ liệu CFA/clip trước khi trộn kênh); sửa P02 bằng **CHG-003** |
| DEC-037 | Dải hue da khác nhau ở 4 tài liệu | Hai khái niệm tách biệt: (1) **Mục tiêu đánh giá** (Concept §4.1): Lab h_ab 42–55°, tâm 48°, C* 18–28; (2) **Dải bảo vệ da** cho mask/skin_protect: h_ab 20–75°, trọng số mềm (raised-cosine) đỉnh 48°, nhân với mask da AI khi có. Mọi spec dẫn chiếu DEC-037 |
| DEC-038 | Ngưỡng ColorChecker không thống nhất | **ΔE00 trung bình ≤ 3.0, max ≤ 6.0** (Concept §3) sau profile, D50/2°; CPU≈GPU p95 ≤ 0.5 |
| DEC-039 | Năng lực moxcms chưa chứng minh | Thêm **spike 2 ngày ở S1 (T-P04 spike)**: ICC v4 đọc/ghi, chuyển Rec.2020→sRGB/P3/AdobeRGB, so với lcms2 ΔE00 ≤ 0.1; không đạt → dùng lcms2 (MIT) |
| DEC-040 | Nguy cơ bằng sáng chế: guided filter, dark-channel dehaze, local Laplacian | Mở **RISK-018**; Legal làm rà soát FTO (freedom-to-operate) trước Beta. Thiết kế giữ phương án thay thế (bilateral grid / domain transform cho tone; dehaze dựa atmospheric model khác) sau trait chung |

## Đợt 5 (sau spike F01/F03 trên Windows CI + SPEC-U01, U02, P11, P12)
| ID | Mâu thuẫn | Quyết định |
|---|---|---|
| DEC-041 | Phím Redo Ctrl+Y vs Ctrl+Shift+Z | **Cả hai**; hiển thị Ctrl+Y trong tooltip/menu |
| DEC-042 | Hạn mức cache thumbnail: NFR-020 ≤ 5 GB vs 06_DATA_MODEL 2 GB | **Mặc định 2 GB, chỉnh 1–50 GB** trong Settings (U09); NFR-020 hiểu là trần mặc định ≤ 5 GB |
| DEC-043 | Rating P13 −1..5 vs U02 0..5 + flag | **Rating 0..5 + flag {none, pick, reject} tách riêng**; sửa P13 bằng CHG-004 trước khi P13 Approved |
| DEC-044 | Định danh ảnh | **`imageId` = "i" + blake3(đường dẫn chuẩn hoá)** (U02); ghi vào 05_API_CONTRACTS; đổi tên/di chuyển file = ảnh mới, sidecar đi kèm theo tên |
| DEC-045 | Ngưỡng tile vs full-frame: 0.1 vs 0.3 | **≤ 0.1 (max) khi chỉ có node cục bộ; p99 ≤ 0.3 khi có node toàn cục** (thống kê toàn cục tính 1 lần ở 1/8 độ phân giải, dùng chung preview/export) |
| DEC-046 | Vị trí resize khi export | **Resize nằm trong resample tuyến tính N17**, N19 chỉ còn sharpen đầu ra; cập nhật 02_PIPELINE (Image Scientist duyệt lại ở review P12) |
| DEC-047 | HEIF trong 1.0 | **Không có HEIF ở 1.0** (x265 GPL, kvazaar rủi ro patent, extension trả phí). AVIF (ravif) là Should sau cờ `export-avif`; WebP xét ở v1.x |
| DEC-048 | Token tên file | **BR-018 là bộ chuẩn**; chấp nhận alias `{name}`, `{seq:N}`; token tự do tiếng Việt hoãn sang v1.x |
| DEC-049 | Event tạm dừng/xung đột export | Dùng **`job://paused`, `job://prompt`** (nối DEC-030); không tạo namespace `exp://` |
| DEC-050 | Ranh giới P12 vs U08 | **P12**: job export lõi (`exp_start/cancel/estimate`), hộp thoại, encoder, metadata/ICC, tên file, ghi nguyên tử. **U08**: hàng đợi, pause/resume, batch, sync |
| DEC-051 | libjpeg-turbo xuất hiện 2 lần (LibRaw + turbojpeg) | **Một bản `jpeg62.dll`/turbojpeg dùng chung**, ghim 1 phiên bản; installer (D01) đóng gói `libraw.dll`, `libz.dll`, `jpeg62.dll` (phát hiện F01-W1) |
| DEC-052 | DirectML chưa đo; fp16 trên CPU sai lệch lớn (F03 CI) | **Mặc định fp32** ở mọi provider cho tới khi có số đo GPU thật; fp16 chỉ bật cho DirectML sau khi parity trên GPU đạt; Selfie Multiclass trên CPU chạy nền + cache (DEC-033), không chặn tương tác |
| DEC-053 | Bổ sung BOM §16 | Thêm `trash`, `notify` (U02), `windows` (truy vấn VRAM DXGI, P11), `ravif` (P12, sau cờ) — đều MIT/Apache; chạy `cargo deny check` khi thêm |
| DEC-054 | Vị trí NR cổ điển N03 (trước demosaic) | **Chuyển NR cổ điển ra sau demosaic N04**, trên camera RGB trước WB, theo từng tầng pyramid (kéo slider NR không chạy lại demosaic; ảnh không RAW cũng dùng được). Thực hiện bằng **CHG-005 (P02, P03)**; T-P09-08 Blocked tới khi CHG-005 duyệt |
| DEC-055 | Vị trí sharpen chi tiết (Q-P02-04) | **N10D sau N10, trước N11** |
| DEC-056 | TCA ở N02 vs resample hình học | **TCA chuyển sang N17** (cùng một lần resample); N02 chỉ còn vignetting. Gộp vào CHG-005 |
| DEC-057 | Hiệu chỉnh ống kính: link lensfun (LGPL) hay tự viết | **Tự hiện thực mô hình distortion/TCA/vignetting từ tài liệu công khai**, không link thư viện lensfun; **CSDL lensfun (CC-BY-SA) phân phối thành thư mục dữ liệu riêng kèm ghi công**. Cần ADR mới (đề xuất) + spike xác minh quy ước chuẩn hoá bán kính/crop factor bằng ảnh lưới thật (Q-P10-01, rủi ro cao nhất của P10) |
| DEC-058 | Dải da khác nhau giữa P05 (Oklab 58°) và DEC-037 | **Một trọng số `protect_weight` duy nhất** (DEC-037, Lab D50) do P08 sở hữu; P05/P07 dùng lại |
| DEC-059 | Amount cho bánh xe grading | Thêm kiểu nội suy **`lerp_polar`** vào L01 (preset engine) |
| DEC-060 | Cache LUT `.lut33` (IMP-COL-004) | **Lưu LUT ở kích thước gốc tới 65³, f32**; bỏ cache `.lut33`; giới hạn parse 129 |
| DEC-061 | Mô hình mask (M01) | **1 thành phần gốc + ≤ 15 thành phần**, phép gộp add `a+b−ab` / subtract `a(1−b)` / intersect `ab`; thứ tự: gộp → contrast → làm mượt theo cạnh → feather → invert → opacity; toạ độ frame O (GeomMap P10) chuẩn hoá theo cạnh dài |
| DEC-062 | Lưu nét brush | **Vector `lrs1`** (LEB128 + zigzag delta, toạ độ u16, base64url); cảnh báo 1,5 MiB, trần 2 MiB/ảnh; "Gộp nét" nướng thành raster zstd ≤ 2048 px; 1 entry History/nét |
| DEC-063 | Vị trí heal/clone/remove | **Node mới N04R** (sau N04N, trước N05 WB) + section sidecar `heal.ops[]` (≤ 1000/ảnh) — kéo slider develop không tính lại patch. Mẫu ID node mở rộng `^(N\d{2}[DNR]?|A\d{2})$`. Thực hiện qua **CHG-006 (P02, P13)**; thay ánh xạ `retouch.layers`→N15 cho heal |
| DEC-064 | Không có model inpainting license sạch (LaMa/MI-GAN train trên Places2 — điều khoản phi thương mại, chưa xác minh tại nguồn) | **1.0 bảo đảm phát hành với Remove cổ điển** (Wexler 2007 + PatchMatch, tất định). AI Remove chỉ dev-only tới khi Legal xác nhận bằng văn bản hoặc có model Track B tự huấn luyện. Mở **BLK-012**; FR-075 ("Inpaint bằng LaMa") sửa thành "engine auto: AI khi được phép, cổ điển luôn có" |
| DEC-065 | Mask bầu trời (FR-066) | **Thuật toán cổ điển** (clean-room theo Shen & Wang 2013) cho 1.0, model Track B thay khi qua gate license (ADE20K phi thương mại). Mask chủ thể không phải người chỉ hiển thị là "gợi ý" |
| DEC-066 | Nhất quán kết quả AI dạng ảnh giữa provider | Mở rộng DEC-033: patch AI giữa các provider **SSIM ≥ 0,98 và ΔE00 p95 ≤ 1,0** so với tham chiếu CPU |
| DEC-067 | Phạm vi rà soát FTO | Bổ sung PatchMatch / content-aware fill, Poisson editing, guided filter vào **RISK-018** |
| DEC-068 | Event `ai://mask-ready` | **Không tạo namespace mới**: dùng `job://done` với `kind = "ai.mask"` (giữ DEC-030) |
| DEC-069 | `provider_class` trong khoá cache (REQ-M02-20) vs DEC-033 | **DEC-033 thắng**: khoá cache đĩa không chứa provider; `provider_class` chỉ dùng cho cache bộ nhớ và log. Sửa REQ-M02-20 khi review M02 |
| DEC-070 | Node phân tích A05 (subject/sky/person) | Chấp nhận; bổ sung vào CHG-001 (P02) trước khi P02 Approved |
| DEC-071 | Định nghĩa Texture Retention Score (TRS) | **TRS = tỉ lệ năng lượng dải chi tiết mịn sau/trước, đo trên mặt chuẩn hoá 384 px**; ngưỡng tối thiểu theo mức retouch 0–3: **1,00 / 0,75 / 0,55 / 0,40**; G-01 khi < 0,9 × ngưỡng, G-02 khi < 0,15 |
| DEC-072 | Lọc làm mịn da | **Không dùng guided filter trong R0x** (DEC-040/RISK-018): dùng Gaussian chuẩn hoá có mask (Knutsson & Westin). Bias Monk (DEC-031) mở rộng sang chỉ số hiệu ứng; chỉ số góc dùng đơn vị độ (≤ 1°) |
| DEC-073 | Không gian màu cho retouch | **Chỉnh trong Oklab; đo/ngưỡng trong CIELAB D50** |
| DEC-074 | Thứ tự layer retouch | **blemish → wrinkle → dark_circle → skin_redness → skin_even → skin_smooth → dnb_manual → skin_tone → R04 → R05** (cố định) |
| DEC-075 | Chỉ tiêu phát hiện mụn (FR-089) | Không có classifier: **recall ≥ 0,75, precision ≥ 0,80** là mức phát hành tối thiểu; có classifier: recall ≥ 0,85, precision ≥ 0,80 (FR-089). Spike 2 ngày trên ảnh gán nhãn để xác nhận |
| DEC-076 | Preset tông da (冷白皮, 暖白皮, 奶油肌, 蜜糖肌) | **Biến đổi LCh tương đối có trần**: hue ≤ 4°/pixel, chroma ×[0,85; 1,10], ΔL* trung bình ≤ +6 (≤ +4 ngữ cảnh doanh nghiệp), sàn chroma chống xám; áp cả mặt + cơ thể, ΔE mặt–cổ tăng ≤ 0,5; **mặc định giữ nguyên**, chỉ áp khi người dùng chọn. Nhãn UI trung tính: "Da sáng lạnh / Da sáng ấm / Da kem / Da mật ong" (không dùng "trắng", không gắn "kiểu Douyin"); preset nào trượt panel BAP thì ẩn |
| DEC-077 | Chủ sở hữu FR-093/FR-095 | FR-093 (dodge & burn thủ công) thuộc **R01**; FR-095 hoãn v1.x |
| DEC-078 | Tham số layer retouch lưu thế nào | **Số nguyên 0–100** trong sidecar; cùng CHG-006 (P13) với section `heal` |
| DEC-079 | Ngưỡng L* răng 90 vs 92 | **Trần cứng P95 L* ≤ 92 (BR-013); cảnh báo từ 90 (FR-100)** |
| DEC-080 | "Liquify %" nghĩa là gì | **Hai thước đo**: dịch chuyển tổng `disp_max_pct` (theo khoảng cách hai mắt) và % theo từng bộ phận; trần theo mức retouch 0–3: tổng 0/2/4/5 %, mắt 0/3/5/6 %; trần tuyệt đối mắt 15 %, hàm 10 % |
| DEC-081 | Bảo vệ nhận dạng khi liquify (REQ-M03-11) | **Kiểm tra hình học** (sai khác Procrustes landmark / IOD ≤ 0,05); embedding chỉ tuỳ chọn, cục bộ, trong bộ nhớ, qua gate license. Sửa REQ-M03-11 khi review M03 |
| DEC-082 | Phạm vi FTO | Thêm **MLS warp và phát hiện đường thẳng (Hough)** vào RISK-018 |
| DEC-083 | Ngưỡng đỏ phóng to mắt | **12 %** (15 % không thể đạt vì trần tuyệt đối 15 %) |
| DEC-084 | Rule guardrail mới | Thêm **G-12 (mắt/răng quá trắng)** và **G-13 (mất nhận dạng)**, sau cờ, tắt tới khi PO duyệt (Q-13) |
| DEC-085 | Ranh giới R06 vs L04 | **R06**: phần retouch/guardrail của schema Context Profile + logic phân giải + auto-limit (chỉ cho nguồn tự động: one-click, preset, sync, "Về mức tự nhiên"; không bao giờ giới hạn chỉnh tay). **L04**: dữ liệu 15 profile, UI, profile tuỳ chỉnh. Cảnh báo đã tắt lưu trong sidecar — gộp vào CHG-006 (P13) |
| DEC-086 | Chủ sở hữu FR-103 | **R05** |
| DEC-087 | Mức retouch ngữ cảnh "Kỷ yếu/tốt nghiệp" (JSON 2, BR-009 light, AC-R01-06 dùng 1) | **Mức 1 (nhẹ)** theo BR-009; sửa `context_profiles.json` |
| DEC-088 | G-01 có 3 nguồn ngưỡng | **DEC-071 thắng**; bỏ "TRS < 40 %" trong BR-011 |
| DEC-089 | Mức retouch ngữ cảnh: BR vs `context_profiles.json` | **Business rule thắng**: graduation và aodai = mức 1 (BR-009), prewedding = mức 2 (BR-010); đã sửa JSON. R06 `context-defaults.md` cập nhật theo khi review |
| DEC-090 | Mốc Amount = 0 | **Trạng thái trước khi áp preset** (không phải trung tính); áp preset = 1 entry History, đổi Amount trong 3 s gộp vào entry đó; > 100 kẹp theo dải schema, retouch và skin_protect không ngoại suy; cảnh báo không chặn khi > 130 % |
| DEC-091 | Ngữ nghĩa overlay preset | Trường vắng mặt **không chạm**; "Lưu preset" ghi snapshot đầy đủ các nhóm đã chọn; nhóm WB, retouch, optics, crop_aspect là opt-in, mặc định tắt |
| DEC-092 | Kiểu Amount mới + phạm vi skin_protect | Thêm `lerp_mired`, `lerp_polar`, `discrete`; thêm `look.skin_protect_scope {lut, color_stack}` — qua **CHG-007 (P02, P08)** — `specs/changes/CHG-007-p02-p08-amount-types-skin-protect-scope.md` |
| DEC-093 | Hiệu ứng (L03) | Thứ tự cố định glow → halation → rays → leak → vignette → grain, trong linear Rec.2020; mọi amount = 0 ⇒ bỏ N16, đầu ra trùng bit; grain tất định (pcg3d, seed `effects.grain.seed` từ hash ảnh); glow/halation/rays chạy ở pass toàn cục 1/8 (DEC-045); light leak sinh thủ tục, không dùng bitmap bên thứ ba |
| DEC-094 | XMP import (L02) | Ánh xạ trong file dữ liệu `xmp_map.toml`; ColorGrade thắng SplitToning; bảng nhị phân (RGBTable, Table_*, Look) báo "không hỗ trợ"; golden so Lightroom chỉ khi Legal duyệt (BLK-005); ngưỡng ΔE theo **NFR-036 (≤ 3)**, sửa IMP-IO-009 |
| DEC-095 | Chọn ngữ cảnh có đổi ảnh không | **Không**: chọn ngữ cảnh chỉ đổi gợi ý/mặc định; nút "Áp ngữ cảnh" tạo 1 entry History, tuỳ chọn kèm preset/retouch mặc định tắt. Lưu `meta.context_id` trong sidecar — gộp vào CHG-006 (P13) — đã gộp |
| DEC-096 | Tên preset trend | **Tên trung tính, không gắn nền tảng/người/thương hiệu**: ví dụ Douyin → "Trong lạnh", Kodak → "Film ấm cổ điển", 王家卫 → "Phố cảng đêm retro", "Trắng sáng" → "Sáng trong"; 纯欲风 loại vì lý do đạo đức |
| DEC-097 | ID ngữ cảnh | Theo JSON (15 id); alias `male`→`mens`, `studio`→`prewedding`, `co_phuc`→`aodai`; FR-128/BR-008 (8 profile) cập nhật thành 15 |
| DEC-098 | Double-click slider | **Đặt về `default` theo loại nguồn** (RAW/RGB), không phải `neutral` |
| DEC-099 | Ngưỡng clipping | **Một định nghĩa dùng chung** cho histogram và overlay (U03/U04) |
| DEC-100 | So sánh trước/sau | `dev_compare_set {mode: off/prepare/show, base}` + trường `variant` trong `dev://preview-frame`; core chỉ render khung Before, UI ghép split/divider; `\` giữ = xem nhanh, `Y` = bật/tắt split; overlay mask: M01 sở hữu dữ liệu/chế độ/phím `O`, U04 ghép |
| DEC-101 | Nguồn sự thật nội dung tooltip | **`locales/*.json`**; `04_TOOLTIP_CONTENT_CATALOG.md` sinh tự động, CI kiểm đồng bộ; tooltip ngắn ≤ 80 ký tự (DEC-010, sửa BR-023); media WebP ≤ 80 KB/file, tổng ≤ 8 MB; đủ 4 trường cho mọi control lá; F1 lần 1 = tầng 2, lần 2 = mở sổ tay |
| DEC-102 | Sổ hướng dẫn | Render markdown-it **lúc build** (`html:false`, allowlist), chỉ mục MiniSearch lúc build, tìm không dấu (`fold()`, đ→d) ≤ 100 ms p95; bản en dùng **cùng tên file và anchor** với vi; "bài" = mục H2 có anchor (FR-166 ≥ 40) |
| DEC-103 | Onboarding | Tour 6 bước (bao FR-172, sửa TC-E2E-020); 8 thể loại ánh xạ 15 ngữ cảnh qua `genre-mapping.json`; **vi chọn sẵn** bất kể ngôn ngữ OS (FR-157); "≤ 60 s" = thời gian hệ thống ≤ 6 s Tier B + thời gian người dùng trung vị ≤ 60 s |
| DEC-104 | IPC giao diện | Bỏ `tooltip_get`, `guide_*` (không dùng); thêm `app_gpu_selftest`, `samples_list/open`; mở rộng payload `onboarding_*` — cập nhật 05_API_CONTRACTS |

**Chờ PO/Legal quyết (không tự chốt):** thời gian khởi động 3 s (NFR-009) vs 2,5 s (PERF-08); ngân sách mở ảnh cho RAW Fuji X-Trans nén ≥ 40 MP (đo F01: unpack ~1,6–2,4 s trên runner Windows ⇒ NFR-001/AC-P01-14 không đạt; đề xuất ngưỡng riêng ≤ 3,0 s p95, preview nhúng ≤ 300 ms); FR-006 ΔE ≤ 3 giữa preview nhúng và render (đề xuất crossfade + báo cáo ΔE đo được); xoá số serial máy ảnh trong metadata mặc định (Legal).

## Đợt 6 (sau SPEC-U08, U09, R07, L05, D01–D07)
| ID | Mâu thuẫn | Quyết định |
|---|---|---|
| DEC-105 | Nhóm chép/dán/đồng bộ (FR-133) chưa định nghĩa | Dùng 9 nhóm L01 + `crop`, `masks`, `retouch`, `liquify`; giá trị tuyệt đối; mặc định tích tone/color/look/detail/effects/**wb**/optics; crop/mask/retouch/liquify không tích; không bao giờ chép `heal.ops`, mask cọ, `lens.profile_id` (U08 `copy-groups.md`) |
| DEC-106 | Đồng bộ retouch/liquify vs Hiến chương 7 | Retouch qua `limit(source='sync')` theo ngữ cảnh ảnh đích; liquify chỉ áp sau xác nhận, ghép `faceId`; 1 entry History/ảnh + hoàn tác lô theo `batchId` (bỏ qua ảnh đã chỉnh tiếp) |
| DEC-107 | Auto sync (FR-135) | Lan giá trị tuyệt đối của path vừa đổi, debounce 300 ms, job ưu tiên thấp; không lan undo/crop/mask/heal/liquify; ảnh chủ p95 ≤ 33 ms (+≤ 2 ms) |
| DEC-108 | Nhóm theo người: license model + dữ liệu sinh trắc | Sau cờ `batch-face-group`, chỉ bật khi model `face_embed` qua license gate; đồng ý theo thư mục; embedding/ảnh cắt chỉ trong `faces.db` mã hóa DPAPI, không sidecar/xuất/log/mạng; xóa ≤ 2 s; M03 vẫn không tính embedding |
| DEC-109 | "Gom đúng ≥ 90 %" chưa định nghĩa | Agglomerative average-linkage cosine, tất định; ảnh thuộc nhóm mặt chính (≥ 1,5× mặt thứ hai) else "Ảnh nhóm"; **BCubed F1 ≥ 0,90** trên FACE-GROUP-300, chênh Monk ≤ 0,05 |
| DEC-110 | Hàng đợi U08 (bổ sung DEC-050) | `JobQueue` bền `queue.json` (snapshot tham số), 1 job xuất đồng thời, `batch.sync` ưu tiên; pause = hủy ảnh dở ≤ 2 s, resume làm lại; sau crash hỏi trước khi chạy; event `job://queue-changed` |
| DEC-111 | `settings.json` phân tán, mâu thuẫn (450/400 ms, `work_space`, `cache_max_gb`) | U09 sở hữu tệp, schema v2 có `x-owner` theo khối; migrate v1→v2 (bỏ `color.work_space`, `tooltip.mode`, `cache.*`); trường lỗi → default riêng trường; áp ngay, không nút Lưu |
| DEC-112 | Chọn GPU/backend (FR-176) | DX12 mặc định, Vulkan chỉ ở Chuyên sâu (thử nghiệm), WARP như adapter; đổi nóng ≤ 5 s không restart, lỗi → rollback; 2 crash khởi động → safe mode `auto`; AI `adapter = follow_pipeline` |
| DEC-113 | Tùy chỉnh phím tắt (FR-179) | Lưu `shortcuts.overrides` trên `shortcuts.default.json`; bộ `literaw`/`lightroom`; xung đột → Thay thế/Hủy; phím dành riêng Esc, F1, F6, Shift+F6, Alt+F4, Ctrl+Alt+Del, Win, Ctrl+, ; IME-safe |
| DEC-114 | Giới hạn cache & di chuyển dữ liệu | Hai giới hạn: thumbnail 1–50 GB (mặc định 2, DEC-042), AI 0,5–20 GB (mặc định 2); model và `faces.db` không phải cache; di chuyển = sao chép → xác minh → chuyển → xóa cũ, hủy/lỗi giữ nguyên chỗ cũ |
| DEC-115 | SRS FR-106/107 = C/v2, FR-108/109 = W/v2 vs spec map R07 = Could/v1.1 | R07 nhắm **v1.1**, phủ FR-106/107; FR-108 giữ v2; FR-109 đáp ứng bằng `liquify_manual` R05; sửa SRS sau khi PO chốt Q-16 |
| DEC-116 | Body reshape cần pose landmark (05_RETOUCH §6) nhưng pose model chưa có dòng ma trận license | **Guides do người dùng đặt + mask `person` M05** là bắt buộc; pose model chỉ gợi ý tùy chọn sau LicenseGate, cần xác nhận; R07 chạy đủ không cần model |
| DEC-117 | DEC-074 cố định R05 là lớp cuối N15; R07 cũng là warp | Thứ tự N15: `… → R04 → liquify_face → liquify_body → liquify_manual`; ghép `b = b_faces ∘ b_body ∘ b_manual`, **một lần resample**; CHG R05/P02 khi Approved |
| DEC-118 | Trần thân: 05_RETOUCH ±6 %, FR-107 ≤ 5 %, R06 context-defaults `body` tới 10 | **Trần tuyệt đối eo 6 %, hông 6 %, chân 5 %**; `liquify_max_pct.body` ∈ 0..6 (CHG R06) |
| DEC-119 | Thon eo/kéo chân có thể cần lấp nền (BLK-012) | R07 **không inpainting**: neo khung ảnh + λ_oob giữ lấy mẫu trong ảnh; hiệu lực giảm khi người sát mép (hiển thị `limited ∋ frame`) |
| DEC-120 | SRS FR-116/US-076 = W/v2 vs spec map L05 = Should/v1.1 | L05 nhắm **v1.1** với nguồn độ sâu `layers`; sửa FR-116 → S/v1.1 sau khi PO chốt Q-17 |
| DEC-121 | Model độ sâu: Depth Anything V2 Small YELLOW (dataset ?), Base+ CC-BY-NC | Mặc định nguồn **`layers`** (mask M05 + gradient/brush M01); `ai_depth` chỉ qua LicenseGate với approval Legal bằng văn bản; Base/Large/Giant không bao giờ |
| DEC-122 | Vị trí lens blur trong graph | **Node mới N15B** (sau N15, trước N16, cache high); mẫu ID `^(N\d{2}[DNRB]?|A\d{2})$`; section `lens_blur.*` qua CHG P02/P13; thứ tự N16 (DEC-093) không đổi |
| DEC-123 | Lens blur theo mask dễ lan màu chủ thể và hở nền (BLK-012) | **Tích chập chuẩn hóa nhiều lớp** (K=8) trong linear Rec.2020, hợp "over" xa→gần, lấp vùng hở bằng pull-push; không inpainting; kernel khẩu độ thủ tục; synthetic DoF vào phạm vi FTO RISK-018 |
| DEC-124 | Đơn vị CoC và ngưỡng preview/export | `r_max = 2,5 %` cạnh dài ảnh đang render (CoC tỉ lệ); halo tile ⌈r_max⌉+2, ΔE00 max ≤ 0,1; preview vs export p95 ≤ 1,0, SSIM ≥ 0,98 |
| DEC-150 | FR-136 "Match exposure/WB" chưa có spec (RTM ghi "chưa có spec"; U08 loại khỏi phạm vi) | PO: gộp vào SPEC-U08 (REQ-U08-28…31, T-U08-16/17), không tạo spec riêng. Thuật toán: ảnh tham chiếu chọn từ tập đang chọn; đo trên proxy ≤ 0,5 MP render tuyến tính scene-referred (sau WB+exposure, trước tone/DRT); mục tiêu = mean L\* cắt 5 % hai đuôi, trọng số tâm (hoặc mask chủ thể M03 nếu có), loại điểm cắt; `ΔEV` bằng chia đôi 24 vòng; (temp, tint) bằng Newton ≤ 8 vòng qua `resolve` P05 từ auto WB P05 (shades-of-gray); ghi giá trị tuyệt đối `exposure.ev`, `wb.temp_k`, `wb.tint` qua đường sync/History/hoàn tác lô của DEC-106 (1 entry/ảnh, `batchId`); tất định; bỏ qua + báo ảnh cháy > 40 %, |ΔEV| > 3, không trung tính, ngoài biên; không model/dữ liệu ngoài mới. AC: mean L\* chênh ≤ 2 |
| DEC-125 | Kích thước installer: NFR-021 ≤150 MB, PERF-12/QA <120 MB, 02_PACKAGING ≤70/80 MB | **Mục tiêu ≤ 70 MB, CI fail > 80 MB**; portable ≤ 85 MB, offline ≤ 230 MB, sau cài ≤ 200 MB; sửa NFR-021, PERF-12, QA checklist |
| DEC-126 | ADR-009 `currentUser` vs 02_PACKAGING `installMode: both` | **`both`, mặc định per-user** (không admin); per-machine tuỳ chọn (UAC, cả khi cập nhật); ghi chú ADR-009 |
| DEC-127 | Endpoint updater khác nhau (03_AUTO_UPDATE / 07_SEC / 02_PACKAGING) | **`https://updates.<domain>/v1/{channel}/windows-x86_64/{current_version}`** (host theo DEC-141); 204 = không có bản mới; `max-age=60`; manifest Tauri + `notes_en`; ≤ 2 pubkey minisign nhúng, chọn theo key id |
| DEC-128 | 07_SEC "update check không ID" vs header rollout bucket | Chỉ gửi **`X-Install-Bucket` 0–99** (blake3 từ UUID cục bộ, UUID không rời máy); Worker không log IP/bucket; thiếu header = 99 |
| DEC-129 | FR-190 rollback vs 03_AUTO_UPDATE "không downgrade" | Server: kill switch + hotfix số cao hơn, updater **không bao giờ hạ cấp**. Client: rollback **1 phiên bản** từ installer đã ký lưu cục bộ (offline), `/P /UPDATE /ROLLBACK`; bản bị rollback khỏi không được đề nghị lại |
| DEC-130 | FR-189 "delta/đầy đủ", thời điểm cài | **1.0 chỉ cập nhật đầy đủ**; cài chỉ khi người dùng đồng ý (ngay / sau khi job xong / khi thoát); không cài khi đang export/batch; flush autosave trước |
| DEC-131 | Phạm vi & thứ tự ký | Ký Authenticode DLL "ours" (libraw/libz/jpeg62) khi stage → exe/uninstaller/setup qua `signCommand` → minisign `.sig` sau cùng; không ký lại DLL vendor; OIDC, không PFX/secret |
| DEC-132 | Log ở `%APPDATA%` (hook) vs `%LOCALAPPDATA%` (F06); dữ liệu khi gỡ | Dữ liệu máy ở `%LOCALAPPDATA%\LiteRAW\{cache,models,logs,crash,webview}` (hỏi khi gỡ, mặc định giữ); giữ `license.lic`/`settings.json`; **không bao giờ** chạm ảnh/sidecar/preset; mọi module lấy đường dẫn qua `AppPaths` |
| DEC-133 | Liên kết tệp: Tauri `fileAssociations` có thể chiếm mặc định; IMP-PKG-001 có `.xmp` | **Chỉ "Open with" + menu chuột phải** cho RAW+DNG qua hook; không đặt mặc định/`UserChoice`; **không `.xmp`**; hỏi 1 lần, nhớ lựa chọn; portable không đăng ký |
| DEC-134 | IMP-PKG-006 Win10 21H2 vs NFR-022 22H2; VC++ runtime | Ma trận **Win10 22H2, Win11 23H2, 24H2**; CRT MSVC **app-local** (không cần vc_redist/admin) |
| DEC-135 | Định dạng license: ADR-010 JSON vs 03_LICENSING CBOR+base32/`license.dat` DPAPI vs 07_SEC base64url | `license.lic` = `LRL1.<b64url(JCS payload)>.<b64url(sig)>`, không mã hóa, `verify_strict`, KeyRing theo `kid` (≥ 2 khóa) |
| DEC-136 | Payload mang name/`email_sha256` (07_SEC §5) | Payload chỉ gồm `{v,lid,kid,edition,features,max_major,seats,issued}`; liên kết email↔`lid` chỉ nằm trong sổ cấp phát offline |
| DEC-137 | Dùng thử 14 vs 14–30 ngày; sau hết hạn | Sau hết hạn: 14 ngày đủ tính năng; ngày bắt đầu lưu trong tệp + HKCU có HMAC (khóa DPAPI), tua đồng hồ > 48 h bị bỏ qua; hết hạn không bao giờ khóa mở/sửa/sidecar, chỉ `ExportPolicy` (theo Q-20) |
| DEC-138 | `machine_hash` MachineGuid+CPU id vs HMAC(GUID+salt) | `base32(HMAC-SHA256("literaw-act-v1"‖lid, MachineGuid))[..26]`; không dùng CPU id/MAC |
| DEC-139 | Khóa ký kích hoạt không thể nằm trong Worker; `lic_activate_online{orderId,email}` | Khóa kích hoạt riêng (`akid`) là secret của Worker; khóa cấp phát chỉ offline/HSM; Worker xác minh chữ ký license, tạo hàng khi cần; `lic_activate_online` không nhận tham số |
| DEC-140 | TC-INT-UPD-009 "grace N ngày" vs ADR-010 | Không bắt buộc kiểm tra lại, không grace; license + token hợp lệ offline vô hạn; CRL ký tùy chọn ≤ 1 lần/30 ngày theo lịch kiểm tra cập nhật; bị thu hồi = `trial_expired` (Q-20) |
| DEC-141 | Hostname `.app` (07_SEC) vs `.vn` (04_INFRA) | Mở rộng DEC-029: `var.domain` + hostname mặc định `dl`, `models`, `updates`, `api`, `t`; allowlist của app lấy từ `config/<env>.toml` |
| DEC-142 | Môi trường dev/prod vs dev/beta/prod vs workspace staging | Terraform root `bootstrap`, `dev`, `staging`, `prod` (mỗi môi trường một thư mục); kênh beta nằm trong stack prod |
| DEC-143 | Terraform CI chưa định nghĩa; `>=1.9` vs `use_lockfile` | Workflow `infra.yml`: kiểm tĩnh (fmt/validate/tflint/trivy) không secret; plan trên PR bằng token chỉ đọc; apply thủ công, người duyệt ≠ người chạy + hash plan; kiểm drift hằng tuần; Terraform `~> 1.10` |
| DEC-144 | Đồng ý lúc chạy lần đầu (05_OBS) vs lúc crash đầu tiên (07_SEC); U07 đúng 4 bước | Hộp thoại riêng tư tách rời sau khi wizard U07 đóng, hai công tắc đều tắt, mặc định "Để sau"; nhật ký đồng ý cục bộ; tăng major chính sách → reset về tắt; thông báo crash liên kết tới cài đặt |
| DEC-145 | ID telemetry cố định UUID vs `install_id` xoay 90 ngày | `telemetry_id` UUIDv4 riêng, xoay 90 ngày, đặt lại được; không liên kết với `lid`/`machine_hash`/salt; báo cáo crash không mang ID |
| DEC-146 | Lưu giữ 90 ngày (07_SEC) vs 13 tháng (02_PRIVACY) | Crash 90 ngày; sự kiện thô 90 ngày; tổng hợp không định danh ≤ 13 tháng (Legal xác nhận, Q-21) |
| DEC-147 | Telemetry dựa vào lọc regex | Danh mục sự kiện đóng, chỉ enum/bucket, không chuỗi tự do + `PiiGuard` chặn cả lô; công tắc telemetry ẩn cho tới khi có endpoint (Q-21) |
| DEC-148 | Crate `sentry` bật tích hợp mặc định (05_OBS) | Chỉ dùng transport của sentry (`default-features=false`, `send_default_pii=false`, không `user`); gửi artefact F06; minidump chỉ khi người dùng tích chọn; ≤ 5 MB |
| DEC-149 | Vị trí notices; công cụ SBOM | `tools/notices` (Rust) gộp Cargo/npm/`THIRD_PARTY.toml`/`models.lock.json`; `THIRD_PARTY_NOTICES.md` ở gốc được sinh + kiểm drift; installer `licenses/` html/txt/json; SBOM CycloneDX 1.6 JSON tất định |

## Đợt 7 (áp CHG-001…009)
| ID | Mâu thuẫn | Quyết định |
|---|---|---|
| DEC-151 | Vị trí `face_ref`: P13 `sidecar.schema.json`/REQ-P13-28, M01, M04 `mask-format.md`, 06_DATA_MODEL đặt trong `ai`; R01 cho phép cả trong `mask.ai` lẫn cấp layer; R02–R06, M03 `ipc-face.md` đặt ở cấp layer | **`face_ref` luôn ở cấp object sở hữu (mask trong `masks[]` hoặc layer trong `retouch.layers[]`), anh em với `ai`, không bao giờ lồng trong `ai`.** Bắt buộc khi `ai.task = face_parts`, cấm khi `ai.task ∈ {person, subject, sky}`; layer gắn mặt không có `ai` (R04/R05) tự bắt buộc trong schema của nó. Lý do: mặt là thuộc tính của lớp chỉnh (liquify/mắt không có mask AI), không của model. `migrate_v1_to_v2` đặt `legacy:k` ở cấp mask/layer. Sửa P13 (schema `ai_owner`, `sidecar_types.rs`, REQ-P13-28/-34, `migrations.md`), M01 (schema + `mask_types.rs`, `mask_at` nhận `face_ref`), M04 `mask-format.md` §6, R01 schema, 06_DATA_MODEL |
| DEC-152 | Thứ tự pyramid vs denoise: CHG-005/P02/P11 `N04 → N04N → N04R → [pyramid]` vs P09 `N04 → [pyramid L] → N04N(L)` | **Pyramid dựng ngay sau N04 (gồm giai đoạn H); N04N và N04R là node theo level, chạy ở level L của request** (cache high theo level): N04N dùng mô hình nhiễu `σ_L` (REQ-P09-06), N04R dùng vá L0 thu nhỏ hoặc tính ở level (REQ-M06-13). Đổi denoise/heal không dựng lại pyramid, kéo slider denoise không phải NR toàn khung 24–61MP; export (L0/tile) không đổi. Topo: `N04 → [pyramid] → N04N(L) → N04R(L) → N05`. Sửa P02 (AC-P02-07, `path-to-node.md`, plan rủi ro), P11 §2, P09 plan §2 |
| DEC-153 | 03_COLOR_SCIENCE ghi working space ProPhoto D50 + "cấu hình ẩn `work_space`" | Theo DEC-019/REQ-P04-01/CHG-009: **linear Rec.2020 D65 cố định, không cấu hình ở 1.0**; ProPhoto ghi là phương án bị loại; sơ đồ §1 sửa nhãn |
| DEC-154 | `messageKey` lỗi: 05_API_CONTRACTS/01_ARCHITECTURE `error.*` vs F04/U08/F05 `common.error.*` | Tái khẳng định DEC-011: **`common.error.` + snake(code bỏ `E_`)** (khớp `locales/vi.json` nhóm `common.error` và F04 `error-codes.json`; key cũ ánh xạ qua `legacy_key`). Sửa 05_API_CONTRACTS §2 (26 key), 01_ARCHITECTURE §IPC, M05 plan (`e_ai_failed` → `ai_failed`) |
| DEC-155 | U02 Q-U02-03 (rating −1..5 vs 0..5) | Đóng: CHG-004 đã chốt P13 `rating` 0..5 + `flag` riêng; −1 migrate thành `0` + `reject` |
| DEC-156 | CHG-006 nói "A05 (DEC-070) gộp vào CHG-001" nhưng CHG-001/P02 chỉ có A01–A04; M05 Q5 mở | **Định nghĩa A05 SceneSegmentation trực tiếp trong P02** (REQ-P02-23, bảng nút phụ, `path-to-node.md`, `graph_types.rs`): input A01 (+ A02), không có section develop, key theo `options_hash`/`faceset_hash?` + DEC-033, chạy nền như A01–A03, output `MaskSet` `person/subject/sky` qua A04; thuật toán thuộc M05 (REQ-M05-07). Sửa tham chiếu trong CHG-006; đóng M05 Q5 |
| DEC-157 | REQ-P02-37 giao P05 bản H "nhanh" cho `interactive`, P05 không có (Q-P05-18) | **Không có bản H nhanh**: một bản `opposed` cho mọi Quality. `hl_reconstruct` là enum (không kéo liên tục) và N04 được cache trước pyramid nên chỉ tính lại khi đổi chế độ; bản nhanh chỉ thêm rủi ro preview ≠ export. REQ-P02-37 viết lại (giữ ID), AC-P02-22 sửa; đóng Q-P05-18, P05 không thêm REQ |
| DEC-158 | `max_parse_faces` mặc định 8 (P02) lấy từ M04 khi M04 Q11 còn mở | **Giữ mặc định 8, khoảng 1..16**: 8 ROI mặt lớn nhất; mặt thứ 9+ vẫn có mask từ lượt toàn ảnh + polygon landmark; người dùng nâng tới 16 cho ảnh nhóm. Đóng M04 Q11 |
| DEC-159 | `lens.distortion` ánh xạ N02 trong `params.schema.json` nhưng N17 trong `path-to-node.md`/T-P02-08 | **N17** (CHG-005, P10: N02 chỉ vignetting; distortion + TCA trong một lần resample N17). Sửa `x-literaw.node` trong `params.schema.json` |
| DEC-160 | `heal`: P02 params v2 có envelope `heal`; P13 sidecar v3 có `heal` ở gốc với schema rời | **Phong bì `heal` chỉ định nghĩa ở P02 `params/2`** (`ops` ≤ 1000, op theo M06 `heal.schema.json`); sidecar **v3** lưu `heal` (cùng `masks`, `retouch`) ở gốc tài liệu, không lồng trong `params`, và `$ref` `params/2.json#/properties/heal` (cả trong snapshot). Không bump params (v2) vì đã gồm `heal`. Sửa P13 schema + REQ-P13-03/-36, P02 spec §contracts + schema note, 06_DATA_MODEL ví dụ (sidecar/3, `heal.ops[]`, map `HealInfo`) |
| DEC-161 | TC mới do áp CHG chưa có trong docs/08-qa | Đăng ký trong 02_UNIT §5b (PIPE-020…024, PARAM-007/008, SIDE-020…026, SHELL-016, LOG-011) và 03_INTEGRATION §6b (PIPE-020…023, IPC-013, EXP-010/011, LIB-010). TC-UNIT-I18N-017 không tồn tại trong spec nào (F05 dừng ở 016) nên không đăng ký. TC cũ khác của spec (~920) vẫn chỉ ở `verification.md` từng spec (ngoài phạm vi đợt này) |
| DEC-162 | Kết quả spike T-F04-01 (`spike/f04-specta`, CHG-010): API `tauri-specta` rc.30 khác giả định SPEC-F04 | **GO** với phiên bản ghim `tauri = "2"` (2.13.1), `tauri-specta = "=2.0.0-rc.30"`, `specta = "=2.0.0-rc.29"`, `specta-typescript = "=0.0.16"`. (1) Đóng Q-F04-04: giữ tên event `dev://...` qua `#[tauri_specta(event_name = "...")]` tường minh. (2) `u64`/BigInt: `BigIntExportBehavior` đã gỡ, mặc định **default Fail**; cấm gọi `dangerously_cast_bigints_to_number()`. (3) Không dùng `#[specta::specta]` (E0255); đặt `pub` command trong `ipc::commands`. (4) Kênh nhị phân dùng newtype `Bin` (`IpcResponse` + `#[specta(type = Any)]`, top-level arg). (5) Tauri không bắt panic async → `ipc_guard` `catch_unwind` bắt buộc (T-F04-03). (6) Lỗi deserialize tham số là chuỗi thuần → TS wrapper map sang `IpcError` (`E_INVALID_ARG`). (7) `gen-contracts` cần `libwebkit2gtk-4.1-dev`, `libsoup-3.0-dev`, `libgtk-3-dev` trên Linux CI |
| DEC-163 | Kết quả spike T-F05-01 (`spike/f05-paraglide`, CHG-010): chọn thư viện i18n cho SPEC-F05 / ADR-008 | **Chọn A — Paraglide JS 3.5.1** (giữ ADR-008, không chuyển i18next) với `@inlang/plugin-icu1` (1.3.12) + bước flatten build-time từ `locales/*.json` lồng; **cấm** `@inlang/plugin-i18next` (gộp `_short`/`_long`); plugin cài qua npm có ghim phiên bản, trỏ cục bộ, **cấm** CDN; escape ICU 2 key `{name}_{seq:3}` (`export.file.naming.tooltip_long`, `batch.rename.pattern.tooltip_long`) ở T-F05-05; bundle tra động 45,5 KB gz vs i18next+ICU 66,3 KB gz |
| DEC-164 | REQ-P04-08 đòi giữ luminance ± 1% nhưng đường cong plan §3.4 chỉ nâng kênh (blue bão hòa (0,0,1): Y +98.8%) (CHG-011) | **Phương án A**: giữ đường cong §3.4; thay ngưỡng ± 1% bằng "không kênh nào giảm; bit-identical khi d ≤ t; mọi kênh ≥ 0 khi d ≤ L". Nén theo khoảng cách (như ACES RGC) không thể giữ luminance cho primary bão hòa; phương án B làm tối blue bão hòa và thành đen với màu Y ≤ 0; phương án C cần Imaging định nghĩa tập màu |
