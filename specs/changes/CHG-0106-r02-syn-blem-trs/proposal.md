---
id: CHG-0106
title: Ngưỡng TRS má trên fixture tổng hợp SYN-BLEM trong AC-R02-05 và REQ-R02-18
spec: SPEC-R02
status: Approved
owner: Imaging Lead
---
# CHG-0106 — Ngưỡng TRS má trên fixture tổng hợp SYN-BLEM

## Vấn đề

T-R02-06 bị chặn tại `TC-GOLD-BLM-001` bởi yêu cầu `TRS má ≥ 0,95` áp lên `SYN-BLEM` trong REQ-R02-18 và AC-R02-05 của [SPEC-R02](../../features/SPEC-R02-blemish-wrinkle-dark-circle/spec.md).

Theo [hợp đồng da §5](../../features/SPEC-R01-skin-smoothing/contracts/skin-common.md), `TRS = E(P_out) / E(P_in)` đo tỷ số biên độ trung bình có trọng số của dải `P = L − G_{0,006·W_f}(L)` trên hai tam giác má (`SKIN_PATCH_LEFT`, `SKIN_PATCH_RIGHT`, giãn 2× quanh tâm) tại thang chuẩn `W_f = 384 px`.

Fixture `SYN-BLEM` (`crates/literaw-testkit/tests/fixtures/syn_blem/scene.rs`) chồng lưới 5 × 8 gồm 40 đốm Gauss biên độ `ΔL = −0,12` (hoặc `−0,10`) Oklab với `σ ∈ {0,003; 0,005; 0,008; 0,012; 0,018}·W_f` lên nền `SYN-SKIN` (`seed = 2026`). Với cùng hình học mốc má của các bài đo `SYN-SKIN` (`crates/literaw-retouch/tests/skin_metrics.rs`), nhiều đốm tối có `σ` nằm ngay trong dải `P` (`σ_P = 0,006·W_f`) rơi trực tiếp vào vùng má. Vì `P_in = P_clean + P_blemish` còn biên độ nền `P_clean` của `SYN-SKIN` nhỏ, riêng các đốm giả lập đã làm tăng mẫu số `E(|P_in|)` thêm 5,9 % (22 điểm mặc định level 2/3) đến 9,6 % (25 điểm da hợp lệ) tại `W_f = 560 px`.

Hệ quả là ngay cả **oracle lý tưởng** — thay đúng các pixel thuộc đĩa vá bằng nền `SYN-SKIN` sạch gốc (không mất bất kỳ vi kết cấu da nào) — cũng cho `TRS < 0,95` trên `SYN-BLEM`: không thuật toán vá giữ nguyên kết cấu da tự nhiên nào có thể đạt `TRS ≥ 0,95` khi xóa các đốm tối đó mà không phóng đại dải `P` vượt quá da sạch.

## Số đo

Chạy lớp `BlemishNode` (`crates/literaw-core/src/nodes/retouch/blemish.rs`, gọi `apply_spot` và `CpuHealEngine` của M06) trên `SYN-BLEM` tại hai độ phân giải: `448 × 448` (`W_f = 384`, thang đo `measure_skin`) và `640 × 640` (`W_f = 560`, cỡ chuẩn của `TC-UNIT-BLM-001` và `TC-UNIT-BLM-002` trong `[512, 1024]`).

So sánh bốn đại lượng `TRS` từ cùng hàm `measure_skin`:
- **TRS thực đo (`before → after`):** đúng công thức `skin-common.md` §5.
- **Oracle đĩa vá (`before → clean_on_disks`):** thay đúng các pixel bị lớp `blemish` sửa bằng nền `SYN-SKIN` sạch gốc; là cận trên tự nhiên của phép xóa đốm không làm phẳng da.
- **Oracle toàn ảnh (`before → clean`):** so `SYN-BLEM` với nền `SYN-SKIN` sạch hoàn toàn.
- **Da sạch → sau vá (`clean → after`):** đo mức giữ kết cấu so với da sạch thực tế.

| Kịch bản (`SYN-BLEM`) | Số điểm vá | Biên ΔE00 (≤ 1,5) | Vượt biên \|ΔL\| (≤ 0,02) | `E(P)` đĩa/vành (`[0,7; 1,3]`) | TRS thực đo (≥ 0,95) | Oracle đĩa vá | Thực đo / Oracle | Da sạch → sau vá |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `448×448`, `W_f=384`, đủ 25 điểm da | 25 | 0,211378 | 0,015078 | `0,7028–1,1720` | **0,921636** | **0,924801** | 0,996577 | 1,030128 |
| `448×448`, `W_f=384`, mặc định level 1 | 14 | — | — | — | 0,983785 | 0,983505 | 1,000284 | 1,099592 |
| `448×448`, `W_f=384`, mặc định level 2/3 | 22 | — | — | — | **0,949774** | 0,951305 | 0,998391 | 1,061579 |
| `640×640`, `W_f=560`, đủ 25 điểm da | 25 | 0,143472 | 0,007299 | `0,7137–1,2096` | **0,911048** | **0,912839** | 0,998038 | 1,034984 |
| `640×640`, `W_f=560`, mặc định level 1 | 14 | — | — | — | 0,981176 | 0,981093 | 1,000085 | 1,114653 |
| `640×640`, `W_f=560`, mặc định level 2/3 | 22 | — | — | — | **0,940992** | **0,944066** | 0,996744 | 1,069002 |

Oracle toàn ảnh (`before → clean`): `0,894681` tại `W_f = 384` và `0,880253` tại `W_f = 560`.

Tái lập bằng:
- `cargo test -p literaw-testkit --test blemish_golden -- --nocapture` (thất bại tại `assert!(worst_trs >= 0.95)` với `worst default cheek TRS 0.94099224`).
- Phần node của `TC-INT-BLM-002` đã xanh: `cargo test -p literaw-core --test retouch_blemish_node -- --nocapture` (2/2 pass, tile/full `ΔE00 max = 0,000000`, tắt điểm `ΔE00 max = 0,000000`).

## Đề xuất chờ duyệt

Tương tự tiền lệ [CHG-0082](../CHG-0082-r01-highpass-band-metrics/proposal.md), giữ nguyên hoàn toàn gate ảnh thật và thuật toán vá, chỉ làm rõ phép đo trên fixture tổng hợp `SYN-BLEM`:

1. **Giữ nguyên gate trên ảnh thật (bộ G3):** REQ-R02-18 và AC-R02-05 vẫn yêu cầu `TRS má ≥ 0,95` trên ảnh chân dung thật G3 (khi có bộ ảnh có release ở T-R02-12); giữ nguyên định nghĩa TRS của `skin-common.md` §5, giữ nguyên `apply_spot` và `BlemishNode`.
2. **Tiêu chí TRS cho `TC-GOLD-BLM-001` trên `SYN-BLEM`:**
   - Giữ nguyên các ngưỡng biên và kết cấu từng điểm: trung bình vành `[1,4r; 1,8r]` `ΔE00 ≤ 1,5`, bước qua biên `1,6r` `|ΔL| ≤ 0,02`, tỷ số năng lượng đĩa/vành `E(P) ∈ [0,7; 1,3]` (REQ-R02-11).
   - Thay điều kiện `TRS(before → after) ≥ 0,95` trên riêng `SYN-BLEM` bằng hai kiểm tra chống làm phẳng da và một chặn hồi quy:
     - `TRS(clean SYN-SKIN → after) ≥ 0,95` ở mọi mức (đảm bảo không làm phẳng nền da sạch);
     - `TRS(before → after) / TRS(before → oracle_disks) ≥ 0,98` ở mọi mức và ở bài vá đủ 25 điểm (bám sát oracle da sạch trong 2 %);
     - Chặn hồi quy `TRS(before → after)` trên `SYN-BLEM`: `≥ 0,97` (level 1), `≥ 0,93` (level 2/3), `≥ 0,90` (25 điểm) tại `W_f = 560` và `W_f = 384`.
3. **Phương án khác (để cân nhắc):** bổ sung một cảnh tổng hợp mật độ đốm thực tế (ví dụ 3–5 đốm trên nền `SYN-SKIN`) để kiểm `TRS(before → after) ≥ 0,95` cùng với bài đo biên trên `SYN-BLEM`. Không sửa `fixtures/syn_blem/scene.rs` và không dịch mốc má để ép đạt.

## Ảnh hưởng

- AC-R02-05, REQ-R02-18 (chỉ phần đo trên `SYN-BLEM`; gate bộ G3 giữ nguyên), `TC-GOLD-BLM-001` (`crates/literaw-testkit/tests/blemish_golden.rs`), `verification.md`, T-R02-06.
- Không đổi mã sản phẩm (`literaw-retouch`, `literaw-core`).

## Duyệt

Tech Lead duyệt ngày 2027-01-01 theo ủy quyền của chủ dự án, với điều kiện:

- Mục 1 giữ nguyên: ảnh thật (G3) vẫn cần `TRS má ≥ 0,95`.
- Mục 2 được dùng cho `SYN-BLEM`. `TRS(clean → after)` không đủ làm bằng chứng một mình vì các đốm không vá đẩy nó lên trên 1; tỷ số so với oracle đĩa vá ≥ 0,98 là điều kiện chính.
- Mục 3 là **bắt buộc**, không phải phương án khác: thêm cảnh tổng hợp 3–5 đốm trên nền `SYN-SKIN`, ở cả `W_f = 384` và `W_f = 560`, và `TRS(before → after) ≥ 0,95` phải đạt ở mọi mức. Chọn kích thước và biên độ đốm trước khi đo, không chỉnh để đạt.
