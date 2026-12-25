# 02 — Kế hoạch Unit Test — LiteRAW Studio

- **Mục đích:** Liệt kê test case unit cụ thể (TC-UNIT-xxx) theo crate/module, kèm ví dụ code.
- **Phạm vi:** Rust crates (`lr-color`, `lr-curves`, `lr-preset`, `lr-pipeline`, `lr-io`, `lr-ai` pre/post, `lr-update`) và frontend TS (Vitest).
- **Chủ sở hữu:** QA + Tech Lead + Frontend
- **Trạng thái:** Draft
- **Liên kết:** `01_TEST_STRATEGY.md`, `03_INTEGRATION_TEST_PLAN.md`, `../06-research/06_FEATURE_MATRIX.md`

Quy ước: ID `TC-UNIT-<MODULE>-nnn`; Pri: H/M/L; Loại: E (example), P (property), S (snapshot), F (fuzz). Dung sai float: `1e-5` (f32) trừ khi ghi khác.

---

## 1. `lr-color` — Màu & cân bằng trắng

| ID | Mô tả | Kỳ vọng | Loại | Pri |
|---|---|---|---|---|
| TC-UNIT-COLOR-001 | WB: temp 5500K/tint 0 là identity trên camera D55 | Hệ số = [1,1,1] ± 1e-4 | E | H |
| TC-UNIT-COLOR-002 | WB: tăng temp làm R/B gain tăng dần đơn điệu | gain_R/gain_B đơn điệu theo temp | P | H |
| TC-UNIT-COLOR-003 | WB từ multipliers camera as-shot → temp/tint → ngược lại | Round-trip sai số <= 20K, tint <= 1 | P | H |
| TC-UNIT-COLOR-004 | Chuyển ma trận camera→XYZ(D50)→Rec.2020→sRGB (DEC-019, Q-P04-01) cho D65 white | (1,1,1) ± 1e-4 | E | H |
| TC-UNIT-COLOR-005 | Ma trận 3x3 khả nghịch: M · M⁻¹ = I | sai số < 1e-5 | P | H |
| TC-UNIT-COLOR-006 | Bradford adaptation D65→D50→D65 round trip | ΔE2000 < 0.01 | E | M |
| TC-UNIT-COLOR-007 | sRGB OETF/EOTF round-trip toàn dải [0,1] | sai số < 1e-6 | P | H |
| TC-UNIT-COLOR-008 | Display P3, ProPhoto transfer function round-trip | < 1e-5 | P | M |
| TC-UNIT-COLOR-009 | Gamut clipping: giá trị ngoài sRGB được map giữ hue (không đổi dấu kênh) | hue lệch < 1° | E | M |
| TC-UNIT-COLOR-010 | ΔE2000: kiểm theo bộ dữ liệu Sharma (34 cặp) | sai số <= 1e-4 so bảng tham chiếu | E | H |
| TC-UNIT-COLOR-011 | RGB→Lab→RGB round-trip với 10^5 mẫu ngẫu nhiên in-gamut | ΔE2000 < 1e-3 | P | H |
| TC-UNIT-COLOR-012 | Không NaN/Inf với input 0, âm nhỏ, > 1 (HDR 16.0) | luôn finite | P | H |
| TC-UNIT-COLOR-013 | Exposure +1EV nhân 2 trong linear | pixel×2 ± 1e-6 | E | H |
| TC-UNIT-COLOR-014 | Black/white point clamp, không đảo thứ tự | out ∈ [0,1], monotone | P | M |
| TC-UNIT-COLOR-015 | Ma trận DCP/Adobe DNG ColorMatrix1/2 nội suy theo temp (illuminant interpolation) | giá trị trung gian nằm giữa 2 ma trận | E | M |
| TC-UNIT-COLOR-016 | Lặp hội tụ cho `cam_to_work`/CCT (≤ 30 vòng), round-trip CN < 1e-6; không hội tụ → warn | hội tụ ≤ 30; sai số < 1e-6; warn khi không hội tụ | P | H |
| TC-UNIT-COLOR-017 | Ba nguồn ma trận (ForwardMatrix, ColorMatrix, sRGB fallback): trắng → trắng; kiểm thứ tự ưu tiên nguồn | trắng → trắng ± 1e-5; đúng nguồn ưu tiên | E | H |
| TC-UNIT-COLOR-018 | Nén gamut: identity bit khi d ≤ t; ≥ 0 khi d ≤ L; đơn điệu; C¹ tại t; không kênh nào giảm (CHG-011) | đúng các tính chất đã nêu | P | H |
| TC-UNIT-COLOR-019 | Parser DCP: 5 tệp hỏng → lỗi kiểm soát; fuzz 10 000 mẫu; đọc đúng tag từ DCP-SYN | lỗi có kiểm soát; 0 crash | F | H |
| TC-UNIT-COLOR-020 | Knee gamut: trong gamut đổi ≤ ΔE 0.3; chia đôi 8 vòng sai ≤ C_b/256 | ΔE ≤ 0.3; sai ≤ C_b/256 | P | H |
| TC-UNIT-COLOR-021 | Dither không lỗ histogram; xác định theo toạ độ toàn ảnh (tile = full) | histogram không lỗ; kết quả giống nhau giữa tile và full | P | M |
| TC-UNIT-COLOR-022 | Oklab round-trip, cbrt âm (sign·abs(x)^(1/3)); MT-1 xám 0.18 → L* 49.5 ± 1.5; self-test stats p95 | sai số đúng ngưỡng; L* 49.5 ± 1.5 | E | H |
| TC-UNIT-COLOR-023 | ICC nhúng hợp lệ: primaries/TRC ≤ 1e-4; mô tả trung tính | sai số ≤ 1e-4; hợp lệ | E | H |
| TC-UNIT-COLOR-024 | Offset uniform `ColorBaseParamsGpu` = 224 B, khớp naga reflect | offset/size khớp | E | H |
| TC-UNIT-COLOR-025 | `planck_xy` khớp CIE 15:2018 ± 1e-4 tại 2000/2856/4000/5000/6504/10000 K; round-trip CCT ≤ 1 K (2000–20000 K); dấu Duv (dương = xanh lá) | sai số ≤ 1e-4; ≤ 1 K; dấu đúng | E | H |

```rust
// crates/lr-color/tests/wb.rs
use lr_color::wb::{multipliers_from_temp_tint, temp_tint_from_multipliers};
use proptest::prelude::*;

proptest! {
    // TC-UNIT-COLOR-003
    #[test]
    fn wb_roundtrip(temp in 2500.0f32..12000.0, tint in -100.0f32..100.0) {
        let cam = test_camera_d55();
        let m = multipliers_from_temp_tint(&cam, temp, tint);
        let (t2, ti2) = temp_tint_from_multipliers(&cam, m);
        prop_assert!((t2 - temp).abs() <= 20.0, "temp {temp} -> {t2}");
        prop_assert!((ti2 - tint).abs() <= 1.0);
    }
}

// TC-UNIT-COLOR-004
#[test]
fn d65_white_maps_to_one() {
    let m = lr_color::matrices::xyz_d65_to_srgb_linear();
    let out = m.mul_vec([0.95047, 1.0, 1.08883]);
    for c in out { assert!((c - 1.0).abs() < 1e-4); }
}

// TC-UNIT-COLOR-010
#[test]
fn delta_e_2000_sharma() {
    for (l1, l2, expected) in sharma_pairs() {
        let got = lr_color::delta_e::ciede2000(l1, l2);
        assert!((got - expected).abs() < 1e-4, "{l1:?} {l2:?}: {got} != {expected}");
    }
}
```

## 2. `lr-curves` — Curve, tone, HSL, Color Grading

| ID | Mô tả | Kỳ vọng | Loại | Pri |
|---|---|---|---|---|
| TC-UNIT-CURVE-001 | Curve với điểm (0,0),(1,1) = identity | f(x)=x ± 1e-6 | E | H |
| TC-UNIT-CURVE-002 | Nội suy monotone cubic (Fritsch-Carlson/PCHIP): điểm điều khiển tăng → f không giảm | f(x1)<=f(x2) ∀ x1<x2 | P | H |
| TC-UNIT-CURVE-003 | Curve đi qua chính xác các điểm điều khiển | f(xi)=yi ± 1e-6 | P | H |
| TC-UNIT-CURVE-004 | Không overshoot: f ∈ [min(y), max(y)] giữa các điểm | thỏa | P | H |
| TC-UNIT-CURVE-005 | Thêm/xóa điểm: tối đa 16 điểm; 2 điểm cùng x bị từ chối | Err(DuplicateX) | E | M |
| TC-UNIT-CURVE-006 | Bake LUT 4096 mẫu khớp đánh giá trực tiếp | sai số < 1e-5 | P | M |
| TC-UNIT-CURVE-007 | Curve per-channel (R/G/B) độc lập | kênh khác không đổi | E | M |
| TC-UNIT-CURVE-008 | HSL: tổng trọng số của 8 band (đỏ, cam, vàng, lục, aqua, lam, tím, magenta) tại mọi hue = 1 (partition of unity) | |Σw−1| < 1e-5 | P | H |
| TC-UNIT-CURVE-009 | HSL: trọng số mỗi band liên tục theo hue (không nhảy) | |w(h)−w(h+0.1°)| < 0.01 | P | H |
| TC-UNIT-CURVE-010 | HSL band cam bao phủ da châu Á (band da Oklab tâm 58°, nửa rộng 22°; Q-P05-09): dịch Hue cam +10 không đổi màu xanh lá | pixel lục không đổi (ΔE<0.5) | E | H |
| TC-UNIT-CURVE-011 | HSL tất cả slider = 0 → identity | ΔE2000 < 0.01 | E | H |
| TC-UNIT-CURVE-012 | Saturation = −100 → ảnh xám (R=G=B) | max kênh − min kênh < 1e-4 | E | M |
| TC-UNIT-CURVE-013 | Color Grading 3-way: Shadow/Mid/Highlight mask tổng = 1, balance dịch biên đúng | |Σ−1|<1e-5 | P | M |
| TC-UNIT-CURVE-014 | Tone: contrast 0 = identity; HL −100 không làm sáng hơn input | out<=in với vùng sáng | P | M |
| TC-UNIT-CURVE-015 | Vibrance bảo vệ tông da: pixel trong band da Oklab (tâm 58°, ±22°; Q-P05-09) sat thấp-trung tăng ít hơn các hue khác cùng sat | Δsat_skin < Δsat_other | E | H |

```rust
// TC-UNIT-CURVE-002
proptest! {
    #[test]
    fn curve_is_monotone(mut ys in prop::collection::vec(0.0f32..1.0, 3..16)) {
        ys.sort_by(|a,b| a.partial_cmp(b).unwrap());
        let xs: Vec<f32> = (0..ys.len()).map(|i| i as f32/(ys.len()-1) as f32).collect();
        let c = Curve::from_points(xs.iter().cloned().zip(ys.iter().cloned()).collect()).unwrap();
        let mut prev = c.eval(0.0);
        for i in 1..=1000 {
            let v = c.eval(i as f32/1000.0);
            prop_assert!(v + 1e-6 >= prev, "non-monotone at {i}");
            prev = v;
        }
    }
}

// TC-UNIT-CURVE-008
proptest! {
    #[test]
    fn hsl_weights_partition_of_unity(h in 0.0f32..360.0) {
        let w = lr_curves::hsl::band_weights(h);
        prop_assert_eq!(w.len(), 8);
        prop_assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        prop_assert!(w.iter().all(|x| *x >= 0.0));
    }
}
```

## 3. `lr-preset` — Preset, .xmp, .cube, sidecar

| ID | Mô tả | Kỳ vọng | Loại | Pri |
|---|---|---|---|---|
| TC-UNIT-PRESET-001 | Preset JSON serialize→deserialize round-trip | bằng nhau (Eq) | P | H |
| TC-UNIT-PRESET-002 | Snapshot JSON preset "Tone kem" ổn định (không đổi thứ tự key) | insta snapshot khớp | S | H |
| TC-UNIT-PRESET-003 | Preset Amount 0 = identity; 100 = áp đủ; 200 = ngoại suy, clamp hợp lệ | theo bảng | E | H |
| TC-UNIT-PRESET-004 | Amount nội suy tuyến tính trong không gian tham số (trừ curve/HSL nội suy từng điểm) | giá trị giữa | P | M |
| TC-UNIT-PRESET-005 | Preset thiếu field → dùng default, không panic | Ok với default | E | H |
| TC-UNIT-PRESET-006 | Preset field lạ (phiên bản mới) → giữ trong `extra` khi ghi lại (forward compat) | không mất field | E | H |
| TC-UNIT-PRESET-007 | Import `.xmp` LR: Temperature/Tint, Exposure2012, Contrast2012, Highlights2012, Shadows2012, Whites2012, Blacks2012 → tham số tương ứng | map đúng | E | H |
| TC-UNIT-PRESET-008 | Import `.xmp`: Texture, Clarity2012, Dehaze, Vibrance, Saturation | map đúng | E | H |
| TC-UNIT-PRESET-009 | Import `.xmp`: ToneCurvePV2012 (+R/G/B), điểm "x, y" 0–255 → 0–1 | map đúng, monotone | E | H |
| TC-UNIT-PRESET-010 | Import `.xmp`: HueAdjustment/Saturation/LuminanceAdjustment{Red..Magenta} → HSL 8 band | map đúng | E | H |
| TC-UNIT-PRESET-011 | Import `.xmp`: SplitToning / ColorGrade{Shadow,Mid,Highlight}{Hue,Sat,Lum} → Color Grading | map đúng | E | M |
| TC-UNIT-PRESET-012 | Import `.xmp`: tham số không hỗ trợ (vd. LensProfile, GrainSize) → danh sách `unsupported`, không lỗi | warning list đúng | E | H |
| TC-UNIT-PRESET-013 | `.xmp` có namespace/thứ tự attr khác nhau, dạng element thay vì attribute | parse như nhau | E | M |
| TC-UNIT-PRESET-014 | `.xmp` hỏng (XML không đóng), XXE payload, entity lồng sâu | Err, không panic, không đọc file ngoài | F | H |
| TC-UNIT-PRESET-015 | Export `.xmp` rồi import lại: tham số hỗ trợ giữ nguyên (round-trip) | sai số <= 1e-3 | P | M |
| TC-UNIT-PRESET-016 | `.cube` 1D/3D: parse LUT_3D_SIZE 17/33/65, DOMAIN_MIN/MAX, comment | LUT đúng kích thước | E | H |
| TC-UNIT-PRESET-017 | `.cube` sai số dòng, giá trị ngoài domain, size > 129 | Err cụ thể | F | H |
| TC-UNIT-PRESET-018 | Trilinear/tetrahedral interp: LUT identity cho output = input | sai số < 1e-5 | E | H |
| TC-UNIT-SIDE-001 | Sidecar `.literaw.json` ghi atomic (tmp + rename), không để file dở | không file `.tmp` còn lại | E | H |
| TC-UNIT-SIDE-002 | Sidecar migration v1→v2→v3 theo chuỗi, dữ liệu giữ nguyên | snapshot khớp | S | H |
| TC-UNIT-SIDE-003 | Sidecar phiên bản tương lai (v99) → mở read-only, cảnh báo, không ghi đè | flag read_only | E | H |
| TC-UNIT-SIDE-004 | Sidecar hỏng JSON → giữ `.bak` (bản tốt trước), bản hỏng lưu `.corrupt-<ts>`, dùng default, không crash (Q-P13-06) | có `.bak` + `.corrupt-<ts>` | E | H |
| TC-UNIT-SIDE-005 | Undo/redo history stack giới hạn N, serialize tùy chọn | đúng N | E | M |
| TC-UNIT-SIDE-006 | Đường dẫn Unicode/dấu cách/tiếng Việt (vd. `Ảnh cưới/Chị Hạnh.RAF`) | tạo đúng sidecar | E | H |

```rust
// TC-UNIT-PRESET-007 / 012
#[test]
fn import_xmp_basic_and_unsupported() {
    let xmp = include_str!("fixtures/lr_warm_cream.xmp");
    let r = lr_preset::xmp::import(xmp).unwrap();
    assert_eq!(r.preset.basic.exposure, 0.35);
    assert_eq!(r.preset.basic.contrast, 12.0);
    assert!(r.unsupported.contains(&"LensProfileEnable".to_string()));
    insta::assert_json_snapshot!(r.preset);
}

// TC-UNIT-PRESET-014 (XXE)
#[test]
fn xmp_rejects_external_entities() {
    let evil = r#"<?xml version="1.0"?><!DOCTYPE x [<!ENTITY a SYSTEM "file:///etc/passwd">]>
        <x:xmpmeta xmlns:x="adobe:ns:meta/"><r>&a;</r></x:xmpmeta>"#;
    assert!(lr_preset::xmp::import(evil).is_err());
}

// TC-UNIT-SIDE-002
#[test]
fn sidecar_migrates_chain() {
    for v in ["v1","v2"] {
        let raw = std::fs::read_to_string(format!("tests/fixtures/sidecar_{v}.json")).unwrap();
        let s = lr_preset::sidecar::load_str(&raw).unwrap();
        assert_eq!(s.schema_version, lr_preset::sidecar::CURRENT);
        insta::assert_json_snapshot!(format!("migrated_{v}"), s);
    }
}
```

## 4. `lr-pipeline`, `lr-io`, `lr-raw` (logic thuần)

| ID | Mô tả | Kỳ vọng | Loại | Pri |
|---|---|---|---|---|
| TC-UNIT-PIPE-001 | Node cache: đổi tham số node N chỉ invalid node N..cuối | node < N còn cache | E | H |
| TC-UNIT-PIPE-002 | Đổi tham số không ảnh hưởng (vd. crop) không invalid demosaic | cache hit | E | H |
| TC-UNIT-PIPE-003 | Cache eviction LRU theo ngân sách RAM | tổng <= budget | E | H |
| TC-UNIT-PIPE-004 | Tile planner: tile phủ kín ảnh 102MP không chồng sai, có halo đúng | Σ diện tích = tổng; halo >= radius | P | H |
| TC-UNIT-PIPE-005 | Preview pyramid chọn level theo zoom | level đúng bảng | E | M |
| TC-UNIT-PIPE-006 | Graph DAG phát hiện vòng lặp | Err(Cycle) | E | M |
| TC-UNIT-PIPE-007 | Hash tham số ổn định (cùng giá trị → cùng hash, kể cả -0.0/0.0) | bằng | P | H |
| TC-UNIT-RAW-001 | Orientation EXIF 1–8 → ma trận xoay đúng | bảng 8 giá trị | E | H |
| TC-UNIT-RAW-002 | Crop + straighten: tọa độ biên, xoay ±45°, tỷ lệ khóa | đúng | P | M |
| TC-UNIT-RAW-003 | Parse EXIF: ngày, ống kính, ISO, tiêu cự, tiếng Việt trong IPTC | đúng | E | M |
| TC-UNIT-RAW-004 | Mã lỗi LibRaw → enum lỗi thân thiện, có key i18n | mỗi lỗi có key | E | M |
| TC-UNIT-IO-001 | Cache thumbnail SQLite: insert/get/evict, schema migration | đúng | E | M |
| TC-UNIT-IO-002 | Tên file export: template `{name}_{seq}`, ký tự cấm Windows, tên dài > 260 | sanitize đúng | P | H |
| TC-UNIT-IO-003 | Không bao giờ mở file gốc ở chế độ ghi (kiểm tra OpenOptions) | không có `write(true)` trên đường dẫn RAW | E | H |
| TC-UNIT-AI-001 | Pre-process: resize/normalize tensor đúng mean/std từng model | giá trị tham chiếu | E | H |
| TC-UNIT-AI-002 | Post-process mask: argmax → class (skin/eyes/lips/hair), resize về ảnh gốc | IoU=1 trên fixture | E | H |
| TC-UNIT-AI-003 | Landmark: map tọa độ chuẩn hóa → pixel khi ảnh bị crop/xoay | đúng | P | M |
| TC-UNIT-AI-004 | Model manifest: checksum SHA-256 + license field bắt buộc | thiếu → Err | E | H |
| TC-UNIT-AI-005 | Chọn execution provider: DirectML nếu có, fallback CPU khi lỗi | đúng thứ tự | E | H |
| TC-UNIT-RET-001 | High-pass skin smooth: mask da = 0 → ảnh không đổi | bằng input | E | H |
| TC-UNIT-RET-002 | Skin smooth amount 0 = identity; giữ texture (độ lệch tần số cao >= x%) | thỏa | E | H |
| TC-UNIT-RET-003 | Mask feather/blur đối xứng, giá trị [0,1] | thỏa | P | M |
| TC-UNIT-UPD-001 | So sánh semver + kênh stable/beta | đúng | P | M |
| TC-UNIT-UPD-002 | Verify chữ ký manifest (Ed25519): sai chữ ký → từ chối | Err | E | H |
| TC-UNIT-UPD-003 | License token offline: hợp lệ offline vô hạn (không grace, DEC-140), sai thiết bị → trạng thái đúng (DEC-140) | state machine | E | H |

```rust
// TC-UNIT-PIPE-004
proptest! {
    #[test]
    fn tiles_cover_image(w in 64u32..12000, h in 64u32..9000, t in 256u32..2048, halo in 0u32..64) {
        let tiles = plan_tiles(w, h, t, halo);
        let mut covered = 0u64;
        for tl in &tiles { covered += (tl.core_w as u64) * (tl.core_h as u64); }
        prop_assert_eq!(covered, w as u64 * h as u64);
    }
}
```

## 5. Frontend (Vitest + Testing Library)

### 5.1 i18n & tooltip (trọng điểm)

| ID | Mô tả | Kỳ vọng | Pri |
|---|---|---|---|
| TC-UNIT-I18N-001 | Mọi key trong `vi.json` có trong `en.json` và ngược lại | 0 key thiếu | H |
| TC-UNIT-I18N-002 | Không có giá trị rỗng/`TODO`/`???` trong cả 2 locale | 0 | H |
| TC-UNIT-I18N-003 | Placeholder ICU/`{name}` giống nhau giữa vi và en | tập biến bằng nhau | H |
| TC-UNIT-I18N-004 | Số nhiều/định dạng số (1.234,5 vi vs 1,234.5 en), ngày giờ theo locale | đúng | M |
| TC-UNIT-I18N-005 | Đổi ngôn ngữ runtime: DOM cập nhật không reload, `document.documentElement.lang` đổi | text mới | H |
| TC-UNIT-I18N-006 | Ngôn ngữ chọn được lưu & khôi phục; mặc định `vi` | đúng | H |
| TC-UNIT-I18N-007 | Fallback: key thiếu ở locale mới → hiển thị en, log cảnh báo (không hiện raw key trong prod) | đúng | M |
| TC-UNIT-I18N-008 | Key không dùng (orphan) được phát hiện bởi script | báo cáo | L |
| TC-UNIT-I18N-009 | Chuỗi tiếng Việt có dấu giữ NFC (không lẫn NFD) | tất cả NFC | M |
| TC-UNIT-I18N-010 | Thêm locale giả `zh` chỉ cần thêm file `locales/zh.json` (kiến trúc mở) | load được | M |
| TC-UNIT-TIP-001 | Mỗi tool trong `toolRegistry` có `<module>.<tool>.<field>.{label,tooltip_short,tooltip_long,guide_anchor}` ở vi và en (Q-F05-01) | 100% | H |
| TC-UNIT-TIP-002 | Tooltip tool nâng cao có thêm `.tip`/`.example` (mẹo + ví dụ) | có | M |
| TC-UNIT-TIP-003 | Hover 400ms hiện tooltip; rời → ẩn; Esc đóng; focus bàn phím cũng hiện | đúng | H |
| TC-UNIT-TIP-004 | Tooltip đổi ngôn ngữ ngay khi đang mở | text mới | M |
| TC-UNIT-TIP-005 | Tooltip có `role="tooltip"` + `aria-describedby` | đúng | H |
| TC-UNIT-TIP-006 | Tooltip hiển thị shortcut theo OS (Ctrl) và link "Xem sổ hướng dẫn" tới đúng anchor | đúng | M |
| TC-UNIT-UI-001 | Slider: double-click reset về default; phím mũi tên ±step, Shift ±10 step | đúng | H |
| TC-UNIT-UI-002 | Slider debounce/throttle gọi IPC tối đa 1 lần/frame | số call | M |
| TC-UNIT-UI-003 | 3 tầng UI (One-click/Cơ bản/Chuyên sâu) ẩn/hiện panel đúng, nhớ lựa chọn | đúng | H |
| TC-UNIT-UI-004 | Store edit: undo/redo đồng bộ với core qua mock IPC | đúng | H |
| TC-UNIT-UI-005 | Sổ hướng dẫn: tìm kiếm tiếng Việt không dấu ("tuong phan" tìm "tương phản") | tìm thấy | M |

```ts
// src/lib/i18n/__tests__/completeness.test.ts  — TC-UNIT-I18N-001/002/003
import vi from '../../../../locales/vi.json';
import en from '../../../../locales/en.json';
import { describe, it, expect } from 'vitest';

const flat = (o: any, p = ''): Record<string, string> =>
  Object.entries(o).reduce((a, [k, v]) =>
    typeof v === 'object' && v !== null ? { ...a, ...flat(v, `${p}${k}.`) } : { ...a, [`${p}${k}`]: String(v) }, {});

const vf = flat(vi), ef = flat(en);
const vars = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map(m => m[1]).sort().join(',');

describe('i18n completeness', () => {
  it('same key set', () => {
    expect(Object.keys(vf).filter(k => !(k in ef))).toEqual([]);
    expect(Object.keys(ef).filter(k => !(k in vf))).toEqual([]);
  });
  it('no empty/placeholder values', () => {
    for (const [k, v] of [...Object.entries(vf), ...Object.entries(ef)])
      expect(v.trim(), k).not.toMatch(/^$|^TODO|^\?\?\?/);
  });
  it('same interpolation variables', () => {
    for (const k of Object.keys(vf)) expect(vars(vf[k]), k).toBe(vars(ef[k]));
  });
});

// src/lib/tools/__tests__/tooltips.test.ts — TC-UNIT-TIP-001
import { toolRegistry } from '../registry';
it('every tool has tooltip_short+tooltip_long (Q-F05-01) in both locales', () => {
  for (const t of toolRegistry) {
    for (const f of [vf, ef]) {
      expect(f[`${t.module}.${t.id}.label.tooltip_short`], t.id).toBeTruthy();
      expect(f[`${t.module}.${t.id}.label.tooltip_long`], t.id).toBeTruthy();
    }
  }
});

// TC-UNIT-TIP-003 + 004
import { render, screen, fireEvent } from '@testing-library/svelte';
import ToolButton from '../ToolButton.svelte';
import { setLocale } from '$lib/i18n';
it('shows tooltip on hover and follows live locale switch', async () => {
  vi.useFakeTimers();
  render(ToolButton, { id: 'skin_smooth' });
  await fireEvent.mouseEnter(screen.getByRole('button'));
  vi.advanceTimersByTime(400);
  expect(await screen.findByRole('tooltip')).toHaveTextContent(/Làm mịn da/);
  await setLocale('en');
  expect(await screen.findByRole('tooltip')).toHaveTextContent(/Skin smoothing/i);
});
```

## 5b. Bổ sung từ áp CHG-001…009 (DEC-161)

Nguồn chi tiết: `verification.md` của spec tương ứng (cột "Spec"). Chỉ đăng ký TC mới do áp CHG; TC khác của spec vẫn theo `verification.md` từng spec.

| ID | Mô tả | Kỳ vọng | Loại | Pri | Spec |
|---|---|---|---|---|---|
| TC-UNIT-PIPE-020 | Dirty nút phụ A*: chỉ path `ai.*`/`geometry.orientation`/`lens.profile` dirty A01–A03; tone/WB/HSL không dirty | span A03 = 0 khi kéo tone | E | H | P02 (CHG-001) |
| TC-UNIT-PIPE-021 | Key A01–A03 (`analysis_ctx_hash` + `model@version`), không phụ thuộc working space/adapter/`provider_class` | key bằng ⟺ đầu vào bằng | P | H | P02 (CHG-001) |
| TC-UNIT-PIPE-022 | `exposure.hl_reconstruct` → dirty N04 (không N07 riêng); `hl_mode=off` bỏ `HighlightStage.impl_version` khỏi key | đúng node dirty/key | E | H | P02 (CHG-003) |
| TC-UNIT-PIPE-023 | `lens.ca`/`lens.distortion` → dirty N17 (không N02) | N02 hit | E | H | P02 (CHG-005) |
| TC-UNIT-PIPE-024 | `heal.ops[k]` đổi → chỉ dirty vùng op k + op chồng lấn phía sau | op khác hit | E | H | P02 (CHG-006) |
| TC-UNIT-PARAM-007 | `x-literaw.amount = none` đọc như `discrete`, ghi ra `discrete`; `/wb/temp_k` = `lerp_mired` | đúng | E | M | P02 (CHG-007) |
| TC-UNIT-PARAM-008 | `look.skin_protect_scope` mặc định `lut`, validate enum, vào cache key N13 | đúng | E | M | P02 (CHG-007) |
| TC-UNIT-SIDE-020 | `migrate_v1_to_v2`: `face_index` → `face_ref` `legacy:k` ở cấp mask/layer (DEC-151) | snapshot khớp | S | H | P13 (CHG-002) |
| TC-UNIT-SIDE-021 | Ghép `face_ref`: `faceId` → IoU ≥ 0,5 → `unbound` (không xoá) | đúng thứ tự | E | H | P13 (CHG-002) |
| TC-UNIT-SIDE-022 | Round-trip sidecar v2/v3 + `maskset_hash` | bằng | P | H | P13 (CHG-002) |
| TC-UNIT-SIDE-023 | App cũ mở sidecar v2/v3 → chỉ đọc, không ghi đè | readonly | E | H | P13 (CHG-002/006) |
| TC-UNIT-SIDE-024 | Migrate `rating = −1` → `rating 0` + `flag reject` | đúng | E | H | P13 (CHG-004) |
| TC-UNIT-SIDE-025 | `heal` ≤ 1000 op ở gốc tài liệu, tham số retouch nguyên 0–100, `meta.context_id` không đổi `params_hash` | đúng | E | H | P13 (CHG-006) |
| TC-UNIT-SIDE-026 | `meta.last_batch_id`: round-trip, giữ trường lạ, báo `edited_after_batch` | đúng | E | M | P13 (CHG-008) |
| TC-UNIT-SHELL-016 | `applyOverrides`: nền ⊕ preset ⊕ ghi đè phím tắt; xung đột/phím dành riêng bị từ chối | bảng hiệu lực đúng | E | H | U01 (CHG-009) |
| TC-UNIT-LOG-011 | `paths.logs_dir` tùy chọn: log + gói chẩn đoán dùng thư mục đó, đường dẫn vẫn bị che; vắng → mặc định | đúng | E | M | F06 (CHG-009) |

## 5c. Danh mục TC SPEC-P05 (CHG-013)

Nguồn: "Test trước" trong `SPEC-P05` tasks.md và `verification.md`. TC-UNIT-CURVE-010/015 (§2) đã đổi sang band da Oklab.

| ID | Mô tả | Kỳ vọng | Loại | Pri | Spec |
|---|---|---|---|---|---|
| TC-UNIT-TONE-001 | Giai đoạn H `clip`: pixel có kênh clip A ≠ 0 ⇒ trung tính; A = 0 bit-identical; `off` = identity | đúng | E | H | P05 (CHG-013) |
| TC-UNIT-TONE-002 | Tone/Presence đơn điệu & identity trên lưới 5⁵ + 10⁴ ngẫu nhiên; contrast Φ C¹ tại 2 và 6; S +100: ℓ = −4 ⇒ ≥ +1,5 EV, ℓ = +3 ⇒ ≤ 0,1 EV | dốc ≥ 0,1 (tổ hợp) / ≥ 0,4 (riêng lẻ) | P | H | P05 (CHG-013) |
| TC-UNIT-TONE-003 | DRT v1: round-trip lưới 33³ hai chiều; F(grey) = grey; đơn điệu xám 2⁻¹⁶…2⁸; bảng §7.1 plan | round-trip < 1e-5; F(grey) = grey ± 1e-6; ± 1 LSB 8-bit | P | H | P05 (CHG-013) |
| TC-UNIT-TONE-004 | `lerp_mired` cho `/wb/temp_k` | đúng | E | M | P05 (CHG-013) |
| TC-UNIT-TONE-005 | Uniform layout: size_of DrtParams 128, HlParams 64, ToneParams 112, PresenceParams 160, VibSatParams 32; offset khớp naga reflect; `is_identity` mặc định | đúng | E | H | P05 (CHG-013) |
| TC-UNIT-WB-001 | `as_shot` chuẩn hóa G = 1 (bit); (temp, tint) làm tròn tái tạo m ≤ 0,5 %; hỏng/thiếu → D65 + warn | đúng | E | H | P05 (CHG-013) |

## 5d. Danh mục TC SPEC-P06 (CHG-0064)

| ID | Mô tả | Kỳ vọng | Loại | Pri | Spec |
|---|---|---|---|---|---|
| TC-UNIT-CRV-001 | Không gian đường cong Π / Π⁻¹ (`literaw-color::curvespace`): lưới 33³ log-spaced `[−2⁻⁴, 2¹⁶]` + ramp xám `2⁻¹⁶…2¹⁶`, `s > 1`, NaN/Inf, `perceptual_luma` / `perceptual_luma_inv` | sai số tương đối ≤ 1e-5 khi `max(M_in·x) ≤ 16`, ≤ 1e-4 phần còn lại (CHG-0026); xám 0,1845 ⇒ `q = 0,4667 ± 1e-4`; NaN/Inf hữu hạn | P | H | P06 (AC-P06-01) |
| TC-UNIT-CRV-002 | Validate `curve.*`: `max_items`, `single_point`, `strictly_increasing`, `Range`, `NonFinite`, `splits` không tăng; chấp nhận `y` giảm | `E_INVALID_ARG` + JSON Pointer đúng quy ước `ParamError`; `y` giảm hợp lệ | E | H | P06 (AC-P06-03) |
| TC-UNIT-CRV-003 | Parametric curve (proptest 10⁴ tổ hợp `a_r ∈ [−100, 100]` và splits hợp lệ) | `P(0)=0`, `P(1)=1`, tăng nghiêm ngặt trên lưới 4096; mọi `a=0` = identity; Shadows +100 ⇒ `P(0,125) = 0,175 ± 1e-4` | P | H | P06 (AC-P06-04) |
| TC-UNIT-CRV-004 | Fade `b = 0,20·lift_blacks/100` và hợp thành `L_c = C_c ∘ F ∘ C_rgb ∘ P`; preset `vn-kem-01` | `lift_blacks=25` ⇒ `L(0)=0,05`, `L(1)=1` (±1e-6); `vn-kem-01` không giảm, `L(0)=15/255` | E | H | P06 (AC-P06-05) |
| TC-UNIT-CRV-005 | `lerp_points` (Amount FR-119) tại `t = 0 / 0,5 / 1 / 2` | `t=0 ⇒ A`, `t=1 ⇒ B` (±1e-6), `t=2 ⇒ y ∈ [0,1]` không giảm; ≤ 16 điểm | E | M | P06 (AC-P06-09) |
| TC-UNIT-CRV-006 | IPC `curve_sample(curve)`: 4 mảng 257 phần tử khớp bake; curve lỗi ⇒ `E_INVALID_ARG` | sai số ≤ 1e-6 so với bake; lỗi validate trả `E_INVALID_ARG` | E | H | P06 (AC-P06-10) |
| TC-UNIT-CRV-007 | Uniform layout `CurveParamsGpu` (32 B) khớp `curve.wgsl` qua naga reflect; `is_identity(default) = true` | `size_of = 32`, offset khớp naga | E | H | P06 (contract) |

## 5e. Danh mục TC SPEC-U06 (CHG-0066)

| ID | Mô tả | Kỳ vọng | Loại | Pri | Spec |
|---|---|---|---|---|---|
| TC-UNIT-GUIDE-001 | `pnpm guide:build`: biên dịch Markdown → `toc.json`, `pages/*.html` (tắt HTML thô, allowlist, chặn `<script>`/`on*`/`style=`/`javascript:`), `search-index.json`; build lặp cùng byte | đầu ra hợp lệ, không HTML/JS nguy hiểm, tất định | E | H | U06 (AC-U06-01) |
| TC-UNIT-GUIDE-002 | `pnpm guide:lint`: bắt H2 thiếu `{#id}`, anchor trùng, link nội bộ gãy, ảnh thiếu alt, front-matter thiếu `order` | 5 lỗi E đúng mã rule, kèm `file:line` | E | H | U06 (AC-U06-02) |
| TC-UNIT-GUIDE-003 | Dự phòng locale (thiếu tệp en → bản vi + `lang="vi"` + nhãn chưa dịch; anchor không có ở cả hai → trang chủ + cảnh báo) và định tuyến `F1` theo module (không ghi đè bài của control) | đúng dự phòng và định tuyến | E | H | U06 (AC-U06-04, -15) |
| TC-UNIT-GUIDE-004 | Tìm kiếm MiniSearch + `fold()`: không dấu (`mau da`, `duong cong`), tiền tố (`phơi sán`), cụm `"vùng sáng"`, `dd` không khớp `đ`, xếp hạng `title > keywords > body` | kết quả và thứ tự đúng | E | H | U06 (AC-U06-05) |
| TC-UNIT-GUIDE-005 | Lịch sử điều hướng `Alt+←/→` (≤ 50 mục), `Esc` trả focus, kẹp độ rộng ngăn 320–640 px, ngưỡng 480 px (cạnh vs phủ `inert`), chặn phím đơn của shell khi focus trong ngăn | đúng trạng thái và kẹp biên | E | H | U06 (AC-U06-08) |
| TC-UNIT-GUIDE-006 | Nút "Dùng thử" (`[[try:<toolKey>]]`): kiểm tra `manifest.develop.json`, trạng thái `aria-disabled` khi thiếu ảnh / ẩn theo chế độ (`try_needs_image`/`try_needs_basic`/`try_needs_advanced`), không đổi `settings.ui.level` | đúng điều kiện kích hoạt/vô hiệu | E | H | U06 (AC-U06-09) |
| TC-UNIT-GUIDE-007 | Công thức (`recipes/<id>.json`): validate schema + catalog, hiển thị thông số từ `ParamMeta`, bấm Áp dụng gửi đúng 1 `dev_set_params` với `label = common.guide.recipe.<id>` | đúng payload và định dạng | E | H | U06 (AC-U06-10) |
| TC-UNIT-GUIDE-008 | `pnpm guide:lint --report`: đếm số bài vi (≥ 40 H2 có anchor), % anchor tooltip trỏ bài ≥ 200 ký tự (≥ 90 %), parity vi/en (tệp + anchor), giới hạn kích thước (`search-index.json` ≤ 1 MB, tổng ≤ 15 MB) | báo cáo đúng; `--sprint S8` fail khi dưới ngưỡng | E | H | U06 (AC-U06-12) |
| TC-UNIT-GUIDE-009 | `[[shortcuts:<scope>]]` dựng bảng phím tắt động từ `ShortcutRegistry.list(locale)` và cập nhật khi `applyOverrides` | khớp registry lúc chạy | E | M | U06 (AC-U06-13) |
| TC-UNIT-GUIDE-010 | ESLint `no-literal-ui-string` + `i18n:check` trên `ui/src/lib/guide/**` | 0 chuỗi cứng; đủ vi/en | E | H | U06 (AC-U06-14) |

## 5f. Danh mục TC SPEC-U07 (CHG-0067)

| ID | Mô tả | Kỳ vọng | Loại | Pri | Spec |
|---|---|---|---|---|---|
| TC-UNIT-ONB-001 | Vòng đời `SetupWizard`: hiện khi `setupVersion = null`, đúng 4 bước, gọi `onboarding_set_state` 1 lần, phát `onboarding_finished` 1 lần, không hiện lại sau nâng cấp | đúng luồng và số lần gọi | E | H | U07 (AC-U07-01) |
| TC-UNIT-ONB-002 | Bỏ qua thiết lập (nút "Bỏ qua" / `Esc` + xác nhận): giữ lựa chọn đã xác nhận, áp mặc định còn lại (`vi`, `genres=[]`, `level=basic`, `skipped=true`) | ≤ 2 lần bấm, đúng state | E | H | U07 (AC-U07-04) |
| TC-UNIT-ONB-003 | Bước 1 Ngôn ngữ: `vi` chọn sẵn bất kể OS, nhãn gợi ý trên thẻ English khi OS ≠ vi, đổi ngôn ngữ gọi `setLocale` tại chỗ | đúng mặc định và gợi ý | E | H | U07 (AC-U07-05) |
| TC-UNIT-ONB-004 | Bước 2 Thể loại (`genre-mapping.json`): chọn 0–3 thể loại, chặn chọn thứ 4 (`common.onboarding.genre_max`), hợp nhất luân phiên tối đa 6 ngữ cảnh, bỏ trùng, không đặt mức retouch | đúng danh sách `suggested_profiles` | E | H | U07 (AC-U07-06) |
| TC-UNIT-ONB-005 | Bước 3 GPU: phân loại kết quả `app_gpu_selftest` (Tier A/B → Sẵn sàng; Tier C/WARP/>2 s → Chậm; `E_GPU_UNAVAILABLE` → CPU) + `ai_get_runtime`, lưu `onboarding.gpu` | đúng phân loại và hướng dẫn | E | H | U07 (AC-U07-07) |
| TC-UNIT-ONB-006 | Self-test timeout 5 s / `E_GPU_DEVICE_LOST` → `verdict: 'unknown'`, log 1 dòng `warn`, không chặn; `safeMode = true` → không gọi `app_gpu_selftest` | đúng xử lý lỗi và safe mode | E | H | U07 (AC-U07-08) |
| TC-UNIT-ONB-007 | Bước 4 Chế độ: ánh xạ trình độ → `oneclick`/`basic`/`advanced`, ghi `settings.ui.level`, nhớ khi mở lại wizard | đúng ánh xạ | E | H | U07 (AC-U07-09) |
| TC-UNIT-ONB-008 | `GuidedTour` (6 bước, `tour.json`): chuyển bước theo tín hiệu sau khi nhả chuột, tự bỏ qua bước sau 3 s nếu thiếu mục tiêu trong DOM, mục tiêu thay thế bước 4 ở `oneclick`, ẩn lối vào tour khi `samples_list` rỗng | đúng máy trạng thái tour | E | H | U07 (AC-U07-11, -12) |
| TC-UNIT-ONB-009 | Coach mark CM-01…07 (đồng hồ giả): giãn cách ≥ 2 phút, hàng chờ tối đa 1, không hiện khi đang kéo/tour/dialog, "Đã hiểu" và "Tắt gợi ý" | đúng nhịp và điều kiện | E | M | U07 (AC-U07-14) |
| TC-UNIT-ONB-010 | ESLint `no-literal-ui-string` + `i18n:check` trên `ui/src/lib/onboarding/**` | 0 chuỗi cứng; đủ vi/en và tool-leaf 4 trường | E | H | U07 (AC-U07-15) |
| TC-UNIT-ONB-011 | Kiểm tra manifest `resources/samples/`: rỗng hoặc 3–5 RAW, tổng ≤ 40 MB, CC0 + nguồn, `hasFace` có `modelRelease` | hợp lệ; thiếu giấy tờ thì fail | E | H | U07 (AC-U07-17) |

## 5g. Danh mục TC SPEC-U08 (CHG-0065)

| ID | Mô tả | Kỳ vọng | Loại | Pri | Spec |
|---|---|---|---|---|---|
| TC-UNIT-BAT-001 | `copy-groups.md`: mặc định tích `tone`/`color`/`look`/`detail`/`effects`/`wb`/`optics`, không tích `crop`/`crop_aspect`/`masks`/`retouch`/`liquify`, không bao giờ chép `heal.ops`/mask cọ/`lens.profile_id`/`tone.method`/`exposure.hl_reconstruct`/`ai.*`; dán giữ mask cọ ảnh đích | bit-identical ngoài nhóm chọn; giữ mask cọ đích | E | H | U08 (AC-U08-01) |
| TC-UNIT-BAT-002 | Giới hạn payload & `SyncReport`: `MAX_TARGETS = 1 500`, cắt danh sách ở 100 dòng nhưng giữ đủ số đếm; bỏ qua từng nhóm không áp được không làm mất nhóm khác; ảnh đã giống không ghi | đúng giới hạn và đếm | E | H | U08 (AC-U08-02) |
| TC-UNIT-BAT-003 | Cờ `batch-face-group` tắt ở v1: ẩn mục "Nhóm theo người", không đăng ký command `face_*`, không tạo `faces.db` | ẩn hoàn toàn; không tạo DB | E | H | U08 (AC-U08-09) |
| TC-UNIT-BAT-004 | *(Hoãn v1.x)* Sửa tay nhóm người (đổi tên, gộp, tách, ẩn) và bảo toàn ràng buộc khi gom lại | giữ sửa tay, không gợi ý danh tính | E | M | U08 (AC-U08-13) |
| TC-UNIT-BAT-005 | Máy trạng thái `JobQueue`: tối đa 1 `export.batch` chạy, `batch.sync`/`batch.match` chạy ngay, `position` đếm từ 0, sắp xếp lại job `queued`, `job://queue-changed` rỗng `errors` | đúng thứ tự và bất biến hàng đợi | E | H | U08 (AC-U08-15) |
| TC-UNIT-BAT-006 | ESLint `no-literal-ui-string` + `i18n:check` trên `ui/src/lib/batch/**` | 0 chuỗi cứng; đủ vi/en và ICU plural | E | H | U08 (AC-U08-19) |
| TC-UNIT-BAT-007 | Thuật toán khớp phơi sáng/WB (DEC-150): mean L\* cắt 5 % trọng số tâm, loại điểm cắt, giải WB trước (Newton ≤ 8 vòng) rồi `ΔEV` (chia đôi 24 vòng), làm tròn theo `step`, bỏ qua không kẹp khi ngoài biên (`clipped`/`extreme`/`no_neutral`), tất định | đúng công thức và biên | P | H | U08 (AC-U08-21) |

## 6. Ma trận truy vết (rút gọn)

| Tính năng (Feature Matrix) | Test Unit chính |
|---|---|
| Basic (WB, Exp, HL/Sh…) | COLOR-001..014, CURVE-014 |
| Curve, HSL 8 kênh, Color Grading, LUT | CURVE-001..015, PRESET-016..018 |
| Preset JSON + import .xmp, Amount 0–200 | PRESET-001..015 |
| Mask / Retouch (mịn da high-pass) | RET-001..003, AI-001..003 |
| Preview pyramid, tile export, node cache | PIPE-001..007 |
| Sidecar non-destructive | SIDE-001..006, IO-003 |
| i18n VI/EN, tooltip, sổ hướng dẫn | I18N-001..010, TIP-001..006, UI-005 |

## 7. Quy tắc viết test
- Tên test mô tả hành vi; chứa ID `TC-UNIT-…` trong doc-comment để truy vết (script `xtask trace` quét).
- Không dùng `sleep`; dùng fake timers/clock injection.
- Fixture nhỏ (< 100KB) đặt trong repo; fixture lớn ở `07_TEST_DATA_MANAGEMENT.md`.
- Mỗi bug đã sửa thêm 1 test hồi quy gắn ID bug (`REG-<issue>`).
