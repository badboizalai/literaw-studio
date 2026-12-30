---
id: SPEC-M06
title: "Heal / Clone và Xóa vật thể cổ điển (N04R)"
status: Approved
version: 0.1
owner: Imaging Lead (A/R — heal/clone/cổ điển) · Tech Lead (C — node/cache/tile) · Legal (C — FTO) · QA (C — golden, đánh giá người) · PO (C — phạm vi 1.0)
refs:
  fr: [FR-073, FR-074, FR-075, FR-076, FR-077, FR-090]
  us: [US-061, US-062, US-060]
  nfr: [NFR-004, NFR-011, NFR-018, NFR-021, NFR-034, NFR-039, NFR-045, NFR-046]
  adr: [ADR-006]
  dec: [DEC-007, DEC-010, DEC-011, DEC-040, DEC-045, DEC-054, DEC-062, DEC-063, DEC-064, DEC-067, DEC-160]
  imp: [IMP-RET-004, IMP-RET-005]
  risk: [RISK-004, RISK-005, RISK-008, RISK-018]
  blk: [BLK-002, BLK-007, BLK-012]
  depends: [SPEC-M01, SPEC-M04, SPEC-P02, SPEC-P10, SPEC-P11, SPEC-P12, SPEC-P13, SPEC-U04, SPEC-F04]
  consumers: [SPEC-R02, SPEC-U08]
---
# SPEC-M06 — Heal / Clone / Xóa vật thể

> Hiến chương 1–4, 7–10 và 12. Clean-room từ Pérez et al. (2003), Wexler et al. (2007) và Barnes et al. (2009). Node và sidecar theo DEC-063/DEC-160 (CHG-006). Phạm vi Remove theo DEC-064 và Concept §6/Q-10.

## 1. Bối cảnh & mục tiêu
Retoucher ảnh viện (US-061) và photographer kỷ yếu (US-062) cần dọn bụi, mụn, tóc vương và vật thừa. **Clone** sao chép pixel từ nguồn. **Heal** dùng Poisson giữ kết cấu nguồn và hòa với vùng đích. **Xóa vật thể** dùng exemplar đa tỉ lệ tất định (Wexler/Barnes). Tham số nằm trong sidecar, vá được cache cục bộ và tái tạo được.

## 2. Phạm vi
- **Trong phạm vi 1.0:**
  - Heal, Clone và Remove cổ điển, dạng chấm hoặc nét cọ `lrs1` của M01. Điều chỉnh feather/opacity và chọn nguồn tự động hoặc thủ công cho Heal/Clone.
  - Poisson CPU f64 tham chiếu và GPU f32 có parity. Remove cổ điển tất định, khớp nhiễu, có kết quả tạm và hủy được.
  - N04R, cache ROI, ghép tile, trước/sau, undo, IPC `heal_*`, API thuần dùng chung với R02.
- **Ngoài phạm vi:**
  - **Hoãn sau 1.0:** AI Remove, tích hợp lock và pipeline AI, Track B, spike ONNX/DirectML (BLK-012, DEC-064). Các ứng viên YELLOW chỉ là hồ sơ đánh giá và giữ `dev_only: true`, `ship: false`.
  - **Hoãn sau 1.0:** Visualize Spots (FR-076, Could) và quét bụi hàng loạt (FR-077, Could; U08). Toạ độ lưu trong sidecar vẫn độc lập độ phân giải.
  - Phát hiện mụn tự động và giữ nốt ruồi thuộc R02; làm mịn da thuộc R01. Generative fill, outpainting, xóa phản chiếu, xóa nền và vá video nằm ngoài phạm vi.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-M06-01 | Ubiquitous | Hệ thống SHALL lưu từng `HealOp` theo `contracts/heal.schema.json` trong `/heal/ops` (tối đa 1 000 thao tác). Điểm và nét dùng cặp chuẩn hóa [0,1] theo từng trục, bán kính và offset dùng cạnh dài ℓ. Khung O của dữ liệu lưu lấy từ S bằng orientation EXIF của nguồn với hiệu chỉnh ống kính/xoay/lật của người dùng ở trạng thái trung tính, dùng cùng quy ước đơn vị `lrs1` của M01. `seed` được suy ra từ `id`. Phong bì `HealEnvelope` của P02 được lưu ở gốc sidecar v3 theo DEC-160. | FR-073, FR-074, FR-075, REQ-M01-02, REQ-P13-36 |
| REQ-M06-02 | Ubiquitous | N04R SHALL xử lý Heal/Clone/Remove theo thứ tự lưu sau N04N và trước N05. Đầu vào là camera RGB tuyến tính cho RAW, RGB tuyến tính của nguồn cho RGB. Lúc ghi thao tác, dùng `GeomMap` hiện hành để đổi V → S, rồi S → O chuẩn hóa của dữ liệu lưu. Lúc render N04R, dùng ánh xạ O → S cố định của nguồn. Khi hiển thị handle, chiếu từ S lên V theo `GeomMap` hiện hành. Thay đổi WB, màu, crop, quay/lật của người dùng hoặc hiệu chỉnh méo/TCA ở N17 SHALL giữ nguyên vá và di chuyển overlay theo hình ảnh. | DEC-054, DEC-063, REQ-P02-40, REQ-P02-41, REQ-P10-15 |
| REQ-M06-03 | Event | WHEN tạo thao tác `heal`/`clone` không có nguồn tay, hệ thống SHALL chọn `offset` tự động: ứng viên = 24 hướng × 5 bán kính đều trong [2r, 6r] + 32 ứng viên ngẫu nhiên (ChaCha8, seed = `blake3(op.id)`), chi phí `E = SSD_Oklab(vành ngoài rộng 0,25r giữa đích và nguồn) + 0,5·SSD(∇L) + λ_var·\|σ²_nguồn − σ²_vành\|`, loại ứng viên có vùng nguồn ra ngoài ảnh, giao vùng đích của thao tác khác, hoặc giao vùng bảo vệ (`protect` của M04 khi có). Chọn argmin; khi hòa, chọn chỉ số nhỏ hơn. Nếu hết ứng viên hợp lệ, yêu cầu người dùng chọn nguồn tay và giữ nguyên History; `offset` SHALL được lưu vào sidecar (không tìm lại khi mở lại). | FR-073, 05_RETOUCH §3, BR-016 |
| REQ-M06-04 | Ubiquitous | `clone` SHALL cho `O(p) = I(p) + α(p)·(I(p + v) − I(p))` với `v` = offset (đơn vị pixel ở level đang tính) và `α` = profile feather của hình dạng (như dab M01 REQ-M01-08) × opacity. | FR-074 |
| REQ-M06-05 | Ubiquitous | `heal` SHALL giải `Δf = Δg` trên miền Ω = {α > 0,01} với `g(p) = I(p + v)` và điều kiện biên Dirichlet `f = I` trên ∂Ω (tương đương `f = g + h`, h điều hòa nội suy hiệu `I − g` trên biên), từng kênh, rồi `O = I + α·(f − I)`; bộ giải SHALL là multigrid (V-cycle, Gauss–Seidel đỏ-đen) tới phần dư tương đối ≤ 1e-4 trong tối đa 20 V-cycle, CPU f64 tham chiếu, GPU f32 khớp CPU ≤ 1e-3 (tương đối, trong Ω). | FR-073, Pérez et al. 2003 |
| REQ-M06-06 | Event | WHEN thao tác `remove` dùng engine `classic`, hệ thống SHALL hoàn thiện vùng đích bằng exemplar đa tỉ lệ: pyramid tới khi bán kính nội tiếp lỗ ≤ 3 px ở mức thô nhất; patch 7×7; ở mỗi mức lặp EM (10 vòng ở mức thô nhất, giảm tuyến tính tới 4 ở mức mịn nhất), mỗi vòng cập nhật NNF bằng lan truyền + tìm ngẫu nhiên (4 lượt, thứ tự quét xen kẽ, RNG seed `blake3(op.id ‖ level ‖ iter)`) rồi bỏ phiếu trung bình có trọng số `exp(−d/(2σ_d²))·γ^(−dist_biên)` (γ = 1,3); vùng nguồn = ROI (bbox lỗ giãn max(64 px, 2× kích thước lỗ)) trừ mọi lỗ và vùng bảo vệ; kết quả SHALL bit-identical bất kể số luồng. | FR-075, Wexler et al. 2007, Barnes et al. 2009 |
| REQ-M06-07 | Optional | **Hoãn sau 1.0.** WHERE Xóa AI được duyệt qua CHG riêng, hệ thống SHALL dùng model có chuỗi license sạch, xử lý ROI với biến đổi khả nghịch và ghép Poisson. | FR-075, IMP-AI-008, DEC-064 |
| REQ-M06-08 | Ubiquitous | Sau `remove` cổ điển, hệ thống SHALL khớp nhiễu: ước lượng σ mỗi kênh trên vành 8 px L0 ngoài mask giãn (`σ = 1,4826·median(|h|)/k_h`, h = high-pass Laplacian) và trong vùng lấp, cộng nhiễu Gauss phụ thuộc tín hiệu `N(0, max(0, σ_vành² − σ_lấp²)·μ_cục_bộ/μ_vành)` với seed `blake3(op.id)`, để vùng lấp không "phẳng" (05_RETOUCH §3 "giữ kết cấu"). | FR-075, FR-090 |
| REQ-M06-09 | Ubiquitous | Trong 1.0 hệ thống SHALL hỗ trợ Remove `classic`; `auto` và trường engine vắng ở biên IPC phân giải thành `classic`, giá trị lưu của Remove là `classic`. Mọi ứng viên AI trong hồ sơ BLK-012 giữ `dev_only: true`, `ship: false` và nằm ngoài lock phát hành. | Constitution 8.3, DEC-001, DEC-064, BLK-012 |
| REQ-M06-10 | Unwanted | IF caller yêu cầu engine ngoài tập 1.0 (kể cả `ai`) THEN hệ thống SHALL trả `E_INVALID_ARG` với `params.reason = engine_unavailable` trước khi sửa tham số/History. Giá trị `engine` trên Heal/Clone là lỗi `mode_engine_mismatch`. | DEC-064, REQ-F04-03 |
| REQ-M06-11 | State | WHILE một vá Remove hoặc Heal L0 lớn đang tính, hệ thống SHALL hiển thị kết quả tạm ở level preview hiện tại (≤ 150 ms Tier B cho Remove) và trạng thái qua `dev://heal-state`. Tác vụ theo phiên SHALL có thể hủy trong ≤ 200 ms qua hợp đồng M06, giữ UI tương tác được và bỏ kết quả đã lỗi thời. | Constitution 3.4, DEC-028 |
| REQ-M06-12 | Ubiquitous | Mỗi thao tác SHALL có vá RGBA16F tuyến tính theo ROI L0. Dùng `heal_op_keys` và `heal_patch_key` của P02 trên khóa đầu vào N04N, tham số op canonical và khóa các op trước có ROI giao. ROI bao gồm vùng đọc nguồn và vùng ghi đích. Sửa op k SHALL chỉ làm bẩn k và các op phía sau có ROI giao trực tiếp hoặc bắc cầu, kể cả ROI cũ và mới khi di chuyển. | REQ-P02-12, REQ-P02-40, REQ-P02-41 |
| REQ-M06-13 | Ubiquitous | Preview SHALL dùng vá L0 thu nhỏ (box filter tuyến tính) khi đã có, hoặc vá tính trực tiếp ở level preview khi chưa; preview `settled` và export SHALL khớp trong ROI: SSIM ≥ 0,98 và ΔE00 p95 ≤ 1,0 (REQ-P11-18); export theo tile SHALL ghép vá từ cache L0 (không giới hạn bởi halo tile) và khớp toàn khung ΔE00 max ≤ 0,1. | NFR-039, REQ-P11-17, REQ-P11-18 |
| REQ-M06-14 | Ubiquitous | Kết quả SHALL tất định: heal/clone/remove cổ điển CPU bit-identical giữa các lần chạy và số luồng; GPU vs CPU cho heal/clone ΔE00 max ≤ 0,5 trong ROI. | NFR-034 |
| REQ-M06-15 | Event | WHEN người dùng kéo handle nguồn/đích hoặc đổi bán kính của heal/clone, hệ thống SHALL cập nhật preview ≤ 33 ms p95 (Tier B, r ≤ 100 px L0) bằng tính ở level preview, rồi tính vá L0 nền sau khi thả; mỗi cử chỉ kéo SHALL tạo tối đa 1 entry History, với `coalesce_key` riêng cho cử chỉ theo REQ-P13-18. | NFR-004, FR-074, REQ-P13-18 |
| REQ-M06-16 | Unwanted | IF tham số sai (bán kính ≤ 0 hoặc > 0,25 ℓ, bbox đích `remove` ở S vượt 25 % diện tích ảnh nguồn, vượt 1 000 thao tác, offset đưa nguồn ra ngoài ảnh với thao tác tay, payload nét vượt ngân sách M01) THEN hệ thống SHALL từ chối nguyên tử `E_INVALID_ARG` với `params: {path, reason, max?}`; UI gợi ý chia vùng lớn thành nhiều lần. | Constitution 12.1, REQ-M01-18 |
| REQ-M06-17 | Optional | **Hoãn sau 1.0.** WHERE Visualize Spots được bật, hệ thống SHALL hiển thị bản đồ chi tiết trên preview với ngưỡng điều chỉnh được. Phím tắt sẽ được chọn theo registry ở đợt triển khai. | FR-076 |
| REQ-M06-18 | Ubiquitous | `literaw-retouch::heal` SHALL phơi API thuần `HealEngine::{pick_source, clone, heal, remove_classic}`. R02 dùng lại chọn nguồn/Poisson trên đầu vào N15 của R02 sau khi người dùng xác nhận đề xuất. | FR-090, IMP-RET-005 |
| REQ-M06-19 | Ubiquitous | Mọi thao tác SHALL có trước/sau qua `view.before_after` (Backslash, Before = `pre_retouch`) và hoàn tác một chạm qua `dev_undo`. Ghi một entry History mỗi thao tác, mỗi nét và mỗi lần bật/tắt hoặc xóa tất cả, dùng nhãn `common.history.retouch_apply`. | Constitution 7.3, REQ-P13-17, REQ-P13-36 |
| REQ-M06-20 | Ubiquitous | Ảnh và vá SHALL chỉ tồn tại cục bộ (RAM/GPU/cache); không log toạ độ/đường dẫn đầy đủ; không gửi mạng/telemetry. | Constitution 1.3–1.4, NFR-046 |
| REQ-M06-21 | Ubiquitous | Mọi control M06 SHALL có `ToolKey` 4 trường (`retouch.heal.{spot, clone, remove, sample_source}` + key mới §6), tooltip ≤ 80 ký tự, phím H/C/R, Alt+click chọn nguồn, `[`/`]` kích thước; handle nguồn/đích điều khiển được bằng bàn phím và có nhãn trình đọc màn hình. | Constitution 5, 6, 11, DEC-007, DEC-010 |
| REQ-M06-22 | Ubiquitous | Chất lượng SHALL đạt bảng §5: heal/clone/remove trên bộ lỗ tổng hợp có ground truth (PSNR/SSIM vùng) và đánh giá người mù (3 retoucher, 60 ca) — `remove` mỗi engine chỉ được bật mặc định khi đạt ngưỡng đánh giá người. | FR-073, FR-075, IMP-RET-004 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-M06-01** (REQ-M06-01, REQ-M06-16, REQ-M06-19)
  - Given ảnh có 1 000 thao tác, When thêm thao tác, Then `E_INVALID_ARG` với `params.max = 1000`; Given vùng remove 30 % ảnh, Then `region_too_large`; Given 3 chấm heal, When `dev_undo`, Then còn 2; round-trip sidecar giữ nguyên tham số HealOp và thứ tự; trước/sau hiển thị ảnh chưa heal.
  - Kiểm chứng: TC-UNIT-HEAL-001, TC-INT-HEAL-001
- **AC-M06-02** (REQ-M06-02, REQ-M06-12)
  - Given ảnh có 20 chấm heal đã tính, When kéo exposure/WB/HSL/curve/mask cục bộ và crop/quay/lens distortion 50 lần, Then span tính vá = 0 (cache hit); When đổi NR cổ điển (thượng nguồn), Then mọi vá tính lại; When sửa thao tác thứ 5, Then chỉ tính lại thao tác 5 và các thao tác sau có ROI giao trực tiếp hoặc bắc cầu (đếm span).
  - Kiểm chứng: TC-INT-HEAL-002, TC-GOLD-HEAL-002
- **AC-M06-03** (REQ-M06-02)
  - Given ảnh orientation 8 + méo ống kính, When chấm clone tại toạ độ khung O, Then tâm vùng đích trong ảnh export lệch ≤ 0,5 px L0 so với vị trí kỳ vọng.
  - Kiểm chứng: TC-UNIT-HEAL-002, TC-GOLD-HEAL-002
- **AC-M06-04** (REQ-M06-03)
  - Given ảnh tổng hợp nền kết cấu đều có 1 vết đốm tại tâm và một vùng "mắt" được đánh dấu `protect`, When spot heal không nguồn, Then nguồn nằm trong [2r, 6r], không giao `protect`/thao tác khác, cùng `op.id` → cùng offset trên mọi máy; Given nền có một sọc đậm, Then nguồn chọn có vành khớp (SSD ≤ 1,2 × tối ưu brute-force).
  - Kiểm chứng: TC-UNIT-HEAL-003, TC-GOLD-HEAL-003
- **AC-M06-05** (REQ-M06-04, REQ-M06-05)
  - Given nguồn và đích biết trước, When clone, Then O khớp công thức ≤ 1e-6; When heal với nguồn là ảnh đích sạch trừ hằng số độ sáng (cùng gradient), Then f khớp đích gốc trong Ω với sai số tương đối ≤ 1e-3 (Poisson khôi phục độ sáng); multigrid hội tụ ≤ 1e-4 trong ≤ 20 V-cycle; GPU vs CPU ≤ 1e-3.
  - Kiểm chứng: TC-UNIT-HEAL-004, TC-UNIT-HEAL-005, TC-GOLD-HEAL-003
- **AC-M06-06** (REQ-M06-06, REQ-M06-14)
  - Given lỗ 200×200 px trên ảnh kết cấu lặp (gạch, cỏ) và 1 luồng vs 8 luồng, When remove classic, Then kết quả bit-identical; PSNR vùng lỗ so ground truth ≥ 24 dB trên bộ kết cấu; tỉ lệ patch nguồn bị dùng lại > 20 lần ≤ 5 % ("không lặp pattern rõ rệt").
  - Kiểm chứng: TC-UNIT-HEAL-006, TC-GOLD-HEAL-001
- **AC-M06-07** (REQ-M06-08)
  - Given lỗ trên nền nhiễu tổng hợp, When Remove cổ điển, Then σ vùng lấp nằm trong ±20 % σ vành và ΔE00 p95 trên vành nối 4 px ≤ 1,5.
  - Kiểm chứng: TC-GOLD-HEAL-003
- **AC-M06-08** (REQ-M06-09, REQ-M06-10)
  - Given Remove nhận `auto` hoặc mặc định, When hoàn tất, Then tham số lưu là `classic`. Given yêu cầu `ai`, Then `E_INVALID_ARG` với `params.reason = engine_unavailable`, không tạo op/History. Lock phát hành không có model inpaint.
  - Kiểm chứng: TC-INT-HEAL-001 và model gate release
- **AC-M06-09** (REQ-M06-11, REQ-M06-15)
  - Given Tier B 24MP, When kéo handle nguồn clone r = 80 px, Then p95 khung ≤ 33 ms; When vẽ nét remove 300×300 px, Then kết quả tạm ≤ 150 ms, vá cuối thay thế khi xong, hủy giữa chừng dừng ≤ 200 ms.
  - Kiểm chứng: TC-PERF-HEAL-001, TC-PERF-HEAL-004, TC-INT-HEAL-003
- **AC-M06-10** (REQ-M06-13)
  - Given 30 ảnh có heal/clone/remove, When so preview settled L2 và export thu nhỏ, Then SSIM trong ROI ≥ 0,98, ΔE00 p95 ≤ 1,0; export tile 512² vs 1024² vs toàn khung (61MP, vùng remove vắt qua biên tile) ΔE00 max ≤ 0,1.
  - Kiểm chứng: TC-GOLD-HEAL-002, TC-INT-HEAL-004
- **AC-M06-11** (REQ-M06-14)
  - Given cùng thao tác, When chạy CPU 2 lần, GPU dGPU/iGPU, Then CPU bit-identical; heal/clone GPU vs CPU ΔE00 max ≤ 0,5.
  - Kiểm chứng: TC-INT-HEAL-005, TC-GOLD-HEAL-003
- **AC-M06-12** (REQ-M06-17, **hoãn sau 1.0**)
  - Given ảnh có 10 đốm bụi tổng hợp, When bật Visualize Spots ngưỡng mặc định, Then ≥ 9 đốm hiện rõ (V ≥ 0,5) và ảnh export không đổi byte.
  - Kiểm chứng khi triển khai: TC-INT-HEAL-006 và golden preview/export
- **AC-M06-13** (REQ-M06-18)
  - Given R02 gọi `HealEngine::heal` với cùng input như IPC, Then kết quả bit-identical với đường IPC.
  - Kiểm chứng: TC-UNIT-HEAL-007
- **AC-M06-14** (REQ-M06-20)
  - Given proxy đếm mạng + log `trace`, When 50 thao tác Heal/Clone/Remove cổ điển, Then 0 byte mạng, log không chứa toạ độ/đường dẫn đầy đủ.
  - Kiểm chứng: TC-INT-HEAL-007
- **AC-M06-15** (REQ-M06-21)
  - Given UI vi/en, When chỉ dùng bàn phím: H, đặt chấm, Alt-chọn nguồn bằng phím, đổi bán kính, C, R, Then hoàn tất, xem được Before/After và hoàn tác được thao tác. Mọi control có tooltip ≤ 80 ký tự.
  - Kiểm chứng: TC-E2E-HEAL-001
- **AC-M06-16** (REQ-M06-22)
  - Given bộ 60 ca (30 heal/clone: bụi, mụn, sợi tóc; 30 remove: người đi ngang, dây điện, rác, trên nền đơn giản/phức tạp), 3 retoucher đánh giá mù ở zoom 100 % thang 1–5 "không thấy dấu vết", When đánh giá, Then heal/clone: trung vị ≥ 4 và ≤ 10 % ca ≤ 2; remove classic: trung vị ≥ 3,5 trên nền đơn giản; PSNR Remove lỗ 64 px trên da tổng hợp ≥ 30 dB.
  - Kiểm chứng: TC-E2E-HEAL-002, TC-GOLD-HEAL-003

- **AC-M06-17** (REQ-M06-07, **hoãn sau 1.0**)
  - Given model inpaint đã qua cổng license và một ROI có vùng lấp, When xử lý bằng AI, Then biến đổi đi-về ngoài vùng lấp sai số ≤ 1e-5, ΔE00 p95 trên vành nối 4 px ≤ 1,5 và đạt parity DEC-066.
  - Kiểm chứng khi triển khai: TC-INT-INPT-001 và golden vùng lấp.

## 5. Ngân sách phi chức năng
Ngưỡng kiểm chứng 1.0, p95 trên ảnh 24 MP. Số đo thực tế theo verification.md.
| Chỉ số | Tier A GPU | Tier B GPU | Tier C | CPU (Tier B) | TC |
|---|---|---|---|---|---|
| Spot heal r ≤ 50 px L0: chọn nguồn + Poisson (level preview) | ≤ 10 ms | ≤ 40 ms (IMP-RET-004) | ≤ 80 ms | ≤ 150 ms | TC-PERF-HEAL-001 |
| Kéo handle heal/clone r ≤ 100 px → khung | ≤ 16 ms | ≤ 33 ms | ≤ 60 ms | — | TC-PERF-HEAL-001 |
| Vá L0 heal r = 500 px (Poisson ROI ~1 000²) | ≤ 50 ms | ≤ 150 ms | ≤ 400 ms | ≤ 1,0 s | TC-PERF-HEAL-002 |
| Remove classic lỗ 200×200 px L0 | — | — | — | ≤ 1,5 s | TC-PERF-HEAL-003 |
| Remove classic lỗ 1 000×1 000 px | — | — | — | ≤ 8 s (có tiến trình) | TC-PERF-HEAL-003 |
| Kết quả tạm khi remove | ≤ 60 ms | ≤ 150 ms | ≤ 300 ms | ≤ 400 ms | TC-PERF-HEAL-004 |
| Export: ghép 100 vá cache vào tile | ≤ 2 ms/tile | ≤ 5 ms/tile | ≤ 10 ms/tile | ≤ 40 ms/tile | TC-PERF-HEAL-005 |
- **Tài nguyên:** buffer Poisson/Remove ≤ 128 MB VRAM; cache vá ≤ 256 MB RAM/phiên (LRU); Remove cổ điển đỉnh ≤ 400 MB RAM ở lỗ 1 000². Giữ tiêu chí FR-075 < 4 s end-to-end cho vật 200×200 px trên Tier B.
- **Chất lượng:**
| Chỉ số | Ngưỡng | TC |
|---|---|---|
| Heal (Poisson) khôi phục độ sáng trên lỗ tổng hợp | sai số tương đối ≤ 1e-3 | TC-UNIT-HEAL-005 |
| Remove classic, bộ kết cấu (gạch, cỏ, cát, nước, tường), PSNR vùng | ≥ 24 dB; patch dùng lại > 20 lần ≤ 5 % | TC-GOLD-HEAL-001 |
| Remove cổ điển, lỗ 64 px trên da tổng hợp, PSNR vùng | ≥ 30 dB | TC-GOLD-HEAL-003 |
| Đường nối: ΔE00 p95 vành 4 px | ≤ 1,5 | TC-GOLD-HEAL-003 |
| Đánh giá người (AC-M06-16) | heal/clone trung vị ≥ 4; remove classic ≥ 3,5 (nền đơn giản) | TC-E2E-HEAL-002 |
| Preview vs export ROI | SSIM ≥ 0,98, ΔE00 p95 ≤ 1,0 | TC-GOLD-HEAL-002 |

## 6. UX, i18n, tooltip, hướng dẫn
- **ToolKey vi/en hiện có:** `retouch.heal.{spot,clone,sample_source}`. **Bổ sung khi triển khai:** `retouch.heal.{remove,size,feather,opacity,pick_again,finishing,cancel,clear_all,region_too_large}`. Mỗi ToolKey có `label`, `tooltip_short`, `tooltip_long`, `guide_anchor` theo DEC-007/DEC-010. Dùng `retouch.heal.region_too_large.tooltip_short` để gợi ý chia vùng. Các key AI `retouch.heal.{remove_ai,auto_detect}` đã có, để dành cho luồng tương ứng.
- **History:** bổ sung nhãn văn bản `common.history.retouch_apply` cho vi/en. Lỗi IPC dùng leaf `common.error.<code>` theo DEC-011. Không đặt chuỗi hiển thị trong handler.
- **Phím:** H/C/R và [/] ở scope Retouch khi dùng công cụ, qua registry U01/U09. Alt+click chọn nguồn tay; bàn phím có thể đặt và di chuyển cả hai handle. Before dùng `view.before_after` (Backslash) có sẵn. Y và các control Visualize Spots hoãn.
- **Hướng dẫn vi/en:** `06-retouch-da#xoa-vat-the` (Heal/Clone/Xóa, mẹo chia vùng lớn), `11-phim-tat` (H/C/R, Alt+click, [/] và Backslash).
- **A11y:** handle có nhãn đọc màn hình và toạ độ %, đường nối hai màu tương phản ≥ 3:1, trạng thái xử lý có văn bản. Người dùng xác nhận đề xuất R02 trước khi áp.

## 7. Dữ liệu & hợp đồng
- `contracts/heal.schema.json` — schema một phần tử `HealOp`. Phong bì `HealEnvelope` do SPEC-P02 định nghĩa tại `params.schema.json#/properties/heal`. SPEC-P13 dùng phong bì này tại `/heal` ở gốc sidecar v3 và snapshot.
- `contracts/heal_types.rs` — kiểu Rust và trait `HealEngine` cho v1. Khoá và lan truyền dirty dùng lại graph P02.
- `contracts/ipc-heal.md` — lệnh M06, IPC kiểu sinh, event theo phiên và ánh xạ lỗi.
- `contracts/models.lock.m06.json` — hồ sơ ứng viên AI đã hoãn, không nhập vào lock phát hành.

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** M01 (codec/dab/ngân sách nét), M04 (protect nếu sẵn có ở lúc chọn nguồn), P02 (node, params và khóa cache), P10 (GeomMap), P11/P12 (preview và export dùng chung N04R), P13 (sidecar/History), U04 (trước/sau), F04 (IPC), BLK-002/BLK-007 (ảnh và thiết bị để kiểm chứng).
- **FTO, RISK-018 / DEC-040 / DEC-067:** Legal rà soát Poisson và exemplar/PatchMatch trước Beta. Đường thuật toán liên quan giữ sau cờ, mặc định tắt trong bản phát hành cho tới khi có xác nhận bằng văn bản và qua kiểm chứng. Phương án thay thế nếu Legal yêu cầu cần CHG và cùng tiêu chí chất lượng. Chưa có kết luận FTO trong lần duyệt spec này.
- **Chất lượng và hiệu năng:** nền phức tạp có thể lộ mẫu lặp, vá lớn có thể chậm. T-M06-14/15 và ngân sách §5 quyết định thời điểm bật mặc định. Không thay ngưỡng để đạt gate.
- **AI, BLK-012:** chưa có xác nhận license dataset. DEC-064 chi phối cách v1 đáp ứng FR-075. Mô tả LaMa cũ trong SRS được đưa vào đợt đồng bộ tài liệu.

## 9. Câu hỏi mở (đã chốt)
- [x] Q1 — Giữ N04R sau N04N, trước N05 theo DEC-063/CHG-006 đã merge. Dùng `/heal/ops` của P02/P13 và chia sẻ thuật toán với R02 tại N15. Dữ liệu neo theo nguồn để chỉnh Develop và hình học hạ nguồn không tính lại vá.
- [x] Q2 — 1.0 dùng Remove cổ điển (`auto` phân giải `classic` theo DEC-064). AI hoãn vì thiếu xác nhận license dataset (BLK-012). Ứng viên giữ `dev_only: true`, `ship: false`.
- [x] Q3 — Hoãn Track B sau 1.0. Chỉ mở lại qua CHG khi có hướng dữ liệu sạch được Legal duyệt, vì v1 đã có đường Remove cổ điển.
- [x] Q4 — Hoãn spike LaMa/MI-GAN ONNX và DirectML cùng AI Remove. Khả năng chạy DFT, parity và hiệu năng còn phải đo khi đề xuất AI được mở lại.
- [x] Q5 — Giữ clean-room Poisson/exemplar và cổng FTO bằng văn bản theo DEC-067. Chặn bật mặc định trước rà soát và kiểm chứng. Phương án thay thế chỉ xem xét qua CHG nếu cần.
- [x] Q6 — Dùng Poisson trên RGB tuyến tính, CPU f64 tham chiếu. Giữ nhất quán với đầu vào N04R và kiểm chứng golden vùng tối. Miền log hoãn.
- [x] Q7 — Dùng ngưỡng patch bị tái dùng hơn 20 lần ≤ 5 % trên bộ kết cấu, PSNR và đánh giá mù ba retoucher theo AC-M06-06/16. Đo trực tiếp rủi ro lộ mẫu và giữ tiêu chí FR-075.
- [x] Q8 — Dùng hành động Backslash `view.before_after` đã đăng ký U01/U09. Hoãn Visualize Spots và phím Y vì FR-076 là Could. H/C/R dành cho scope Retouch. Y dành cho chia đôi của U04 trong v1.
- [x] Q9 — Giữ trần 1 000 thao tác và bbox Remove ≤ 25 % ảnh nguồn. Chặn nguyên tử để giữ ngân sách và gợi ý chia vùng lớn cho ca vượt trần.
- [x] Q10 — `heal_*` là IPC M06, dùng `auto`/`classic` ở biên và job theo phiên. `ret_blemish_apply` thuộc R02 với hợp đồng riêng. `ret_heal_spot` là tên cũ cần đồng bộ trong tài liệu API.
