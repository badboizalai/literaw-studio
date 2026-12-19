---
id: CHG-0017
title: Duyệt SPEC-P08-profile-lut (đóng câu hỏi mở Q-P08-01..08, đồng bộ hợp đồng, Draft→Approved)
spec: SPEC-P08-profile-lut
status: Approved
owner: Tech Lead
---
# CHG-0017 — Duyệt SPEC-P08-profile-lut (Gate S1/S2)

> Thực hiện theo ủy quyền duyệt của chủ dự án (tiền lệ `8dd2b61` / `CHG-0001`). Toàn bộ câu hỏi mở `Q-P08-01`…`Q-P08-08` trong `specs/features/SPEC-P08-profile-lut/spec.md` được đóng, đối chiếu chéo với mã nguồn đã merge (`crates/`) và các spec đã `Approved` (`SPEC-F04`, `SPEC-F05`, `SPEC-P01`…`SPEC-P05`, `SPEC-P13`), sau đó chuyển `SPEC-P08` sang `Approved` (`spec.md` v0.3, `plan.md` v0.2, `tasks.md` `Active`). Không sửa bất kỳ spec đã `Approved` nào, không sửa `specs/README.md` hay `docs/14-spec-driven/06_CONSISTENCY_DECISIONS.md` (để đợt đồng bộ sau).

## 1. Quyết định đóng câu hỏi mở (Q-P08-01…08)

| Câu hỏi | Quyết định | Căn cứ & tác động |
|---|---|---|
| **Q-P08-01** (LUT 33³ `.lut33` vs native tới 65³) | **Chấp nhận lưu native tới 65³ (`f32`, `rgba32float`), bỏ cache `.lut33`**; chỉ resample tetrahedral về 65³ khi `N > 65`. | Đã chốt bởi `DEC-060`; đạt `NFR-037`/`IMP-GPU-012` với LUT 65³ phổ biến (VRAM 4,4 MB/LUT, cache LRU 4 LUT ≤ 18 MB). Spike đo ΔE resample 129→65 (`S-P08-1`) chuyển sang `verification.md`; đồng bộ `03_COLOR_SCIENCE` §4 và `IMP-COL-004` qua CHG tài liệu (T-P08-15). |
| **Q-P08-02** (Thứ tự & Amount khi có cả `film_sim` và `lut_id`) | **Giữ theo spec (`REQ-P08-11`, `plan.md` §2.8):** áp `film_sim` (100 %) → `lut_id`, `look.amount` và `look.skin_protect` áp trên kết quả cả chuỗi so với đầu vào N13; `amount = 0` bỏ qua toàn bộ N13 (bit-identical). | Nhất quán `SPEC-P02` `params/2` (chỉ có 1 trường `look.amount`, không thêm `film_sim_amount`). Tooltip `edit.profile.lut_amount` ghi rõ điều khiển cường độ Look/LUT. |
| **Q-P08-03** (Không gian log của hãng: S-Log3, F-Log, V-Log, LogC) | **Ngoài phạm vi 1.0 (hoãn v1.x).** 1.0 chỉ hỗ trợ `display_srgb`, `display_rec709_g24`, `scene_log_literaw` (nội bộ). | Phương án thận trọng nhất, phù hợp phạm vi chỉnh ảnh RAW 1.0 và tránh rủi ro bản quyền/nhãn hiệu trước khi Legal duyệt whitepaper từng hãng (Hiến chương 9.3). |
| **Q-P08-04** (Sự kiện báo LUT thiếu) | **Dùng `dev://degraded{sessionId, reason:"lut_missing", path}`** (với `path` = JSON Pointer `"/look/lut_id"` hoặc `"/look/film_sim"`, không truyền đường dẫn OS — Hiến chương 1.4), không tạo event/namespace mới. | Nhất quán `DEC-028`, `CHG-009` (`gpu_switch`), `SPEC-P02` (`ai_cpu_fallback`), `SPEC-L01`/`SPEC-L03`/`SPEC-P09`. Cần CHG nhỏ bổ sung `DegradeReason::LutMissing` + `path?: Option<String>` vào `SPEC-F04` (`events.rs`, `events.md`, tăng minor `apiVersion` theo `REQ-F04-20`) trước khi hiện thực `T-P08-10`. |
| **Q-P08-05** (Ánh xạ `look.skin_protect` → `edit.hsl.skin_protect` & đơn vị) | **Giữ ánh xạ `edit.hsl.skin_protect`** và đơn vị số nguyên `0..100` (`%`). | Khớp `SPEC-P02` `params.schema.json` đã `Approved` và chuỗi hiện có trong `locales/{vi,en}.json` ("khi áp preset hoặc LUT"). `SPEC-L01` nhân 100 khi dựng preset từ dữ liệu nghiên cứu 0–1; `T-P08-15` bổ sung `edit.hsl.skin_protect_scope` và gỡ ví dụ tên nền tảng theo `DEC-096`. |
| **Q-P08-06** (Chủ sở hữu `FR-045` profile cơ bản theo hãng) | **`FR-045` thuộc `profile.id` tại N06 (`SPEC-P04`)**, nội dung dựng từ dữ liệu đo ColorChecker ở `IMP-COL-006` (mẫu `camera_*`/`vn_*` trong P02, không sao chép profile hãng). **`SPEC-P08` (N13)** chỉ sở hữu lớp look sáng tạo / khung film sim (`FR-046` v1, `FR-047`, `FR-048`). | Khớp RTM hiện hành (`FR-045` → `SPEC-P04`), `SPEC-P04` (`REQ-P04-07`, `REQ-P04-18`), và vị trí N06 (trước tone) vs N13 (sau grading). |
| **Q-P08-07** (Illuminant Lab của `protect_weight` & hợp nhất P05) | **Xác nhận CIELAB D50 (Bradford từ D65, tái dùng `literaw_color::{cat, measure}`) và chuẩn hóa `Y = 0,18`.** P08 sở hữu `literaw_color::skin::protect_weight` (`DEC-037`/`DEC-058`) cho N13. | Không sửa `SPEC-P05` đã `Approved` (đang dùng `SkinBand` v1 Oklab 58° cho N10/N11 và đã merge `SKIN_BAND_V1`). Việc hợp nhất P05 sang `protect_weight` theo `DEC-058` đi qua CHG riêng vào P05 sau hiệu chỉnh `IMP-COL-008` (`T-P08-15`). |
| **Q-P08-08** (Giới hạn kích thước 3D `.cube` 129 vs 256) | **Giữ giới hạn parse 3D `N ≤ 129`** (lưu native ≤ 65, resample `65 < N ≤ 129` → 65). | Đã chốt bởi `DEC-060`, khớp `TC-UNIT-PRESET-017` và giới hạn tệp 64 MiB (`NFR-032`; LUT 256³ ASCII vượt xa 64 MiB). |

## 2. Đồng bộ hợp đồng, mã nguồn đã merge & `tasks.md`

- **Đường dẫn crate IPC (`src-tauri/` → `crates/literaw-app/src/ipc/`):** cập nhật `plan.md` §2.1, `spec.md` §7, `tasks.md` (`T-P08-10`, `T-P08-12`) khớp cây mã đã merge (`crates/literaw-app/src/ipc/{commands.rs,events.rs}`) và quy tắc `DEC-162` (đặt `pub` command trong `ipc::commands`, không dùng `#[specta::specta]`, truyền bytes thô cho `look_import_lut_bytes` thay vì base64 theo `REQ-F04-12`).
- **Hợp đồng `E_INVALID_ARG` (`DEC-154`):** làm rõ trong `REQ-P08-02`/`REQ-P08-03` rằng wire `IpcError` luôn có `code = E_INVALID_ARG`, `messageKey = "common.error.invalid_arg"` (suy dẫn 1-1 bởi `ErrorCode::message_key` trong `crates/literaw-app/src/ipc/error.rs`), kèm `params: {path: "lut"|"hald", reason, line?}` để UI hiển thị thông điệp miền `common.error.lut_invalid` / `common.error.hald_invalid` (cùng mẫu `common.error.profile_invalid` của `SPEC-P04`, không thêm mã mới vào `SPEC-F04`).
- **Tương thích `curvespace` (`SPEC-P06`):** làm rõ trong `REQ-P08-06`, `plan.md` §2.6, `T-P08-06` rằng `curvespace::encode` (P06) trả `q = Ẽ(y)` (đã qua OETF sRGB), nên N13 dùng phần tuyến tính DRT v1 `y = Ẽ⁻¹(q)` (hoặc trực tiếp `M_in⁻¹·T(v⁺)`) để không áp OETF hai lần.
- **Tương thích `DevelopParams` (`SPEC-P02` `params/2`):** cập nhật tham chiếu `P02 v1` → `P02 params/2` (`look.{lut_id, amount, skin_protect, film_sim, skin_protect_scope}`); trong `contracts/lut_types.rs` bổ sung `specta::Type`, ghi chú tái dùng `literaw_core::params::SkinProtectScope`, và thêm `LookResolved::apply_with_color_stack` khớp `REQ-P08-30` & `look_uniforms.wgsl`.
- **Thư mục lưu trữ (`DEC-132`):** giữ `%APPDATA%/LiteRAW/luts/` cho tài nguyên người dùng (tương đồng DCP P04 và preset L01) và ghi rõ truy vấn qua `AppPaths`.
- **Hoàn chỉnh `tasks.md`:**
  - Sửa dependency không tồn tại của `T-P08-16` sang `T-P02-24` (đã tồn tại trong `SPEC-P02/tasks.md`).
  - Bổ sung dependency thiếu: `T-P08-03` thêm `T-P08-11` (`hald_parse`); `T-P08-05` thêm `T-P06-02` (`perceptual_luma`); `T-P08-10` thêm `T-F04-05` (`events.rs`); `T-P08-12` thêm `T-P08-11` (import Hald) và đổi từ job dài sang `spawn_blocking` (≤ 200 ms, không thêm `JobKind` vào F04); `T-P08-15` thêm `T-P08-16` và key `edit.hsl.skin_protect_scope`.
  - Thay `TC-UNIT-PIPE (cache key N13)` (thiếu mã số) bằng `TC-UNIT-PARAM-008` và `TC-UNIT-PRF-008` trong `AC-P08-12`, `T-P08-16`, `verification.md`; cụ thể hóa đường dẫn tệp test trong `Files:` của các task `T-P08-05/06/07/09/10/11/12/16`.
  - Chuyển front matter `tasks.md` sang `status: Active` (theo `speclint.rules.yaml` chỉ cho phép `Draft|Active|Done`; toàn bộ 16 task giữ `Trạng thái: Todo`).

## 3. Rủi ro còn lại & hạng mục theo dõi

1. **Mở rộng `SPEC-F04` cho `lut_missing`:** `T-P08-10` cần một CHG cộng thêm nhỏ vào `SPEC-F04` (`DegradeReason::LutMissing` + `path?: Option<String>`) trước khi sửa `crates/literaw-app/src/ipc/events.rs`.
2. **Hai định nghĩa dải da tồn tại song song tạm thời:** `SPEC-P05` (`Approved`, `SKIN_BAND_V1` Oklab 58° ở N10/N11) và `SPEC-P08` (`protect_weight` Lab D50 48°, `DEC-037`/`DEC-058` ở N13) cùng tồn tại cho tới CHG hợp nhất sau hiệu chỉnh `IMP-COL-008`.
3. **Đồng bộ tài liệu kiến trúc/API:** `03_COLOR_SCIENCE.md` §4 / `IMP-COL-004` (`.lut33` → native 65³) và `05_API_CONTRACTS.md` §8 (`preset_import_lut`/`lut_list` → `look_*`) sẽ đồng bộ trong `T-P08-15` / `T-P08-12`.
4. **Đo xác minh `S-P08-1`:** sai số ΔE resample 129→65 và VRAM thực tế trên GPU kiểm chứng tại `verification.md` §3.
