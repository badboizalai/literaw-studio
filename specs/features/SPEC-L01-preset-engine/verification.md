---
id: VER-L01
spec: SPEC-L01
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-L01 (Preset engine)

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-L01-01 | REQ-L01-01, REQ-L01-14, REQ-L01-15 | TC-UNIT-PRESET-001, TC-UNIT-PRESET-005, TC-UNIT-PRESET-006, TC-UNIT-PRESET-020 | Một phần: TC-001/005/006/020 đạt (40 tệp hợp lệ, 60 tệp hỏng đúng `reason`/`pointer`); fuzz `preset_parse` 1 giờ chờ job nightly | `cargo test -p literaw-preset` (`tests/types.rs`, `tests/preset_set.rs`); `.github/workflows/fuzz.yml` |
| AC-L01-02 | REQ-L01-02, REQ-L01-03 | TC-UNIT-PRESET-021 | Một phần: TC-021 đạt phần phân lớp/nhóm lá; chặn ghi path `never` khi lưu chờ task lưu preset | `cargo test -p literaw-preset` (`tests/types.rs`) |
| AC-L01-03 | REQ-L01-04, REQ-L01-05, REQ-L01-06 | TC-UNIT-PRESET-003, TC-UNIT-PRESET-004, TC-UNIT-PRESET-022 | Đạt cho `resolve()` (proptest 10 000 ca) và `preset_apply` (một patch, một entry, Amount 0 giữ nguyên A) | `cargo test -p literaw-preset` (`tests/resolve.rs`), `cargo test -p literaw-app --test preset_apply` |
| AC-L01-04 | REQ-L01-07, REQ-L01-08 | TC-INT-PRESET-001, TC-INT-PRESET-002 | Đạt. Gộp đến 3 000 ms, giữ `old`, cập nhật Amount, về 0 rồi áp lại. Mở lại dựng A từ entry gốc. Đã kiểm tra cả 4 lý do tách. Với 200 entry, một lần đo WSL2 debug mất 0,894 ms gồm đọc preset và xử lý lệnh. | `cargo test -p literaw-app --test preset_apply -- --nocapture`, `cargo test -p literaw-io --lib preset_amount_window` |
| AC-L01-05 | REQ-L01-09 | TC-UNIT-PRESET-023, TC-E2E-PRESET-001 | TC-UNIT-PRESET-023 đạt cho chọn nhóm, WB, bảo vệ da và `fit_crop` 4:5 trong cùng patch. TC-E2E-PRESET-001: nửa Vitest đạt (nhóm opt-in tắt mặc định, chỉ áp nhóm đã tích, bàn phím); nửa Playwright chạy ở CI (`e2e/preset/preset.spec.ts`). | `cargo test -p literaw-app --test preset_apply`, `pnpm test` (`ui/tests/preset`), `pnpm e2e` |
| AC-L01-06 | REQ-L01-10, REQ-L01-11 | TC-GOLD-PRESET-001, TC-UNIT-PRESET-024 | Đạt trên chart tổng hợp (chờ duyệt golden): 3 ca TC-UNIT-PRESET-024 đạt; TC-GOLD-PRESET-001 đạt 18 ca 3 preset × Amount 50/100/150 × G3/G7 (ΔE00 mean ≤ 0,0001, p95 ≤ 0,0001, SSIM ≥ 0,9999), SYN-LOOK `skin_protect = 60` giữ toàn bộ 30 pixel da DEC-037(1) ở Δh_ab ≤ 8°, `color_stack` với HSL orange −30 giảm Δh_ab 57,4 % (0,545° vs 1,280°), nền `w = 0` bit-identical | `cargo test -p literaw-preset --test skin`, `cargo test -p literaw-testkit --test preset_golden -- --nocapture` |
| AC-L01-07 | REQ-L01-12 | TC-UNIT-PRESET-025, TC-E2E-PRESET-002 | Một phần: TC-025 đạt (hệ số retouch và `skin_protect` dừng ở t = 1; `amount_default = 120` bị từ chối); TC-E2E-PRESET-002: nửa Vitest đạt (131 % hiện cảnh báo, 130 % không, không chặn áp); nửa Playwright chạy ở CI | `cargo test -p literaw-preset` (`tests/resolve.rs`), `pnpm test`, `pnpm e2e` |
| AC-L01-08 | REQ-L01-13 | TC-UNIT-PRESET-026 | Đạt | `cargo test -p literaw-preset` (`tests/resolve.rs`) |
| AC-L01-09 | REQ-L01-16, REQ-L01-26 | TC-INT-PRESET-003 | Đạt trên WSL. Lưu đủ lá theo nhóm, gồm mặc định theo loại nguồn và WB opt-in. Lọc dữ liệu ảnh, xuất hiện ngay trong thư viện, từ chối đường dẫn sai. Tiến trình con bị dừng giữa lúc ghi tệp tạm và thư viện không thấy preset dở dang. JSON xuất một preset, giữ ID LUT và không ghi đè tệp đích. | `cargo test -p literaw-app --test preset_save` |
| AC-L01-10 | REQ-L01-17 | TC-INT-PRESET-004, TC-PERF-PRESET-001 | Đạt | `cargo test -p literaw-preset --test library`, `cargo test -p literaw-app --lib preset::library_commands`, `cargo bench -p literaw-preset --bench search` |
| AC-L01-11 | REQ-L01-18, REQ-L01-19 | TC-PERF-PRESET-002, TC-INT-PRESET-005 | Một phần. TC-INT-PRESET-005 đạt trên WSL với hàm render giả: 20 lần rê chuột ở L3 đúng P(t), params/History/sidecar không đổi, preset sau hủy preset trước, rời chuột trả khung thật; thumbnail JPEG 256 px, cache trúng cả khi mở lại, nhường khung tương tác, thumbnail đóng gói hoặc ô giữ chỗ khi chưa mở ảnh. TC-PERF-PRESET-002 chưa đo trên Tier B: app chưa có bộ dựng ảnh thật và UI duyệt preset. | `cargo test -p literaw-app --test preset_preview`, `cargo test -p literaw-app --lib preset::thumb`, `e2e/perf/preset_hover.spec.ts` (chưa chạy) |
| AC-L01-12 | REQ-L01-20, REQ-L01-22 | TC-INT-PRESET-006, TC-GOLD-PRESET-002 | Hai ca tích hợp đạt: kiểm SHA-256, từ chối Hald và tệp lỗi, nhập LUT một lần, ghi lại `look.lut_id`. Áp preset bỏ qua LUT thiếu qua `ApplyReport.skipped`. Golden CPU LUT 33³ đạt ΔE00 tối đa 0,000000 (ngưỡng 0,05). Chờ Imaging duyệt riêng. | `cargo test -p literaw-preset --test assets`, `cargo test -p literaw-app --test preset_apply`, `cargo test -p literaw-testkit --test preset_lut_golden -- --nocapture` |
| AC-L01-13 | REQ-L01-21 | TC-INT-PRESET-007, TC-UNIT-PRESET-027 | Một phần. TC-INT-PRESET-007 đạt trên WSL: pack ký bằng khóa test là “đã xác minh”, pack không ký hoặc ký bằng khóa lạ cần xác nhận và chưa ghi gì; cài, thay thế, gỡ, phục hồi khi bị dừng giữa chừng; LUT lỗi thì hoàn tác cả lần cài; preset user giữ nguyên. TC-UNIT-PRESET-027: 25 pack độc bị từ chối, không để lại tệp. Fuzz `pack_parse` 61 giây (1 035 667 lượt) không lỗi; lượt 1 giờ chờ job nightly. | `cargo test -p literaw-preset --test pack`, `cargo test -p literaw-app --lib preset::pack_commands`, `.github/workflows/fuzz.yml` |
| AC-L01-14 | REQ-L01-23, REQ-L01-27 | TC-E2E-PRESET-003, TC-UNIT-PRESET-028 | Một phần: TC-UNIT-PRESET-028 đạt (`pnpm i18n:check` 0 lỗi, `pnpm i18n:gen:check` xanh, `pnpm test` xanh); TC-E2E-PRESET-003 đạt phần Playwright bàn phím/ARIA vi & en (`e2e/preset/a11y.spec.ts`: listbox `aria-activedescendant`, Home/ArrowDown/Enter, Amount `Shift+ArrowRight` 5 %, tên user "Cưới mộc" nguyên văn, nhãn pack dạng chữ); kiểm đọc NVDA trên Windows để mở | `pnpm i18n:check`, `pnpm i18n:gen:check`, `pnpm test`, `pnpm e2e e2e/preset/` (`e2e/preset/a11y.spec.ts`) |
| AC-L01-15 | REQ-L01-24, REQ-L01-25 | TC-PERF-PRESET-003, TC-UNIT-PRESET-002 | Một phần. Snapshot canonical “Tone kem” đạt trên WSL, gồm thứ tự khóa và EV theo step. Phần criterion P(t) của TC-PERF-PRESET-003 đạt trên máy dev. Harness E2E kéo Amount → frame (`e2e/perf/preset_amount.spec.ts`) đã sẵn sàng (tự bỏ qua khi thiếu `LITERAW_E2E_CDP`); đo thực tế Tier A/B/C Windows và đối chiếu Windows/Linux để mở. | `cargo test -p literaw-app --test preset_save`, `cargo bench -p literaw-preset --bench resolve`, `e2e/perf/preset_amount.spec.ts` |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| P(t) 200 path | ≤ 0,5 ms | ≈ 0,027 ms (96 path = mọi lá preset của schema, 4 curve × 16 điểm) | Máy dev WSL2 (chưa đo Tier B) | Đạt trên máy dev |
| Kéo Amount → frame | p95 ≤ 16/33/60 ms (A/B/C) | Chưa đo (harness `e2e/perf/preset_amount.spec.ts` sẵn sàng; chờ nối render thật T-P11-15 và máy Windows Tier A/B/C) | Chờ Windows Tier A/B/C | Chưa kết luận |
| Hover → frame đầu | ≤ 150 ms p95 Tier B | Chưa đo render. Riêng phần host (lệnh → bắt đầu khung): p95 ≈ 2,2 ms, bản debug | Máy dev WSL2 | Chưa kết luận |
| Thumbnail 256 px | ≤ 150 ms/preset | Chưa đo node graph. Riêng phần host (thu nhỏ, JPEG, ghi cache): p95 ≈ 11 ms, bản debug | Máy dev WSL2 | Chưa kết luận |
| Tìm 2 000 preset | ≤ 100 ms p95 | ≈ 0,010 ms (text), ≈ 0,042 ms (tag) | Máy dev WSL2 | Đạt trên máy dev |
| Nạp thư viện 2 000 | ≤ 300 ms (nền) | ≈ 65,1 ms (quét song song luồng nền) | Máy dev WSL2 | Đạt trên máy dev |
| Golden preset đủ chuỗi | ΔE00 mean ≤ 0,15 · p95 ≤ 0,5 · SSIM ≥ 0,995 | ΔE00 mean ≤ 0,0001 · p95 ≤ 0,0001 · SSIM ≥ 0,9999 (18 ca 3 preset × 50/100/150 × G3/G7 tổng hợp); SYN-LOOK Δh_ab ≤ 8°; `color_stack` giảm 57,4 % | Máy dev WSL2 | Đạt (chờ Imaging + Trend Curator duyệt) |

## 3. Golden/Ảnh
- Golden mới `testdata/golden/preset/manifest.json` (3 preset fixture `soft_tone`, `cool_shadows`, `bright_color` × Amount 50/100/150 trên G3/G7 tổng hợp; `skin_protect` SYN-LOOK + `color_stack`; preset kèm LUT trong `preset_lut_golden.rs`) — người duyệt: ___ (chờ Imaging + Trend Curator)

## 4. i18n / Tooltip / Guide / A11y
- [x] vi/en đủ key  - [x] tooltip ≤ 80 ký tự  - [x] guide `09-preset-va-ngu-canh`  - [ ] bàn phím/NVDA/tương phản (bàn phím & ARIA vi/en đạt qua `e2e/preset/a11y.spec.ts`; NVDA trên Windows để mở)

## 5. Hiến chương
- [ ] Điều 1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12 liên quan đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Q1–Q9 đã chốt (CHG-0051).
- CHG cộng thêm P02/P13 (cửa sổ gộp 3 s cho `source = preset`, `label_params` trong `ParamChange`/`ParamChangeLite`): CHG-0056 (P13) và CHG-0057 (P02) đã duyệt. T-L01-05 truyền `ParamChange.label_params` bên cạnh `ParamChangeLite` qua `History::record_with_label_params` để giữ tương thích với các nơi khởi tạo ngoài phạm vi task.
- TC-UNIT-PRESET-001 (round-trip) đạt ở T-L01-01, TC-005/006/020 đạt ở T-L01-03; AC-L01-01 còn chờ fuzz `preset_parse` 1 giờ (nightly).
- T-L01-02 đã sinh bộ fixture PRESET-SET tất định (`crates/literaw-preset/tests/fixtures/{valid,invalid,manifest.json}`, 40 hợp lệ + 60 hỏng, khóa SHA-256) và viết 10 test đỏ (`#[ignore]`) cho TC-UNIT-PRESET-003…006, 020, 022…026 (`tests/preset_set.rs`, `tests/ac_red_tests.rs`), bật lần lượt: TC-005/006/020 đã bật ở T-L01-03; TC-003/004/022/025/026 đã thay bằng test thật trong `tests/resolve.rs` ở T-L01-04; TC-023 đã có test thật trong `literaw-app/tests/preset_apply.rs` ở T-L01-05 (khung cũ vẫn bỏ qua); TC-024 đã có test thật trong `crates/literaw-preset/tests/skin.rs` ở T-L01-07 (khung cũ vẫn bỏ qua).
- `color_stack` ở N13 (T-P08-16) đã nối và kiểm trong `preset_golden.rs` (giảm Δh_ab 57,4 % trên chart tổng hợp G3); ảnh thật G3/G7 bổ sung khi testdata có bộ ảnh cấp phép.
- T-L01-14: kiểm đọc NVDA trên Windows và đo p95 kéo Amount → frame (`e2e/perf/preset_amount.spec.ts`) trên Tier A/B/C Windows để mở (máy Windows đang chờ kiểm tra ổ C: và `open_image` chưa nối bộ dựng ảnh thật T-P11-15).
- Khóa công khai ký pack: chủ dự án cấp trước phát hành (`PACK_PUBKEYS` đang rỗng); tới lúc đó mọi pack hiện "không rõ nguồn".
- Pack (T-L01-11): preset trùng id với preset ngoài pack được đổi id khi cài để không che preset của người dùng. Gỡ pack giữ LUT đã nhập vì ảnh đã chỉnh có thể còn dùng. `min_app_version` được đọc nhưng chưa có REQ nên chưa chặn.
- REQ-L01-10 (cảnh báo khi lưu preset color/look không có P > 0 vào pack): hiện chỉ ghi log, vì contract `preset_export` trả `null`. Muốn hiện trên UI cần CHG hoặc T-L01-12 tự kiểm từ `preset_get`.
- T-L01-10: app chưa có node graph để dựng ảnh (`open_image` chưa nối bộ giải mã và bộ dựng thật), nên trong app `preset_preview` trả `E_INVALID_STATE` và `literaw://preset-thumb` trả ô giữ chỗ. Khi nối, truyền các pass của node graph vào `PresetThumbs::new` (`main.rs`); hover dùng sẵn `ImageLoad::render`. Phép đo plan §6 (LUT 65³ + glow, Tier B) làm lúc đó.
- Khóa cache thumbnail gồm bốn phần của REQ-L01-19, thêm danh tính ảnh (id, kích thước, thời điểm sửa tệp) và hash P(amount), để hai ảnh cùng params không dùng chung thumbnail và LUT mới nhập có hiệu lực.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___
