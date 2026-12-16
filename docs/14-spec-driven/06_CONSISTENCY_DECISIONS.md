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
