---
id: SPEC-M06
title: "Heal / Clone (chọn nguồn tự động + Poisson) và Xóa vật thể: cổ điển (exemplar đa tỉ lệ kiểu PatchMatch) + AI lớp LaMa (chặn bởi license dataset); node N04R (CHG-006), cache vá, tất định, golden + đánh giá người"
status: Draft            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
owner: Imaging Lead (A/R — heal/clone/cổ điển) · AI/Retouch Engineer (R — inpaint AI) · Tech Lead (C — node/cache/tile) · Legal (C — license dataset, FTO) · QA (C — golden, đánh giá người) · PO (C — phạm vi Xóa AI ở 1.0)
refs:
  fr: [FR-073, FR-074, FR-075, FR-076, FR-077, FR-090]
  us: [US-061, US-062, US-060]
  nfr: [NFR-004, NFR-011, NFR-018, NFR-021, NFR-034, NFR-039, NFR-045, NFR-046]
  adr: [ADR-006, ADR-013]
  dec: [DEC-001, DEC-033, DEC-035, DEC-040, DEC-045, DEC-052, DEC-054]
  imp: [IMP-RET-004, IMP-RET-005, IMP-AI-008]
  risk: [RISK-004, RISK-005, RISK-008, RISK-018]
  blk: [BLK-002, BLK-007]
  depends: [SPEC-M01, SPEC-M02, SPEC-M04, SPEC-P02, SPEC-P10, SPEC-P11, SPEC-P13, SPEC-F03]
  consumers: [SPEC-R02, SPEC-U08]
---
# SPEC-M06 — Heal / Clone / Xóa vật thể

> Hiến chương 1 (offline), 2 (không phá hủy: mọi thao tác là tham số trong sidecar), 3.4 (tác vụ nặng ở worker, hủy được), 4.2 (CPU tham chiếu + golden), 7.3 (trước/sau, hoàn tác một chạm), 8.3 (model phải có license thương mại rõ ràng), 9 (clean-room: chỉ từ bài báo công khai), 12. Quyết định: **DEC-001** (3 license), **DEC-033** (kết quả AI cache theo (hash, model@version), IoU/độ khớp giữa provider), **DEC-035** (VRAM tuần tự), **DEC-040/RISK-018** (FTO thuật toán), **DEC-052** (fp32 mặc định), **DEC-054** (NR cổ điển sau N04, trước WB). Nguồn: `04-architecture/05_RETOUCH_ENGINE.md` §3 (inpaint 2 tầng, "giữ kết cấu"), `04_AI_SUBSYSTEM.md` §6 (LaMa ROI 512²), `13-open-source/02_AI_MODEL_LICENSE_MATRIX.md` §6 (Inpainting), `02_IMAGE_PIPELINE.md` N15 + §6.1 (heal/clone trong tile).

## 1. Bối cảnh & mục tiêu
Dọn bụi cảm biến, mụn, sợi tóc vương, vật thừa (người đi ngang, dây điện) là bước bắt buộc của retoucher ảnh viện (US-061) và photographer kỷ yếu (US-062). Spec này định nghĩa: (1) **Clone** (sao chép nguyên pixel từ nguồn); (2) **Heal** (sao chép kết cấu nguồn nhưng hòa sáng/màu với vùng quanh đích bằng phương trình Poisson — Pérez, Gangnet, Blake 2003), có **chọn nguồn tự động** tất định; (3) **Xóa vật thể** với hai engine: **cổ điển** (hoàn thiện ảnh dựa trên mẫu, đa tỉ lệ, tối ưu kiểu EM với tìm láng giềng gần ngẫu nhiên — Wexler, Shechtman, Irani 2007; Barnes et al. 2009) luôn có sẵn, và **AI lớp LaMa** (Suvorov et al. 2022) chỉ khi qua cổng license. Kết quả là **tham số** trong sidecar (vị trí, hình dạng, nguồn đã chọn) + **vá đã tính** trong cache để render nhanh; xóa cache vẫn tái tạo được (cổ điển tất định; AI theo DEC-033).

**Phát hiện license chặn (BLOCKER):** mọi trọng số inpainting mạnh công khai đã khảo sát (LaMa big-lama, MI-GAN) có code/weights cho phép thương mại (Apache-2.0 / MIT) nhưng **huấn luyện trên Places2 (và FFHQ cho biến thể mặt)** — điều khoản dataset phi thương mại/nghiên cứu (chưa xác minh tại nguồn, ma trận license ghi "?") ⇒ **YELLOW**; theo chính sách §1 của ma trận (không dựa lập luận "privity"), **không ship** khi chưa có `approval` Legal bằng văn bản. Do đó engine cổ điển là đường phát hành bảo đảm của FR-075 ở 1.0; engine AI bật khi (a) Legal duyệt, hoặc (b) có model tự huấn luyện trên dữ liệu sở hữu (Track B).

## 2. Phạm vi
- **Trong phạm vi:**
  - Thao tác `heal`, `clone`, `remove` với hình dạng **chấm** (tròn) hoặc **nét cọ** (dùng mô hình nét `lrs1` của M01); feather, opacity; nguồn chọn tay (Alt+click / kéo handle nguồn) hoặc tự động.
  - Chọn nguồn tự động (vành 2–6× bán kính, chi phí SSD Oklab vùng biên + gradient, tránh vùng bảo vệ M04 và vùng đích khác), tất định.
  - Bộ giải Poisson (multigrid, CPU f64 tham chiếu, GPU f32), clone feather.
  - Xóa cổ điển (exemplar đa tỉ lệ, NNF ngẫu nhiên có seed, bỏ phiếu có trọng số) và xóa AI (ROI, biến đổi trung tính khả nghịch, suy luận, tinh chi tiết, ghép Poisson, khớp nhiễu).
  - Vị trí node (**N04R**, CHG-006: sau NR cổ điển, trước WB), cache vá theo ROI, chuỗi phụ thuộc giữa thao tác, preview ≈ export, tile.
  - Cổng license + hạ cấp cho engine AI; entry lock ứng viên (`dev_only`) + Track B.
  - IPC `heal_*`, History, sidecar section `heal`, Visualize Spots (FR-076, Could).
  - API engine dùng lại cho R02 (auto-heal blemish, FR-090) — R02 quyết định phát hiện/đề xuất.
- **Ngoài phạm vi (Out of scope):**
  - Phát hiện mụn/blemish tự động, giữ nốt ruồi (R02, BR-016); làm mịn da (R01).
  - Quét bụi cảm biến hàng loạt FR-077 (U08 — đồng bộ thao tác `heal` sang ảnh khác qua copy/paste settings; spec này chỉ bảo đảm toạ độ chuẩn hóa sao chép được).
  - Generative fill theo prompt văn bản, mở rộng khung (outpainting), xóa phản chiếu, xóa nền tự động.
  - Model YELLOW/RED trong bản phát hành khi chưa có approval (LaMa, MI-GAN, MAT, GFPGAN, CodeFormer…).
  - Vá trên video/batch.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-M06-01 | Ubiquitous | Hệ thống SHALL biểu diễn thao tác là `HealOp{id, mode: heal\|clone\|remove, shape: spot{c, r} \| stroke{strokes[]}, feather, opacity, enabled, source?: {offset:[dx,dy], picked: auto\|manual}, engine?: auto\|classic\|ai, seed}` theo `contracts/heal.schema.json`, lưu trong section `heal.ops[]` (≤ 1 000 thao tác/ảnh), toạ độ khung O chuẩn hóa và bán kính đơn vị ℓ như REQ-M01-02. | FR-073, FR-074, FR-075, 06_DATA_MODEL §1 |
| REQ-M06-02 | Ubiquitous | Thao tác heal/clone/remove SHALL được áp tại node **N04R** (CHG-006, REQ-P02-40/-41 — sau N04N NR cổ điển của DEC-054/CHG-005, trước WB N05) trên camera RGB tuyến tính, tuần tự theo thứ tự `ops[]` (thao tác sau đọc ảnh đã qua thao tác trước); vùng đích/nguồn SHALL được ánh xạ khung O→S bằng `GeomMap` (REQ-P10-15); kết quả SHALL không phụ thuộc tham số từ N05 trở về sau. | 02_IMAGE_PIPELINE N15 (thay đổi), REQ-P10-15, DEC-054 |
| REQ-M06-03 | Event | WHEN tạo thao tác `heal`/`clone` không có nguồn tay, hệ thống SHALL chọn `offset` tự động: ứng viên = 24 hướng × 5 bán kính đều trong [2r, 6r] + 32 ứng viên ngẫu nhiên (ChaCha8, seed = `blake3(op.id)`), chi phí `E = SSD_Oklab(vành ngoài rộng 0,25r giữa đích và nguồn) + 0,5·SSD(∇L) + λ_var·|σ²_nguồn − σ²_vành|`, loại ứng viên có vùng nguồn ra ngoài ảnh, giao vùng đích của thao tác khác, hoặc giao vùng bảo vệ (`protect` của M04 khi có) ; chọn argmin, hòa → ứng viên có chỉ số nhỏ hơn; `offset` SHALL được lưu vào sidecar (không tìm lại khi mở lại). | FR-073, 05_RETOUCH §3, BR-016 |
| REQ-M06-04 | Ubiquitous | `clone` SHALL cho `O(p) = I(p) + α(p)·(I(p + v) − I(p))` với `v` = offset (đơn vị pixel ở level đang tính) và `α` = profile feather của hình dạng (như dab M01 REQ-M01-08) × opacity. | FR-074 |
| REQ-M06-05 | Ubiquitous | `heal` SHALL giải `Δf = Δg` trên miền Ω = {α > 0,01} với `g(p) = I(p + v)` và điều kiện biên Dirichlet `f = I` trên ∂Ω (tương đương `f = g + h`, h điều hòa nội suy hiệu `I − g` trên biên), từng kênh, rồi `O = I + α·(f − I)`; bộ giải SHALL là multigrid (V-cycle, Gauss–Seidel đỏ-đen) tới phần dư tương đối ≤ 1e-4, CPU f64 tham chiếu, GPU f32 khớp CPU ≤ 1e-3 (tương đối, trong Ω). | FR-073, Pérez et al. 2003 |
| REQ-M06-06 | Event | WHEN thao tác `remove` dùng engine `classic`, hệ thống SHALL hoàn thiện vùng đích bằng exemplar đa tỉ lệ: pyramid tới khi bán kính nội tiếp lỗ ≤ 3 px ở mức thô nhất; patch 7×7; ở mỗi mức lặp EM (10 vòng ở mức thô nhất, giảm tuyến tính tới 4 ở mức mịn nhất), mỗi vòng cập nhật NNF bằng lan truyền + tìm ngẫu nhiên (4 lượt, thứ tự quét xen kẽ, RNG seed `blake3(op.id ‖ level ‖ iter)`) rồi bỏ phiếu trung bình có trọng số `exp(−d/(2σ_d²))·γ^(−dist_biên)` (γ = 1,3); vùng nguồn = ROI (bbox lỗ giãn max(64 px, 2× kích thước lỗ)) trừ mọi lỗ và vùng bảo vệ; kết quả SHALL bit-identical bất kể số luồng. | FR-075, Wexler et al. 2007, Barnes et al. 2009 |
| REQ-M06-07 | Event | WHEN thao tác `remove` dùng engine `ai`, hệ thống SHALL: (1) giãn mask đích max(3 px, 1 %·S); (2) lấy ROI vuông cạnh `S = clamp(2·max(bbox), 256, …)` ở L0; (3) biến đổi ROI bằng **biến đổi trung tính khả nghịch** `T_n` (ma trận camera→sRGB tuyến tính của WB as-shot, chuẩn hóa phơi sáng để p99,9 của ROI ≤ 1, OETF sRGB, float không lượng tử); (4) nếu `S ≤ 1024` suy luận ở kích thước gốc (đệm phản chiếu lên bội số 8), ngược lại thu về 1024 rồi phóng bicubic và tinh chi tiết bằng 1–2 mức mịn nhất của engine cổ điển khởi tạo từ kết quả AI; (5) `T_n⁻¹` về camera RGB; (6) ghép bằng Poisson (biên = ảnh gốc ngoài mask giãn) để không lộ đường nối. | FR-075, IMP-AI-008, 04_AI §6 |
| REQ-M06-08 | Ubiquitous | Sau `remove` (cả hai engine), hệ thống SHALL khớp nhiễu: ước lượng σ mỗi kênh trên vành 8 px L0 ngoài mask giãn (`σ = 1,4826·median(|h|)/k_h`, h = high-pass Laplacian) và trong vùng lấp, cộng nhiễu Gauss phụ thuộc tín hiệu `N(0, max(0, σ_vành² − σ_lấp²)·μ_cục_bộ/μ_vành)` với seed `blake3(op.id)`, để vùng lấp không "phẳng" (05_RETOUCH §3 "giữ kết cấu"). | FR-075, FR-090 |
| REQ-M06-09 | Ubiquitous | Engine `ai` SHALL chỉ chạy model qua `ModelRegistry`/`LicenseGate` (M02); ở 1.0 mọi ứng viên LaMa/MI-GAN là `dev_only` YELLOW (`contracts/models.lock.m06.json`) cho tới khi có `approval` Legal cho **dataset**; `engine: auto` SHALL dùng `ai` nếu có model qua gate và vùng > 64×64 px L0, ngược lại `classic`. | Constitution 8.3, DEC-001, REQ-M02-02, BR-032 |
| REQ-M06-10 | State | WHILE engine `ai` không khả dụng (thiếu model, chưa đồng ý tải, gate từ chối, thu hồi), hệ thống SHALL dùng `classic` cho `engine: auto`; với `engine: ai` tường minh SHALL trả `E_MODEL_REQUIRED` (kèm dialog nếu model có trong lock) hoặc `E_AI_FAILED{reason:'license_gate'}`; vá AI đã cache SHALL vẫn render (REQ-M02-19). | REQ-M02-03, REQ-M02-06, REQ-M02-19 |
| REQ-M06-11 | State | WHILE một vá `remove` (hoặc heal L0 lớn) đang tính, hệ thống SHALL hiển thị ngay kết quả tạm (engine cổ điển ở level preview hiện tại, ≤ 150 ms Tier B) có chỉ báo "đang hoàn thiện", không chặn UI; job SHALL hủy được ≤ 200 ms và phát `job://progress{kind:'heal_remove'}`. | Constitution 3.4, REQ-M02-16 |
| REQ-M06-12 | Ubiquitous | Mỗi thao tác SHALL có vá kết quả (camera RGB RGBA16F trên ROI L0) cache với khóa `key_k = blake3(impl_version ‖ upstream_key(N00..NR) ‖ params_k ‖ key_j cho mọi j < k có ROI_j ∩ ROI_k ≠ ∅ ‖ model@version?)`; vá `ai` SHALL được lưu thêm trong `AiResultCache` (M02) với khóa đĩa không chứa `provider_class` (DEC-033); sửa thao tác k SHALL chỉ tính lại k và các thao tác sau có ROI giao. | DEC-033, REQ-M02-20, REQ-P02-12 |
| REQ-M06-13 | Ubiquitous | Preview SHALL dùng vá L0 thu nhỏ (box filter tuyến tính) khi đã có, hoặc vá tính trực tiếp ở level preview khi chưa; preview `settled` và export SHALL khớp trong ROI: SSIM ≥ 0,98 và ΔE00 p95 ≤ 1,0 (REQ-P11-18); export theo tile SHALL ghép vá từ cache L0 (không giới hạn bởi halo tile) và khớp toàn khung ΔE00 max ≤ 0,1. | NFR-039, REQ-P11-17, REQ-P11-18 |
| REQ-M06-14 | Ubiquitous | Kết quả SHALL tất định: heal/clone/remove cổ điển CPU bit-identical giữa các lần chạy và số luồng; GPU vs CPU cho heal/clone ΔE00 max ≤ 0,5 trong ROI; vá `ai` giữa provider SHALL đạt SSIM ≥ 0,98 và ΔE00 p95 ≤ 1,0 trong vùng lấp so với CPU fp32 (DEC-033 mở rộng cho ảnh). | NFR-034, DEC-033, DEC-052 |
| REQ-M06-15 | Event | WHEN người dùng kéo handle nguồn/đích hoặc đổi bán kính của heal/clone, hệ thống SHALL cập nhật preview ≤ 33 ms p95 (Tier B, r ≤ 100 px L0) bằng tính ở level preview, rồi tính vá L0 nền sau khi thả; kéo liên tục SHALL gộp thành 1 entry History (`coalesce_key = heal:<id>`). | NFR-004, FR-074, REQ-P13-18 |
| REQ-M06-16 | Unwanted | IF tham số sai (bán kính ≤ 0 hoặc > 0,25 ℓ, vùng `remove` có bbox > 25 % diện tích ảnh, vượt 1 000 thao tác, offset đưa nguồn ra ngoài ảnh với thao tác tay, payload nét vượt ngân sách M01) THEN hệ thống SHALL từ chối nguyên tử `E_INVALID_ARG{path, reason, max?}`; UI gợi ý chia vùng lớn thành nhiều lần. | Constitution 12.1, REQ-M01-18 |
| REQ-M06-17 | Optional | WHERE Visualize Spots bật (phím Y), hệ thống SHALL hiển thị bản đồ chi tiết `V = smoothstep(t, t + 0,1, |L − blur_σ(L)|/σ_n)` (σ = 2 px L0, ngưỡng t chỉnh 0–1 bằng thanh trượt) đen/trắng ở preview, không ảnh hưởng export. | FR-076 |
| REQ-M06-18 | Ubiquitous | `literaw-retouch::heal` SHALL phơi API `HealEngine::{pick_source, clone, heal, remove_classic, remove_ai}` thuần (không IPC) để R02 dùng cho auto-heal blemish (FR-090) với cùng tính tất định và ngân sách. | FR-090, IMP-RET-005 |
| REQ-M06-19 | Ubiquitous | Mọi thao tác SHALL có trước/sau (phím `\` của Develop) và hoàn tác một chạm; History: tạo = `common.history.retouch_apply` (1 entry/thao tác, 1 entry/nét remove); bật/tắt từng thao tác và "Xóa mọi thao tác heal" là 1 entry. | Constitution 7.3, REQ-P13-17 |
| REQ-M06-20 | Ubiquitous | Ảnh, vá và tensor SHALL chỉ tồn tại cục bộ (RAM/GPU/cache); không log toạ độ/đường dẫn đầy đủ; không gửi mạng/telemetry. | Constitution 1.3–1.4, REQ-M02-17, NFR-046 |
| REQ-M06-21 | Ubiquitous | Mọi control M06 SHALL có `ToolKey` 4 trường (`retouch.heal.{spot, clone, remove_ai, sample_source}` + key mới §6), tooltip ≤ 80 ký tự, phím H/C/R, Alt+click chọn nguồn, `[`/`]` kích thước; handle nguồn/đích điều khiển được bằng bàn phím và có nhãn trình đọc màn hình. | Constitution 5, 6, 11, DEC-007, DEC-010 |
| REQ-M06-22 | Ubiquitous | Chất lượng SHALL đạt bảng §5: heal/clone/remove trên bộ lỗ tổng hợp có ground truth (PSNR/SSIM vùng) và đánh giá người mù (3 retoucher, 60 ca) — `remove` mỗi engine chỉ được bật mặc định khi đạt ngưỡng đánh giá người. | FR-073, FR-075, IMP-RET-004 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-M06-01** (REQ-M06-01, REQ-M06-16, REQ-M06-19)
  - Given ảnh có 1 000 thao tác, When thêm thao tác, Then `E_INVALID_ARG{max:1000}`; Given vùng remove 30 % ảnh, Then `region_too_large`; Given 3 chấm heal, When `dev_undo`, Then còn 2; sidecar round-trip bit-identical; trước/sau hiển thị ảnh chưa heal.
  - Kiểm chứng: TC-UNIT-HEAL-001, TC-INT-HEAL-001
- **AC-M06-02** (REQ-M06-02, REQ-M06-12)
  - Given ảnh có 20 chấm heal đã tính, When kéo exposure/WB/HSL/curve/mask cục bộ 50 lần, Then span tính vá = 0 (cache hit); When đổi NR cổ điển (thượng nguồn), Then mọi vá tính lại; When sửa thao tác thứ 5, Then chỉ tính lại thao tác 5 và các thao tác sau có ROI giao (đếm span).
  - Kiểm chứng: TC-INT-HEAL-002
- **AC-M06-03** (REQ-M06-02)
  - Given ảnh orientation 8 + méo ống kính, When chấm clone tại toạ độ khung O, Then tâm vùng đích trong ảnh export lệch ≤ 0,5 px L0 so với vị trí kỳ vọng.
  - Kiểm chứng: TC-UNIT-HEAL-002
- **AC-M06-04** (REQ-M06-03)
  - Given ảnh tổng hợp nền kết cấu đều có 1 vết đốm tại tâm và một vùng "mắt" được đánh dấu `protect`, When spot heal không nguồn, Then nguồn nằm trong [2r, 6r], không giao `protect`/thao tác khác, cùng `op.id` → cùng offset trên mọi máy; Given nền có một sọc đậm, Then nguồn chọn có vành khớp (SSD ≤ 1,2 × tối ưu brute-force).
  - Kiểm chứng: TC-UNIT-HEAL-003
- **AC-M06-05** (REQ-M06-04, REQ-M06-05)
  - Given nguồn và đích biết trước, When clone, Then O khớp công thức ≤ 1e-6; When heal với nguồn là đích × 0,5 (cùng kết cấu, tối hơn), Then f khớp đích gốc trong Ω với sai số tương đối ≤ 1e-3 (Poisson khôi phục độ sáng); multigrid hội tụ ≤ 1e-4 trong ≤ 20 V-cycle; GPU vs CPU ≤ 1e-3.
  - Kiểm chứng: TC-UNIT-HEAL-004, TC-UNIT-HEAL-005
- **AC-M06-06** (REQ-M06-06, REQ-M06-14)
  - Given lỗ 200×200 px trên ảnh kết cấu lặp (gạch, cỏ) và 1 luồng vs 8 luồng, When remove classic, Then kết quả bit-identical; PSNR vùng lỗ so ground truth ≥ 24 dB trên bộ kết cấu; tỉ lệ patch nguồn bị dùng lại > 20 lần ≤ 5 % ("không lặp pattern rõ rệt").
  - Kiểm chứng: TC-UNIT-HEAL-006, TC-GOLD-HEAL-001
- **AC-M06-07** (REQ-M06-07, REQ-M06-08, REQ-M06-09)
  - Given build dev có model ứng viên `dev_only` và ảnh có vật 200×200 px, When remove `engine:ai`, Then `T_n⁻¹(T_n(x)) = x` ≤ 1e-5 ngoài vùng lấp, không lộ đường nối (ΔE00 p95 trên vành 4 px ≤ 1,5), σ nhiễu vùng lấp trong ±20 % σ vành; Given build release không có approval, Then engine `ai` không khả dụng và `auto` dùng `classic`.
  - Kiểm chứng: TC-INT-INPT-001, TC-INT-AI-004
- **AC-M06-08** (REQ-M06-10)
  - Given model thiếu, When `heal_add{mode:'remove', engine:'ai'}`, Then `E_MODEL_REQUIRED`; `engine:'auto'` → hoàn tất bằng classic; Given model bị thu hồi mà vá đã cache, Then ảnh vẫn render/export đúng vá cũ.
  - Kiểm chứng: TC-INT-INPT-002
- **AC-M06-09** (REQ-M06-11, REQ-M06-15)
  - Given Tier B 24MP, When kéo handle nguồn clone r = 80 px, Then p95 khung ≤ 33 ms; When vẽ nét remove 300×300 px, Then kết quả tạm ≤ 150 ms, vá cuối thay thế khi xong, hủy giữa chừng dừng ≤ 200 ms.
  - Kiểm chứng: TC-PERF-HEAL-001, TC-INT-HEAL-003
- **AC-M06-10** (REQ-M06-13)
  - Given 30 ảnh có heal/clone/remove, When so preview settled L2 và export thu nhỏ, Then SSIM trong ROI ≥ 0,98, ΔE00 p95 ≤ 1,0; export tile 512² vs 1024² vs toàn khung (61MP, vùng remove vắt qua biên tile) ΔE00 max ≤ 0,1.
  - Kiểm chứng: TC-GOLD-HEAL-002, TC-INT-HEAL-004
- **AC-M06-11** (REQ-M06-14)
  - Given cùng thao tác, When chạy CPU 2 lần, GPU dGPU/iGPU, Then CPU bit-identical; heal/clone GPU vs CPU ΔE00 max ≤ 0,5; vá ai DirectML vs CPU SSIM ≥ 0,98.
  - Kiểm chứng: TC-INT-HEAL-005
- **AC-M06-12** (REQ-M06-17)
  - Given ảnh có 10 đốm bụi tổng hợp, When bật Visualize Spots ngưỡng mặc định, Then ≥ 9 đốm hiện rõ (V ≥ 0,5) và ảnh export không đổi byte.
  - Kiểm chứng: TC-INT-HEAL-006
- **AC-M06-13** (REQ-M06-18)
  - Given R02 gọi `HealEngine::heal` với cùng input như IPC, Then kết quả bit-identical với đường IPC.
  - Kiểm chứng: TC-UNIT-HEAL-007
- **AC-M06-14** (REQ-M06-20)
  - Given proxy đếm mạng + log `trace`, When 50 thao tác (gồm remove ai ở dev), Then 0 byte mạng, log không chứa toạ độ/đường dẫn đầy đủ.
  - Kiểm chứng: TC-INT-HEAL-007
- **AC-M06-15** (REQ-M06-21)
  - Given UI vi/en, When chỉ dùng bàn phím: H, đặt chấm, Alt-chọn nguồn bằng phím, đổi bán kính, C, R, Then hoàn tất; mọi control có tooltip ≤ 80 ký tự.
  - Kiểm chứng: TC-E2E-HEAL-001
- **AC-M06-16** (REQ-M06-22)
  - Given bộ 60 ca (30 heal/clone: bụi, mụn, sợi tóc; 30 remove: người đi ngang, dây điện, rác, trên nền đơn giản/phức tạp), 3 retoucher đánh giá mù ở zoom 100 % thang 1–5 "không thấy dấu vết", When đánh giá, Then heal/clone: trung vị ≥ 4 và ≤ 10 % ca ≤ 2; remove classic: trung vị ≥ 3,5 trên nền đơn giản; remove ai (nếu bật): trung vị ≥ 4, ≤ 5 % ca bị đánh dấu "lặp pattern"; PSNR lỗ 64 px trên da tổng hợp ≥ 30 dB (TC-INT-AI-004).
  - Kiểm chứng: TC-E2E-HEAL-002, TC-GOLD-HEAL-003

## 5. Ngân sách phi chức năng
Đề xuất — DirectML **chưa đo** (F03); LaMa trên DirectML phụ thuộc hỗ trợ op FFT (Q4). p95, 24MP.
| Chỉ số | Tier A GPU | Tier B GPU | Tier C | CPU (Tier B) | TC |
|---|---|---|---|---|---|
| Spot heal r ≤ 50 px L0: chọn nguồn + Poisson (level preview) | ≤ 10 ms | ≤ 40 ms (IMP-RET-004) | ≤ 80 ms | ≤ 150 ms | TC-PERF-HEAL-001 |
| Kéo handle heal/clone r ≤ 100 px → khung | ≤ 16 ms | ≤ 33 ms | ≤ 60 ms | — | TC-PERF-HEAL-001 |
| Vá L0 heal r = 500 px (Poisson ROI ~1 000²) | ≤ 50 ms | ≤ 150 ms | ≤ 400 ms | ≤ 1,0 s | TC-PERF-HEAL-002 |
| Remove classic lỗ 200×200 px L0 | — | — | — | ≤ 1,5 s | TC-PERF-HEAL-003 |
| Remove classic lỗ 1 000×1 000 px | — | — | — | ≤ 8 s (có tiến trình) | TC-PERF-HEAL-003 |
| Remove ai lỗ 200×200 (ROI ~400²) end-to-end | ≤ 0,5 s | ≤ 1,0 s | ≤ 2,0 s | ≤ 4 s (FR-075) | TC-PERF-INPT-001 |
| Remove ai ROI 512² chỉ suy luận | ≤ 0,2 s | ≤ 0,6 s (IMP-AI-008) | ≤ 1,5 s | ≤ 3 s | TC-PERF-INPT-001 |
| Kết quả tạm khi remove | ≤ 60 ms | ≤ 150 ms | ≤ 300 ms | ≤ 400 ms | TC-PERF-HEAL-004 |
| Export: ghép 100 vá cache vào tile | ≤ 2 ms/tile | ≤ 5 ms/tile | ≤ 10 ms/tile | ≤ 40 ms/tile | TC-PERF-HEAL-005 |
- **VRAM:** model inpaint fp32 (big-lama ~200 MB file) + kích hoạt ở ROI 1024² ≤ 1,0 GB — phải nằm trong `ai_budget ≤ 1,2 GB` (REQ-M02-14), nạp tuần tự (DEC-035); vượt → CPU. Poisson/PatchMatch buffer ≤ 128 MB. **RAM:** vá cache ≤ 256 MB/phiên (LRU; tái tạo được); remove classic đỉnh ≤ 400 MB ở lỗ 1 000². **Đĩa:** vá ai nén zstd trong `AiResultCache`. **Kích thước tải:** model inpaint ≤ 210 MB (trong NFR-021 ≤ 600 MB tổng model).
- **Chất lượng:**
| Chỉ số | Ngưỡng | TC |
|---|---|---|
| Heal (Poisson) khôi phục độ sáng trên lỗ tổng hợp | sai số tương đối ≤ 1e-3 | TC-UNIT-HEAL-005 |
| Remove classic, bộ kết cấu (gạch, cỏ, cát, nước, tường), PSNR vùng | ≥ 24 dB; patch dùng lại > 20 lần ≤ 5 % | TC-GOLD-HEAL-001 |
| Remove (bất kỳ engine), lỗ 64 px trên da tổng hợp, PSNR vùng | ≥ 30 dB (TC-INT-AI-004) | TC-GOLD-HEAL-003 |
| Đường nối: ΔE00 p95 vành 4 px | ≤ 1,5 | TC-INT-INPT-001 |
| Đánh giá người (AC-M06-16) | heal/clone trung vị ≥ 4; remove classic ≥ 3,5 (nền đơn giản); remove ai ≥ 4 | TC-E2E-HEAL-002 |
| Preview vs export ROI | SSIM ≥ 0,98, ΔE00 p95 ≤ 1,0 | TC-GOLD-HEAL-002 |

## 6. UX, i18n, tooltip, hướng dẫn
- **Key hiện có:** `retouch.heal.{spot, clone, remove_ai, sample_source, auto_detect}`. **Key mới (DEC-007):** `retouch.heal.{remove, engine_auto, engine_classic, engine_ai, size, feather, opacity, pick_again, finishing, visualize_spots, visualize_threshold, clear_all, region_too_large, ai_unavailable}` — mỗi key đủ 4 trường; `retouch.heal.remove_ai` đổi tooltip khi engine AI không khả dụng (không hứa "AI" khi dùng cổ điển — Constitution 7.2).
- **Tooltip mẫu:** `retouch.heal.pick_again.tooltip_short` = "Chọn vùng mẫu khác cho chấm sửa này." (≤ 80).
- **Sổ hướng dẫn:** `06-retouch-da#xoa-vat-the` (Heal vs Clone vs Xóa; khi nào dùng engine nào; mẹo vùng lớn → nhiều lần nhỏ), mục mới `#visualize-spots`, `12-cau-hoi-thuong-gap#xoa-ai-chua-co` (vì sao Xóa AI có thể chưa khả dụng — license), `11-phim-tat` (H, C, R, Y, Alt+click, `[`/`]`).
- **Rào chắn thẩm mỹ:** heal/remove không tự động trên mặt (R02 đề xuất, người dùng duyệt — BR-016, Constitution 7.4); trước/sau + hoàn tác một chạm (7.3).
- **A11y:** handle nguồn/đích có `aria-label` + toạ độ %; nối nguồn–đích bằng đường kẻ hai màu tương phản ≥ 3:1; trạng thái "đang hoàn thiện" có văn bản.

## 7. Dữ liệu & hợp đồng
- `contracts/heal.schema.json` — section `heal{ops[]}` (HealOp, shape spot/stroke dùng `lrs1` của M01).
- `contracts/heal_types.rs` — kiểu Rust, trait `HealEngine`, `PoissonSolver`, `PatchMatchInpainter`, `AiInpainter`, `NeutralTransform`, khóa cache.
- `contracts/ipc-heal.md` — command `heal_*`, event, History, ghi chú node N04R + CHG-006 (P02/P13).
- `contracts/models.lock.m06.json` — ứng viên `lama-big-places2` và `migan-places2` (`dev_only`, YELLOW, bằng chứng license 3 lớp), chỗ Track B `literaw-inpaint`.

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** M01 (nét `lrs1`, profile feather, ngân sách nét), M02 (gate, InferenceService, AiResultCache, VRAM), M04 (`protect` khi có), P02 (node N04R — CHG-006, REQ-P02-40/-41), P13 (section `heal` — CHG-006, REQ-P13-36), P10 (`GeomMap`), P11 (pyramid, tile, cache vá như GlobalPasses), P13 (sidecar/History — thêm section), F03/ADR-013 (provider), BLK-002 (ảnh đánh giá), BLK-007 (máy GPU).
- **License (BLOCKER):** LaMa — code Apache-2.0 ✔, weights Apache-2.0 ✔² (theo kho), dataset Places2 điều khoản phi thương mại **?** ⇒ YELLOW; MI-GAN — code MIT ✔, weights MIT ✔ (`LICENSE-WEIGHTS`), dataset Places2 (+ FFHQ, CC BY-NC-SA, cho biến thể mặt) ⇒ YELLOW; MAT (license **?**, thường NC) RED tạm; GFPGAN/CodeFormer RED. ⇒ Đề xuất BLK mới "Inpainting model không có chuỗi license sạch".
- **FTO (RISK-018/DEC-040):** PatchMatch/hoàn thiện exemplar và các biến thể "content-aware fill" có thể có bằng sáng chế còn hiệu lực (**?** — chưa tra cứu); Poisson image editing (2003) và exemplar Criminisi (2004) có thể đã hết hạn (**?**). Thiết kế sau trait `PatchMatchInpainter` để thay bằng phương án khác (vd. exemplar theo thứ tự ưu tiên + tìm toàn cục) nếu Legal yêu cầu.
- **Kỹ thuật:** (1) Đặt heal ở N04R (trước WB) khác 02_IMAGE_PIPELINE (N15) → cần DEC + CHG P02, ảnh hưởng R02 (Q1). (2) LaMa dùng FFT (`torch.fft.rfftn` → ONNX `DFT` opset 17): DirectML có hỗ trợ? (Q4) — nếu không, chạy CPU (≤ 4 s cho 200×200 vẫn đạt FR-075). (3) Vùng lấp lớn trên nền phức tạp: cổ điển dễ lặp/lỗi cấu trúc → đánh giá người quyết định bật mặc định. (4) Clipping vùng sáng khi qua `T_n` → chuẩn hóa p99,9 + float, không lượng tử.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q1 — **Vị trí node:** CHG-006 chốt **N04R** (đóng khi P02/P13 Approved; nội dung bên dưới là lý do gốc): spec đề xuất **N04R** (sau NR cổ điển, trước WB, camera RGB tuyến tính) thay vì N15 (02_IMAGE_PIPELINE, P02 `retouch.layers` → N15). Lợi: kéo slider develop không tính lại vá; mask cục bộ và retouch áp nhất quán lên ảnh đã vá; export tile dùng vá cache. Hại: cần `NodeId` mới (regex P02 `^(N\d{2}D?|A\d{2})$` phải mở rộng), section sidecar mới `heal`, R02 phải chọn dùng N04R hay N15. Cần DEC + CHG P02/P13. — Tech Lead + Imaging Lead — S4
- [ ] Q2 — **License inpainting (BLOCKER):** Legal xác minh điều khoản Places2 (và FFHQ) đối với trọng số LaMa/MI-GAN dùng thương mại; nếu không chấp nhận → Xóa AI ở 1.0 chỉ là engine cổ điển (FR-075 "Inpaint bằng LaMa" cần CHG). PO quyết định có phát hành 1.0 không có Xóa AI. — Legal + PO — trước M-Beta
- [ ] Q3 — **Track B inpainting:** huấn luyện kiến trúc LaMa (code Apache) hoặc MI-GAN (MIT) trên dữ liệu sở hữu/license rõ (ảnh nội bộ + bộ ảnh CC BY có ghi công — **?** cần Legal), khởi tạo ngẫu nhiên hoặc backbone sạch; ngân sách GPU huấn luyện, thời gian (v1.1). — PM + AI Eng + Legal — S6
- [ ] Q4 — LaMa ONNX: export FFC (`rfftn/irfftn`) sang opset 17 `DFT` và hỗ trợ trên DirectML EP chưa kiểm (F03 chỉ chạy 3 model MediaPipe). Spike 1 ngày trước T-M06-10. MI-GAN không dùng FFT (dễ chạy GPU hơn). — AI Eng — S4
- [ ] Q5 — **FTO** PatchMatch/content-aware fill (RISK-018): Legal rà soát trước Beta; phương án thay thế nếu có rủi ro. — Legal — trước Beta
- [ ] Q6 — Poisson trên camera RGB tuyến tính (cộng) vs miền log (nhân, giữ tỉ lệ kết cấu nhưng khuếch đại nhiễu vùng tối). Spec chọn tuyến tính; Imaging Lead xác nhận bằng golden vùng tối. — Imaging Lead — S4
- [ ] Q7 — FR-075 "không lặp pattern rõ rệt" chưa có thước đo; spec dùng tỉ lệ patch dùng lại (cổ điển) + đánh giá người (AI). QA/BA chấp nhận? — QA + BA — S4
- [ ] Q8 — Phím Visualize Spots (đề xuất Y) và `\` trước/sau có xung đột với U01/U09? — UX — S4
- [ ] Q9 — Giới hạn 1 000 thao tác/ảnh và vùng remove ≤ 25 % ảnh — đủ cho ảnh kỷ yếu/quét bụi? — PO — S4
- [ ] Q10 — API contracts cũ (`ret_heal_spot`, `ret_blemish_apply{engine:'patch'|'lama'}` trong 05_API_CONTRACTS) đổi sang `heal_*` và `engine:'classic'|'ai'|'auto'`; cần cập nhật 05_API_CONTRACTS và báo R02. — Tech Lead — S4
