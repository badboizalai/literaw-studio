# 01 — Làm rõ ý tưởng & chuẩn sản phẩm (Concept Clarity)

| Mục | Nội dung |
|---|---|
| Mục đích | Chốt **ý tưởng, khái niệm, và chuẩn đo được** trước khi viết spec/code. Mọi spec phải dẫn chiếu tài liệu này + `specs/constitution.md` |
| Chủ sở hữu | PO (A), PM + Tech Lead + Imaging (R) |
| Trạng thái | Draft v0.2 — 2026-12-16 · Cần PO ký duyệt (Gate G0) |
| Liên quan | `PROJECT_BRIEF.md`, `06-research/09_BEAUTY_STANDARDS_CONTEXT.md`, `12-concepts-standards/02_STANDARDS_CATALOG.md`, `13-open-source/*`, `14-spec-driven/*` |

---

## 1. Ý tưởng trong 1 trang (Product concept)

**Câu định vị:** *LiteRAW Studio là "phòng tối kỹ thuật số" nhẹ cho photographer Việt/Á: mở RAW, chọn ngữ cảnh chụp, nhận ngay một ảnh đẹp "chuẩn Á" có kiểm soát, rồi tinh chỉnh bằng công cụ được giải thích rõ ràng bằng tiếng Việt.*

**Vấn đề cốt lõi phải giải** (xếp theo ưu tiên):
1. **Nặng & đắt** → app nhẹ, mua đứt, offline.
2. **Phân mảnh công cụ** (LR → PS → plugin crack → app Trung) → một app làm trọn quy trình chân dung.
3. **"Đẹp" bị áp sai ngữ cảnh** (preset trend áp lên mọi ảnh, retouch quá tay) → *Context Profile* + *Beauty Guardrails*.
4. **Khó học** → tiếng Việt, tooltip 3 tầng, sổ hướng dẫn, 3 chế độ độ sâu.

**Không phải là:** một Photoshop thu nhỏ (không layer tự do, không vẽ/thiết kế, không compositing), không phải app mobile beauty filter, không phải DAM/catalog nặng.

### Quy trình người dùng chuẩn (Golden path)
```
Mở thư mục → Lọc/chấm sao (cull) → Chọn NGỮ CẢNH (vd. Kỷ yếu)
→ App áp: Profile máy + Auto tone + Preset gợi ý (Amount 70–100%) + Retouch mặc định theo ngữ cảnh
→ Người dùng tinh chỉnh (Cơ bản / Chuyên sâu) — guardrail cảnh báo nếu quá tay
→ Đồng bộ cho cả series (nhóm theo người) → Xuất
```
**Chuẩn thành công của golden path:** người mới (chưa dùng LR) làm xong 1 ảnh chân dung "đạt" (theo §4) trong **≤ 5 phút**, người có kinh nghiệm **≤ 90 giây**, batch 200 ảnh kỷ yếu **≤ 30 phút** thao tác (không tính thời gian máy xuất).

---

## 2. Từ điển khái niệm cốt lõi (phải dùng thống nhất trong code, UI, spec)

| Khái niệm | Định nghĩa trong dự án | Không nhầm với |
|---|---|---|
| **Develop** (Chỉnh sửa) | Biến đổi toàn cục từ dữ liệu RAW: WB, phơi sáng, tone, màu, chi tiết, quang học | Retouch |
| **Retouch** | Can thiệp cục bộ lên chủ thể người: da, khuyết điểm, mắt/răng/môi, hình dạng | Develop |
| **Scene-referred linear** | Dữ liệu ảnh tuyến tính theo ánh sáng thực, float, chưa tone-map. Mọi phép toán màu/phơi sáng diễn ra ở đây | Display-referred (sRGB đã gamma) |
| **Working space** | Không gian màu làm việc: **linear Rec.2020** (ADR-xxx chốt) | Output space (sRGB/P3/AdobeRGB) |
| **Profile** (Hồ sơ màu máy) | Ánh xạ màu cảm biến → working space + "look" nền (vd. giả lập Classic Chrome). Áp đầu pipeline | Preset |
| **LUT** | Bảng tra màu 3D `.cube` áp ở vị trí cố định trong pipeline | Preset |
| **Preset** | Tập **tham số** (JSON) cho các slider + LUT tuỳ chọn; có **Amount 0–200%** nội suy tham số | Profile, Context |
| **Look** | Phong cách thị giác có tên (Tone kem, Hàn pastel, Portra…) = Profile + Preset (+ Effects) | |
| **Context Profile** (Ngữ cảnh) | Bộ **mặc định + giới hạn** theo tình huống chụp (15 ngữ cảnh: cưới, kỷ yếu, CCCD…): look gợi ý, mức retouch 0–3, smoothing %, liquify tối đa, grain, guardrail bật/tắt | Preset |
| **Retouch level 0–3** | 0 không động da · 1 nhẹ · 2 vừa · 3 cao (ảnh viện/beauty) — định nghĩa đo được ở §4 | |
| **Guardrail** | Cảnh báo **không chặn** khi vượt ngưỡng chất lượng (G-01..G-11) | Lỗi/validation |
| **Mask** | Bản đồ trọng số 0..1 giới hạn vùng tác động (brush, gradient, range, AI) | Layer |
| **Adjustment layer** | Một nhóm tham số + mask, tối đa N lớp, không có pixel tự do (trừ lớp heal/clone) | Layer Photoshop |
| **Sidecar** | File `.literaw.json` cạnh ảnh lưu toàn bộ edit, có version & migration | Catalog |
| **Non-destructive** | Không bao giờ ghi đè file gốc; mọi edit có thể undo/tái tạo từ sidecar | |
| **Preview vs Export** | Preview: độ phân giải màn hình, ưu tiên tốc độ; Export: full-res, tile-based, ưu tiên chất lượng. **Kết quả phải tương đương** (ΔE00 p95 ≤ 1.0 tại cùng kích thước) | |
| **Golden image** | Ảnh tham chiếu đã được duyệt; là **spec thực thi được** cho pipeline | |

---

## 3. Mô hình chất lượng sản phẩm (dựa ISO/IEC 25010, rút gọn)

| Đặc tính | Ý nghĩa với LiteRAW | Chuẩn đo (ngưỡng release 1.0) |
|---|---|---|
| Hiệu năng | Nhẹ, mượt | RAM idle < 400 MB; mở RAW 24MP preview < 1.5 s (61MP < 2.5 s); slider p95 ≤ 33 ms (GPU tầm trung), ≤ 60 ms (iGPU); khởi động < 3 s |
| Chính xác màu | Màu tin cậy | ColorChecker sau profile: ΔE00 trung bình ≤ 3, max ≤ 6; CPU vs GPU path ΔE00 p95 ≤ 0.5; preview vs export p95 ≤ 1.0 |
| Thẩm mỹ (riêng dự án) | "Đẹp chuẩn Á theo ngữ cảnh" | §4 Beauty Quality Model |
| Khả dụng | Dễ dùng | SUS ≥ 75; 100% control có tooltip ngắn+dài vi/en; golden path ≤ 5 phút người mới |
| Tin cậy | Không mất dữ liệu | 0 trường hợp ghi đè gốc; autosave sidecar ≤ 2 s sau thao tác; crash-free sessions ≥ 99.5% |
| Tương thích | Nhiều máy/RAW | 7 hãng RAW, ≥ 95% file trong bộ test mở được; DX12 GPU Intel/AMD/NVIDIA |
| Bảo mật & riêng tư | Ảnh không rời máy | 0 upload ảnh/khuôn mặt; telemetry opt-in; update ký số |
| Bảo trì | Team nhỏ + AI agent làm được | Coverage core ≥ 80% dòng, toán màu ≥ 90%; mọi FR truy vết spec→test |
| Pháp lý | Sạch license | cargo-deny xanh; 100% model qua license gate (trọng số **và** dataset) |

---

## 4. Beauty Quality Model — biến "đẹp" thành chuẩn đo được

> "Đẹp" = **phù hợp ngữ cảnh** × **tự nhiên** × **hấp dẫn** × **trung thực đủ mức** × **nhất quán series**. Không có một chuẩn đẹp chung — chỉ có chuẩn theo **ngữ cảnh** (15 Context Profiles). Chi tiết nguồn: `06-research/09_BEAUTY_STANDARDS_CONTEXT.md`.

### 4.1 Năm trục và chỉ số đo
| Trục | Câu hỏi | Chỉ số máy đo được (tự động) | Đo bởi người |
|---|---|---|---|
| **A. Phù hợp ngữ cảnh** | Ảnh có đúng mục đích (album cưới, CCCD, kỷ yếu)? | Tham số nằm trong khoảng của Context Profile | Panel chấm "phù hợp" 1–5 |
| **B. Tự nhiên** | Có giả, nhựa, méo không? | *Texture Retention Score* (TRS) = variance high-freq vùng má sau/trước; *Liquify displacement %* theo vùng (mắt, hàm, eo); độ cong đường thẳng nền | Panel "tự nhiên" 1–5 |
| **C. Màu da** | Da tươi, sạch, không vàng xỉn/không trắng bệch? | Hue Lab da 42–55° (tâm 48°), C* 18–28, lệch skin line ≤ ±12°, mặt–cổ ΔE ≤ 4, ΔL* ≤ +8 | Panel "da đẹp" 1–5 |
| **D. Trung thực** | Người trong ảnh còn nhận ra mình? | Tổng displacement landmark ≤ ngưỡng ngữ cảnh; face-embedding similarity trước/sau ≥ ngưỡng (đề xuất) | Hỏi chủ thể/khách |
| **E. Nhất quán series** | Cả album đồng đều? | Độ lệch WB/exposure giữa ảnh cùng nhóm người; hue da std ≤ 3° | Panel "đồng đều" |

### 4.2 Retouch level — định nghĩa đo được (mặc định, hiệu chỉnh ở beta)
| Level | Tên | TRS tối thiểu | Blemish | Smoothing | Liquify mặt tối đa | Ngữ cảnh điển hình |
|---|---|---|---|---|---|---|
| 0 | Không | 1.00 | không | 0% | 0% | Đường phố, sản phẩm, CCCD |
| 1 | Nhẹ | ≥ 0.75 | mụn tạm thời | ≤ 20% | ≤ 2% | Kỷ yếu, nam, người lớn tuổi, sơ sinh |
| 2 | Vừa | ≥ 0.55 | + thâm, đốm | ≤ 35% | ≤ 4% | Cưới phóng sự, áo dài, editorial |
| 3 | Cao | ≥ 0.40 | + nếp nhăn nhẹ, đều màu | ≤ 50% | ≤ 5% | Ảnh viện, pre-wedding, beauty ad |
Guardrail G-01 khi TRS < ngưỡng×0.9; G-02 khi TRS < 0.15.

### 4.3 Giao thức đánh giá "đẹp" (Beauty Acceptance Protocol — BAP)
Dùng để **chấp nhận preset, context profile, thuật toán retouch** (không chỉ "dev thấy đẹp"):
1. **Bộ ảnh:** ≥ 60 ảnh chân dung RAW có model release; phân bố Monk Skin Tone 3–8, nam/nữ, 18–70 tuổi, 6 ngữ cảnh chính; + 20 ảnh không phải người.
2. **Biến thể:** gốc (auto tone) · LiteRAW mặc định ngữ cảnh · LiteRAW "quá tay" (×1.5) · tham chiếu (retoucher chuyên nghiệp làm bằng LR+PS).
3. **Panel:** ≥ 30 người xem Việt (≥ 10 photographer, ≥ 10 khách hàng phổ thông, ≥ 5 người 40+), xem ngẫu nhiên, mù, màn hình đã hiệu chuẩn sRGB.
4. **Chấm:** 5 câu Likert (phù hợp, tự nhiên, da đẹp, nhận ra người, muốn đăng/in) + chọn cặp (pairwise).
5. **Tiêu chí đạt:** "mặc định ngữ cảnh" ≥ tham chiếu − 0.3 điểm ở trục tự nhiên & da; thắng "quá tay" ≥ 70% cặp; không nhóm tông da nào thấp hơn trung bình > 0.5 điểm (**kiểm tra thiên lệch tông da**).
6. **Kết quả** cập nhật `context_profiles.json` + ngưỡng guardrail; lưu báo cáo `verification.md` của spec tương ứng.

### 4.4 Chuẩn "trend preset" được đưa vào sản phẩm
Một preset trend chỉ được phát hành khi: (1) có **nguồn** (link/ảnh mẫu) hoặc ghi rõ "nội bộ"; (2) gắn `context` + `avoid_context`; (3) có `skin_protect` và qua BAP rút gọn (≥ 10 người, 10 ảnh); (4) Amount mặc định ≤ 100; (5) tên vi/en + mô tả tooltip; (6) license của LUT/tài sản kèm theo hợp lệ.

---

## 5. Nguyên tắc quyết định (Decision principles — xếp theo thứ tự ưu tiên khi xung đột)
1. **Không mất ảnh / không phá ảnh gốc** > mọi thứ khác.
2. **Pháp lý & riêng tư** (license sạch, ảnh không rời máy).
3. **Tự nhiên trước, đẹp sau** — mặc định nhẹ tay; người dùng chủ động tăng.
4. **Nhanh trên máy yếu** — tính năng không đạt budget hiệu năng thì để sau hoặc làm "tuỳ chọn".
5. **Giải thích được** — mọi control có tooltip; mọi tự động có thể xem/giảm (Amount).
6. **Chuẩn mở** — đọc .xmp/.cube/DNG/ICC; xuất sidecar JSON có schema công khai.
7. **Đơn giản hơn LR** — một tính năng mới phải thay thế/hợp nhất được thao tác cũ, không chỉ cộng thêm nút.

---

## 6. Phạm vi chốt cho 1.0 (MoSCoW tóm tắt)
- **Must:** RAW 7 hãng; develop đầy đủ; mask brush/gradient/range + AI subject/sky/person/face parts; heal/clone/remove; retouch da 4 mode + blemish + mắt/răng/môi; liquify mặt; preset + Amount + import .xmp/.cube; 15 context profiles + 11 guardrails; grain/vignette/glow/halation; batch/sync; export JPEG/TIFF/PNG; vi/en; tooltip + guide; license offline; auto-update; installer ký.
- **Should:** nhóm theo người (face clustering), light rays/light leak, lens blur, AI denoise, HEIF/AVIF export, C2PA metadata tuỳ chọn.
- **Could:** body reshape, makeup AI, tether, HDR/pano.
- **Won't (1.0):** macOS, cloud sync, layer pixel tự do, tiếng Trung UI, marketplace.

## 7. Câu hỏi mở cần PO quyết (Gate G0)
| ID | Câu hỏi | Đề xuất |
|---|---|---|
| Q-01 | Working space: linear Rec.2020 hay ProPhoto? | Rec.2020 linear (GPU-friendly, đủ rộng) |
| Q-02 | Có hỗ trợ đọc *catalog* Lightroom (.lrcat) để chuyển đổi? | Không 1.0; chỉ .xmp sidecar/preset |
| Q-03 | Có ghi metadata "đã chỉnh bằng AI" (C2PA) mặc định? | Tuỳ chọn, mặc định tắt; bật mặc định cho ngữ cảnh quảng cáo |
| Q-04 | Giá & mô hình: mua đứt + preset pack, hay có gói năm cho cập nhật lớn? | Mua đứt 1.x + nâng cấp trả phí 2.0 |
| Q-05 | Hỗ trợ GPU không DX12 (máy rất cũ)? | Không; CPU fallback chỉ cho AI, preview tối thiểu |
| Q-06 | Ngưỡng khởi động: 3 s (NFR-009) hay 2,5 s (PERF-08)? | 3 s cold, 2,5 s warm |
| Q-07 | Ảnh Fuji X-Trans nén ≥ 40 MP mở chậm (đo F01: unpack 1,6–2,4 s) — chấp nhận ngưỡng riêng? | Ngưỡng riêng ≤ 3,0 s p95 cho ảnh đầy đủ; ảnh preview nhúng hiện ≤ 300 ms |
| Q-08 | FR-006 "preview nhúng lệch ≤ ΔE 3 so với render" khó đảm bảo (JPEG nhúng mang look máy ảnh) | Đổi thành chuyển cảnh mượt (crossfade) + báo cáo ΔE đo được |
| Q-09 | Mặc định xoá số serial máy ảnh khi export? (Legal) | Có (chính sách `allExceptGps` bỏ cả serial) |
| Q-10 | Phát hành 1.0 khi chỉ có Remove cổ điển (AI Remove chờ license, BLK-012)? | Có; AI Remove bổ sung qua cập nhật khi có model sạch |
| Q-11 | Preset "Da mật ong" (蜜糖肌, da rám ấm) có vào 1.0? | Có, nếu qua panel BAP — cân bằng với 3 preset làm sáng |
| Q-12 | Mask bầu trời 1.0 dùng thuật toán cổ điển (chất lượng thấp hơn AI) có chấp nhận? | Có; model Track B ở v1.x |
| Q-13 | Bật rule G-12 (mắt/răng quá trắng) và G-13 (mất nhận dạng khi liquify) cho 1.0? | Có, mức cảnh báo vàng |
| Q-14 | Xử lý embedding khuôn mặt (dữ liệu sinh trắc, Luật 91/2025) của người trong ảnh: đồng ý trong app của nhiếp ảnh gia có đủ căn cứ? | Đủ khi kèm điều khoản chính sách riêng tư + hướng dẫn xin đồng ý khách; tính năng mặc định tắt, Legal duyệt |
| Q-15 | Phát hành 1.0 khi chưa có model face-embedding license thương mại (FR-137 Should)? | Có; "Nhóm theo người" ẩn sau cờ, bổ sung v1.x khi có model sạch |
| Q-16 | Body reshape (R07) phát hành v1.1 (spec map) hay v2 (SRS)? Có tắt ở ngữ cảnh kỷ yếu/khi chưa có pose model sạch? | v1.1, Could, chỉ chế độ Chuyên sâu, guides tay; Legal rà soát gắn nhãn ảnh chỉnh dáng VN |
| Q-17 | Lens blur (L05) v1.1/Should (spec map) hay v2/W (SRS)? Phát hành chỉ với độ sâu từ mask nếu model độ sâu vẫn YELLOW? | v1.1 với nguồn `layers`; `ai_depth` khi Legal duyệt |
| Q-18 | Ký mã: Azure Trusted Signing (rẻ, cần pháp nhân đủ điều kiện) hay chứng chỉ OV/EV trên Azure Key Vault HSM? | Thử Trusted Signing trước; không đủ điều kiện → OV/EV trên Key Vault (phụ thuộc BLK-003/004) |
| Q-19 | Đưa rollback cục bộ 1 phiên bản (FR-190, Could/v1) vào 1.0? | Có — NFR-067 yêu cầu rollback ≤ 1 phiên bản; lưu tối đa 1 installer (~80 MB) |
| Q-20 | Hết dùng thử: watermark, giới hạn độ phân giải, hay cả hai? Bị thu hồi = `trial_expired`? | Chỉ watermark nhẹ; thu hồi = `trial_expired`; không bao giờ khóa dữ liệu |
| Q-21 | Vị trí dữ liệu (Sentry US/EU, backend telemetry hay không có ở 1.0), hồ sơ chuyển dữ liệu xuyên biên giới + DPIA theo Luật 91/2025 + NĐ 356/2025 + Luật 116/2025, thời hạn lưu | Beta: chỉ báo cáo crash (Sentry, tester đã đồng ý), telemetry ẩn; Legal xác nhận DEC-146 |
| Q-22 | Giao key GA: webhook thanh toán hay thủ công qua license-issuer? | Beta/GA sớm thủ công; webhook ở v1.x |

### 7.1 Kết luận Gate G0 (2026-12-17)
PO ủy quyền chọn phương án tốt nhất: **Q-01…Q-22 chốt theo cột "Đề xuất"** ở bảng trên.
- Phần pháp lý của Q-09, Q-14, Q-16, Q-17, Q-21 vẫn **chờ Legal xác nhận bằng văn bản** (BLK-011, RISK-018); tính năng liên quan giữ mặc định tắt / sau cờ cho tới khi có xác nhận.
- Q-04 (giá) và Q-18 (ký mã) là quyết định kinh doanh/hạ tầng; Q-18 phụ thuộc BLK-003/004.
- Hệ quả cần cập nhật tài liệu: NFR-009/PERF-08 (Q-06), FR-006 (Q-08), FR-106/107/116 sang v1.1 (Q-16/17, DEC-115/120), Q-07 ngưỡng X-Trans vào NFR hiệu năng.
- Ghi kèm: FR-136 gộp vào SPEC-U08 (DEC-150); REQ-P13-40 (đề xuất) của CHG-006 giữ cách hiểu theo REQ-L04-10 (profile bị xóa → `none`, giữ id, log `warn`).

