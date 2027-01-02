# 03 — Kế hoạch Integration Test — LiteRAW Studio

- **Mục đích:** Kiểm thử sự phối hợp giữa các thành phần: LibRaw, pipeline CPU/GPU, ONNX, IPC, file IO, update.
- **Phạm vi:** Test chạy với dependency thật (LibRaw, wgpu adapter, ONNX Runtime) hoặc mock có kiểm soát (server).
- **Chủ sở hữu:** QA + Tech Lead
- **Trạng thái:** Draft
- **Liên kết:** `01_TEST_STRATEGY.md`, `04_GOLDEN_IMAGE_VISUAL_REGRESSION.md`, `07_TEST_DATA_MANAGEMENT.md`

Quy ước: `TC-INT-<NHÓM>-nnn`. Thư mục: `crates/<crate>/tests/`. Dữ liệu RAW lấy từ bộ `testdata/raw/` (xem `07`). Test dùng RAW lớn gắn `#[ignore]` và chạy ở nightly (`cargo nextest run --run-ignored all -P nightly`).

---

## 1. LibRaw decode theo từng dòng máy (nhóm RAW)

Mục tiêu: decode đúng kích thước, metadata, black/white level, CFA pattern, màu cơ bản; không crash; thời gian hợp lý.

| ID | Định dạng / Máy mẫu | Kiểm tra | Kỳ vọng | Pri |
|---|---|---|---|---|
| TC-INT-RAW-001 | **Fuji RAF X-Trans** (X-T3/X-T4/X-H2/X-T50) | CFA = X-Trans 6x6; kích thước active area; WB as-shot; decode không lỗi | Pass; pattern đúng; thời gian < 1.5s preview | H |
| TC-INT-RAW-002 | Fuji RAF Bayer (GFX/X-A) | CFA Bayer; GFX 100MP không OOM (RAM < 1.2GB) | Pass | M |
| TC-INT-RAW-003 | Fuji RAF dynamic range DR200/400 (metadata) | Tag DR đọc đúng; ảnh không clip bất thường | Pass | M |
| TC-INT-RAW-004 | **Sony ARW** (A7 III/IV, ARW compressed & lossless, A7R V 61MP) | Decode; ARW 4.0/5.0; orientation | Pass | H |
| TC-INT-RAW-005 | **Canon CR3** (R5/R6/R6 II, C-RAW) | Decode CR3 (CRX) và C-RAW; metadata ống kính | Pass | H |
| TC-INT-RAW-006 | Canon CR2 (5D IV, 80D) | Decode | Pass | M |
| TC-INT-RAW-007 | **Nikon NEF** (Z6 II/Z8, High Efficiency, lossless compressed, D850) | Decode; HE* nếu LibRaw hỗ trợ — nếu không, lỗi thân thiện + gợi ý | Pass hoặc Expected-fail có thông báo | H |
| TC-INT-RAW-008 | **DNG** (Adobe DNG converter, điện thoại, Leica, linear DNG, lossy DNG) | Decode; DNG ColorMatrix/ForwardMatrix áp dụng | Pass | H |
| TC-INT-RAW-009 | Panasonic RW2, Olympus ORF, Nikon NRW | Decode | Pass | M |
| TC-INT-RAW-010 | Embedded JPEG preview: lấy ra ≤ 120 ms p95 (Q-P01-06), đúng orientation, màu sRGB | thời gian + hash | Pass | H |
| TC-INT-RAW-011 | Camera mới nhất không có trong LibRaw build → thông báo i18n kèm gợi ý chuyển DNG (không ship rawler; Q-P01-04) | Thông báo i18n + gợi ý DNG | Pass | M |
| TC-INT-RAW-012 | File RAW bị cắt ngắn 50% / header hỏng / 0 byte | Err có kiểm soát, không panic/segfault, UI nhận lỗi | Pass | H |
| TC-INT-RAW-013 | So sánh LibRaw vs `rawler` trên cùng bộ ảnh: kích thước, black/white level, CFA | Cùng kết quả (dung sai ghi nhận) | Pass | M |
| TC-INT-RAW-014 | Metadata đa dạng: EXIF ống kính, GPS, IPTC UTF-8 tiếng Việt | Đúng | M |
| TC-INT-RAW-015 | Decode đồng thời 4 file ở 4 thread, không race trên LibRaw (mỗi thread instance riêng) | Không crash, kết quả bằng decode tuần tự (hash) | H |
| TC-INT-RAW-016 | Decode ảnh 100MP (GFX100S II) với giới hạn RAM 8GB | Peak RAM < ngân sách | M |
| TC-INT-RAW-017 | File không phải RAW đổi đuôi (vd. JPEG .ARW) | Phát hiện, lỗi/fallback đúng | M |
| TC-INT-RAW-018 | Ảnh non-RAW: JPEG (progressive, CMYK→từ chối/ICC), TIFF 16-bit, PNG, HEIC, WebP | Đọc đúng ICC, EXIF orientation | H |

```rust
// crates/lr-raw/tests/decode_matrix.rs
use lr_raw::{decode, CfaKind};
use rstest::rstest;

#[rstest]
#[case("raw/fuji/xt4_001.RAF",  CfaKind::XTrans, 6240, 4160)]
#[case("raw/sony/a7m3_001.ARW", CfaKind::Bayer,  6024, 4024)]
#[case("raw/canon/r6_001.CR3",  CfaKind::Bayer,  5496, 3670)]
#[case("raw/nikon/z6ii_001.NEF",CfaKind::Bayer,  6048, 4024)]
#[case("raw/dng/pixel7_001.dng",CfaKind::Bayer,  4080, 3072)]
fn decodes_expected(#[case] path: &str, #[case] cfa: CfaKind, #[case] w: u32, #[case] h: u32) {
    let img = decode(&testdata(path)).expect("decode");
    assert_eq!(img.cfa_kind(), cfa);
    assert_eq!((img.active_w(), img.active_h()), (w, h));
    assert!(img.white_level() > img.black_level());
    assert!(img.as_shot_wb().iter().all(|g| g.is_finite() && *g > 0.0));
}

#[test]
fn truncated_raw_does_not_panic() {
    let bytes = std::fs::read(testdata("raw/sony/a7m3_001.ARW")).unwrap();
    let r = std::panic::catch_unwind(|| lr_raw::decode_bytes(&bytes[..bytes.len()/2]));
    assert!(r.is_ok(), "panicked");
    assert!(r.unwrap().is_err());
}
```

Ma trận camera tối thiểu cho MVP: Fuji X-T3/X-T30 II (X-Trans IV), X-T5/X-H2 (X-Trans V 40MP), X-E4; Sony A7 III, A7 IV, A7R V, A6400; Canon R6, R5, 90D (CR3/CR2); Nikon Z6 II, Z8, D750; DNG: iPhone ProRAW, Pixel, Leica Q2.

## 2. Pipeline đầy đủ: CPU reference vs GPU (nhóm PIPE)

Nguyên tắc: pipeline CPU (reference, f32 chính xác) là oracle; GPU (wgpu WGSL) phải khớp trong ΔE tolerance (f16 intermediate cho phép sai lệch lớn hơn).

| ID | Kịch bản | Metric | Ngưỡng | Pri |
|---|---|---|---|---|
| TC-INT-PIPE-001 | Demosaic Bayer (RCD/hq Menon 2007 clean-room; `amaze` chỉ là alias nạp cũ) CPU vs GPU, ảnh chart | ΔE2000 mean / p99 | <= 0.3 / <= 1.0 | H |
| TC-INT-PIPE-002 | Demosaic X-Trans (Markesteijn 3-pass) CPU vs GPU | ΔE2000 mean / p99 | <= 0.5 / <= 1.5 (cho phép khác biệt ở cạnh) | H |
| TC-INT-PIPE-003 | WB + exposure + contrast + HL/Sh/W/B | ΔE2000 max | <= 0.5 | H |
| TC-INT-PIPE-004 | Tone curve + HSL 8 band + Color Grading | ΔE2000 mean / p95 | <= 0.3 / <= 0.8 | H |
| TC-INT-PIPE-005 | Clarity/Texture/Dehaze/Sharpen/NR (lọc không gian) | SSIM | >= 0.995 | H |
| TC-INT-PIPE-006 | LUT .cube 33³ (tetrahedral) | ΔE2000 mean | <= 0.2 | M |
| TC-INT-PIPE-007 | Mask (brush/linear/radial/luminance range) + local adjust | ΔE2000 mean trong vùng mask | <= 0.3 | H |
| TC-INT-PIPE-008 | Retouch: skin smooth high-pass + mask da | SSIM | >= 0.99 | H |
| TC-INT-PIPE-009 | Export tile-based vs full-frame (ảnh 61MP) | Khác biệt tại biên tile | ΔE2000 max <= 0.1 (không có seam) | H |
| TC-INT-PIPE-010 | Preview pyramid (2–4MP) vs full-res downscale | ΔE2000 mean | <= 1.0; hướng/độ tương phản giống | M |
| TC-INT-PIPE-011 | Toàn pipeline "preset Tone kem" trên 20 ảnh đại diện CPU vs GPU | ΔE2000 mean / p95 | <= 0.5 / <= 1.5 | H |
| TC-INT-PIPE-012 | Tính xác định: cùng input + adapter → output bit-identical 2 lần chạy | hash | Bằng nhau | H |
| TC-INT-PIPE-013 | Node cache: kéo slider node 5 → các node 1–4 không tính lại (đếm dispatch bằng tracing span) | số dispatch | = đúng kỳ vọng | H |
| TC-INT-PIPE-014 | Thiết bị mất (device lost) / reset driver giữa chừng | Khôi phục + render lại, không crash | Pass | H |
| TC-INT-PIPE-015 | Thiếu VRAM (giả lập giới hạn): tự giảm tile size/fallback CPU | Hoàn thành, có cảnh báo | Pass | H |
| TC-INT-PIPE-016 | Backend: DX12 vs Vulkan cùng ảnh | ΔE2000 mean | <= 0.3 | M |
| TC-INT-PIPE-017 | Adapter software (WARP/llvmpipe) chạy được toàn pipeline (CI) | Pass, chậm chấp nhận | Pass | M |
| TC-INT-PIPE-018 | Ảnh 16-bit TIFF/ProPhoto input → sRGB/P3 output với ICC nhúng | ICC đúng | Pass | M |
| TC-INT-PIPE-019 | Không NaN/Inf trong buffer trung gian (readback debug) với ảnh cháy sáng/đen tuyệt đối | 0 NaN | Pass | H |

```rust
// crates/lr-pipeline/tests/cpu_gpu_parity.rs  (TC-INT-PIPE-011)
#[test]
#[cfg_attr(not(feature = "gpu-tests"), ignore)]
fn preset_tone_kem_cpu_gpu_parity() {
    let gpu = GpuContext::new_any().expect("no adapter");
    for name in representative_set() {
        let raw = lr_raw::decode(&testdata(name)).unwrap();
        let edit = Preset::builtin("tone_kem").apply(Edit::default(), 100);
        let cpu_img = Pipeline::cpu().render(&raw, &edit, Size::Preview4MP);
        let gpu_img = Pipeline::gpu(&gpu).render(&raw, &edit, Size::Preview4MP);
        let s = lr_testkit::compare(&cpu_img, &gpu_img);
        assert!(s.de2000_mean <= 0.5, "{name}: mean {}", s.de2000_mean);
        assert!(s.de2000_p95  <= 1.5, "{name}: p95 {}", s.de2000_p95);
    }
}
```

## 3. AI model qua ONNX (nhóm AI)

| ID | Kịch bản | Kiểm tra | Ngưỡng | Pri |
|---|---|---|---|---|
| TC-INT-AI-001 | BiSeNet face parsing CPU EP | IoU lớp skin/eyes/lips/hair trên bộ eval | skin >= 0.90; eyes >= 0.75; lips >= 0.80; hair >= 0.85 | H |
| TC-INT-AI-002 | Cùng model qua **DirectML EP** | Output vs CPU: mean abs diff của logits | <= 1e-2; IoU chênh <= 0.01 | H |
| TC-INT-AI-003 | MediaPipe face landmarker (468/478 điểm) | NME (chuẩn hóa theo khoảng cách 2 mắt) | <= 3.5% | H |
| TC-INT-AI-004 | LaMa inpaint (xóa mụn/vật thể nhỏ) | Mask nhỏ 64px trên nền da: PSNR/LPIPS so với ground-truth tổng hợp | PSNR >= 30dB (vùng) | M |
| TC-INT-AI-005 | Subject/sky segmentation | IoU | subject >= 0.92; sky >= 0.93 | M |
| TC-INT-AI-006 | AI denoise (v1) | PSNR cải thiện ISO 6400+; không làm mất chi tiết (SSIM với ảnh sạch) | ΔPSNR >= +3dB | M |
| TC-INT-AI-007 | Không có GPU/DirectML (máy cũ, driver lỗi) | Tự fallback CPU, thông báo, hoàn thành trong timeout | Pass | H |
| TC-INT-AI-008 | Model lazy-load: không tải khi tính năng tắt; RAM tăng chỉ khi bật; giải phóng sau idle | RAM trước/sau | Δ khớp spec | H |
| TC-INT-AI-009 | Model file hỏng/thiếu checksum | Từ chối, tải lại, thông báo | Pass | H |
| TC-INT-AI-010 | Cache mask theo ảnh (hash ảnh + version model); đổi version → invalid | Cache hit/miss đúng | Pass | M |
| TC-INT-AI-011 | Bias audit: IoU/NME theo nhóm Fitzpatrick II–V & Monk 3–7, tuổi, kính, khẩu trang | Chênh lệch giữa nhóm | <= 3 điểm % IoU | H |
| TC-INT-AI-012 | Ảnh nhiều người (nhóm cưới/kỷ yếu 10+ mặt), mặt nghiêng, mặt nhỏ | Phát hiện >= 90% mặt rõ | Pass | M |
| TC-INT-AI-013 | Ảnh không có mặt → mask rỗng, UI hiển thị hướng dẫn, không lỗi | Pass | H |
| TC-INT-AI-014 | Hủy tác vụ AI giữa chừng (cancel) | Giải phóng tài nguyên < 500ms | M |
| TC-INT-AI-015 | Kiểm tra license model trong manifest ≠ nhóm cấm thương mại | CI gate | H |

```rust
// TC-INT-AI-002
#[test]
#[cfg(all(windows, feature = "directml-tests"))]
fn faceparse_directml_matches_cpu() {
    let img = load_eval_image("asian_skin/portrait_017.png");
    let cpu = FaceParser::new(Provider::Cpu).run(&img).unwrap();
    let dml = FaceParser::new(Provider::DirectMl).run(&img).unwrap();
    assert!(mean_abs_diff(&cpu.logits, &dml.logits) < 1e-2);
    assert!((iou(&cpu.skin, &dml.skin) - 1.0).abs() < 0.01);
}
```

## 4. IPC contract UI ↔ core (nhóm IPC)

Cách làm: kiểu dữ liệu sinh từ Rust (`specta`/`ts-rs`) → file `bindings.ts`; snapshot JSON Schema của mọi command/event; test contract hai phía.

| ID | Kịch bản | Kỳ vọng | Pri |
|---|---|---|---|
| TC-INT-IPC-001 | Snapshot schema mọi command (`open_image`, `set_param`, `apply_preset`, `export`, `get_histogram`, `set_locale`…) | Đổi schema = diff PR bắt buộc, version bump | H |
| TC-INT-IPC-002 | `bindings.ts` sinh lại khớp commit (CI kiểm `git diff --exit-code`) | Không diff | H |
| TC-INT-IPC-003 | Frontend gọi command với tham số sai kiểu/ngoài khoảng | Core trả lỗi có mã + key i18n, không panic | H |
| TC-INT-IPC-004 | Lỗi core (`Err`) được ánh xạ thành thông báo VI/EN đúng ngôn ngữ hiện tại | Đúng | H |
| TC-INT-IPC-005 | Event tiến trình (export, batch, AI) gửi tuần tự, có `done`/`cancelled`/`error` kết thúc | Luôn có terminal event | H |
| TC-INT-IPC-006 | Throttle: kéo slider 1000 sự kiện/s → core xử lý tối đa theo frame, bỏ frame cũ (latest-wins) | Số render ≤ số frame | H |
| TC-INT-IPC-007 | Hủy: gửi `cancel(job_id)` → job dừng < 200ms | Pass | M |
| TC-INT-IPC-008 | Payload lớn (histogram, mask) dùng shared texture/binary channel, không base64 qua JSON | Không có chuỗi base64 > 64KB trong traffic | M |
| TC-INT-IPC-009 | Capability/permission Tauri v2: UI chỉ gọi được command trong allowlist; không `fs` rộng | Config audit | H |
| TC-INT-IPC-010 | Webview reload/crash → core giữ phiên, UI khôi phục | Pass | M |
| TC-INT-IPC-011 | Phiên bản core ≠ UI (sai build) → phát hiện & thông báo | Pass | L |
| TC-INT-IPC-012 | Thứ tự: undo/redo qua IPC khớp store UI sau 500 thao tác ngẫu nhiên (model-based test) | Trạng thái bằng nhau | M |

```ts
// ui/tests/contract/ipc.contract.test.ts (TC-INT-IPC-003/004)
import { mockIPC } from '@tauri-apps/api/mocks';
import { commands } from '$lib/bindings';
it('maps core error to localized message', async () => {
  mockIPC((cmd) => { if (cmd === 'open_image') throw { code: 'RAW_UNSUPPORTED', i18n: 'error.raw.unsupported' }; });
  await setLocale('vi');
  const r = await commands.openImage('x.RAF');
  expect(r.status).toBe('error');
  expect(formatError(r.error)).toMatch(/không được hỗ trợ/i);
});
```

## 5. File IO, sidecar, đồng thời (nhóm IO)

| ID | Kịch bản | Kỳ vọng | Pri |
|---|---|---|---|
| TC-INT-IO-001 | Ghi sidecar đồng thời từ 8 thread cho cùng ảnh (batch + UI) | Không hỏng file, last-writer-wins có thứ tự, không mất lock | H |
| TC-INT-IO-002 | Crash giữa lúc ghi (kill process, fault injection tại fsync) | Sidecar cũ còn nguyên hoặc mới hoàn chỉnh (atomic) | H |
| TC-INT-IO-003 | Hash file RAW gốc trước/sau toàn bộ luồng chỉnh/export | Không đổi (non-destructive) | H |
| TC-INT-IO-004 | Thư mục chỉ-đọc, ổ mạng/NAS, OneDrive placeholder, USB bị rút | Báo lỗi i18n, giữ edit trong bộ nhớ + gợi ý lưu chỗ khác | H |
| TC-INT-IO-005 | Đường dẫn dài > 260, Unicode (dấu tiếng Việt, emoji, CJK), khoảng trắng | Hoạt động | H |
| TC-INT-IO-006 | Thay đổi file ngoài app (đổi tên/xóa/di chuyển) khi đang mở → file watcher cập nhật | Pass | M |
| TC-INT-IO-007 | Thư mục 10.000 file: quét, thumbnail nền, UI không đơ, RAM < trần | Pass | H |
| TC-INT-IO-008 | SQLite thumbnail cache: song song đọc/ghi, WAL, hỏng DB → tự tạo lại | Pass | H |
| TC-INT-IO-009 | Export JPEG/TIFF 8/16-bit, sRGB/P3/AdobeRGB, nhúng ICC, giữ EXIF (xóa GPS tùy chọn) | Metadata đúng, ICC đúng | H |
| TC-INT-IO-010 | Đủ dung lượng đĩa? Hết dung lượng khi export | Hủy sạch file dở, báo lỗi | H |
| TC-INT-IO-011 | Xung đột tên file đích (ghi đè/đổi tên/bỏ qua) | Theo lựa chọn | M |
| TC-INT-IO-012 | Copy/paste/sync settings giữa 200 ảnh | Mọi sidecar đúng | H |
| TC-INT-IO-013 | Tương thích sidecar khi di chuyển thư mục sang máy khác (đường dẫn tương đối) | Mở đúng | M |
| TC-INT-IO-014 | Import preset `.xmp` từ thư mục LR thật (50 file preset cộng đồng, license hợp lệ) | >= 95% không lỗi; unsupported báo rõ | H |
| TC-INT-IO-015 | Đọc XMP sidecar của LR cạnh RAW (rating, label) → hiển thị sao/cờ | Pass | M |

## 6. Update flow với mock server (nhóm UPD)

Mock bằng `wiremock`/`axum`, chạy trong test; chữ ký Ed25519 bằng khóa test.

| ID | Kịch bản | Kỳ vọng | Pri |
|---|---|---|---|
| TC-INT-UPD-001 | Manifest mới hơn, chữ ký đúng → hiện thông báo, tải, verify SHA-256, cài | Pass | H |
| TC-INT-UPD-002 | Chữ ký sai/manifest bị sửa | Từ chối, log, không cài | H |
| TC-INT-UPD-003 | Mất mạng giữa lúc tải → resume (Range) hoặc thử lại, không hỏng bản cài | Pass | H |
| TC-INT-UPD-004 | Server 5xx/timeout → app vẫn chạy bình thường offline, không chặn UI | Pass | H |
| TC-INT-UPD-005 | Downgrade attack (manifest phiên bản thấp hơn) | Từ chối | H |
| TC-INT-UPD-006 | Kênh stable/beta; rollout % (staged) theo hash máy | Đúng | M |
| TC-INT-UPD-007 | Người dùng tắt auto-update → không có request nào ra ngoài (kiểm bằng proxy ghi) | 0 request | H |
| TC-INT-UPD-008 | Tải model AI mới (delta) — verify checksum; hỏng → xóa & thử lại | Pass | M |
| TC-INT-UPD-009 | Kích hoạt online thành công, thiết bị vượt giới hạn hoặc server lỗi; chặn mạng và tiến đồng hồ, kiểm license offline hợp lệ (DEC-140) | State machine đúng; không yêu cầu kiểm tra lại bắt buộc, không có grace; license hợp lệ (kèm token hợp lệ nếu có) dùng offline vô thời hạn; CRL ký tùy chọn ≤ 1 lần/30 ngày theo lịch kiểm tra cập nhật (DEC-140) | H |
| TC-INT-UPD-010 | Telemetry/crash report opt-in: mặc định tắt; tắt → không gửi; bật → payload không chứa đường dẫn ảnh/PII (kiểm tra scrub) | Pass | H |
| TC-INT-UPD-011 | Nâng cấp đang chạy ảnh (đang export) → hoãn cài tới khi xong | Pass | M |

## 6b. Bổ sung từ áp CHG-001…009 (DEC-161)

Nguồn chi tiết: `verification.md` của spec tương ứng (cột "Spec").

| ID | Kịch bản | Kỳ vọng | Pri | Spec |
|---|---|---|---|---|
| TC-INT-PIPE-020 | Graph có A01–A05: kéo `tone.shadows` 50 lần; đổi `geometry.orientation` | span A03 = 0, phân tích nền không bị hủy; đổi orientation → A01–A04 chạy lại; N14/N15 dùng mask rỗng khi chưa xong | H | P02 (CHG-001) |
| TC-INT-PIPE-021 | Đổi `exposure.ev` vs `exposure.hl_reconstruct` trên RAW thật | `ev` → N04 hit; `hl_reconstruct` → N04 miss + hạ nguồn | H | P02 (CHG-003) |
| TC-INT-PIPE-022 | Chỉ đổi `denoise.*` | N04 và pyramid hit, chỉ N04N(L) trở xuống chạy (DEC-152) | H | P02 (CHG-005) |
| TC-INT-PIPE-023 | Đổi tham số develop từ N05 trở xuống khi có `heal.ops` | N04R hit | H | P02 (CHG-006) |
| TC-INT-IPC-013 | Job `queued`/`paused` + `job://queue-changed` | mỗi job đúng 1 sự kiện kết thúc | H | F04 (CHG-008) |
| TC-INT-EXP-010 | `exp_start` với `paramsSnapshot` | xuất theo bản chụp, không đọc lại sidecar; thiếu khóa → `E_INVALID_ARG{path}` | H | P12 (CHG-008) |
| TC-INT-EXP-011 | Pause/cancel rồi resume hàng đợi xuất | tệp `.literaw-tmp` xóa ≤ 2 s; ảnh dở xuất lại từ đầu | H | P12 (CHG-008) |
| TC-INT-LIB-010 | Gỡ thư mục khỏi thư viện | gọi `face_data_delete{folderId}`, dữ liệu nhóm người của thư mục bị xóa | H | U02 (CHG-008) |

## 7. Chạy & CI

| Nhóm | Chạy ở | Khi nào |
|---|---|---|
| RAW (mẫu nhỏ) | ENV-CI-LINUX/WIN | Mỗi PR |
| RAW (đủ ma trận, 100MP) | ENV-CI-WIN | Nightly |
| PIPE CPU vs GPU (WARP) | ENV-CI-WIN | Nightly |
| PIPE GPU thật | ENV-GPU | Nightly + RC |
| AI DirectML | ENV-GPU | Nightly + khi đổi model |
| IPC | ENV-CI-LINUX | Mỗi PR |
| IO | ENV-CI-WIN + Linux | Mỗi PR (nhẹ) |
| UPD | ENV-MOCK | Mỗi PR; staging thật mỗi RC |

## 8. Tiêu chí pass tổng
- 100% TC mức H pass; mức M >= 95%; Expected-fail (vd. NEF HE*) được ghi rõ trong release notes.
- Không có diff schema IPC chưa duyệt.
- Không rò rỉ: sau test suite, handle/VRAM trở về baseline (kiểm bằng test teardown).

## 9. Danh mục TC SPEC-P04 (CHG-012)
- TC-INT-COLOR-001: parity GPU vs CPU trên G1-RAMP+G2+G6, nodes N05+N06 và N18, MT-1: ΔE00 mean ≤ 0.1, p95 ≤ 0.5, max ≤ 1.0, NaN/Inf = 0 (REQ-P04-17).
- TC-INT-COLOR-002: import DCP hợp lệ → id `dcp:<hash>`, chép vào APPDATA; DCP hỏng → `E_INVALID_ARG`; policy 2 không chép vào preset export (REQ-P04-09..11).
- TC-INT-COLOR-003: đổi profile hiển thị/màn hình (thủ công, colorimeter); ghi kết quả vào verification (REQ-P04-14).

## 10. Danh mục TC SPEC-P05 (CHG-013)
- TC-INT-TONE-001: chấm thẻ xám WB ⇒ ΔE00 < 2; vùng clip ⇒ `E_INVALID_ARG`; ngoài biên ⇒ `clamped`; toạ độ ngoài ảnh ⇒ `E_INVALID_ARG{reason:"out_of_bounds"}` (AC-P05-04, REQ-P05-06/-07).
- TC-INT-TONE-002: tone + presence (G2), preview L2 (upsampled) vs export L0 (downsampled): ΔE00 p95 ≤ 1.0; texture kiểm ở 1:1 (AC-P05-09, REQ-P05-12..14).
- TC-INT-TONE-003: AUTO-SET trên SYN-EXP: |ℓ_key| ≤ 0.5 EV; ≥ 80 % ảnh thủ công cải thiện; deterministic; ≤ 20 ms; thủ công, mức M (AC-P05-13, REQ-P05-19).
- TC-INT-TONE-004: parity GPU vs CPU trên G1+G2+G6 (WB, exposure, tone, presence, vibsat) với dgpu/igpu/software: ΔE00 mean ≤ 0.1, p95 ≤ 0.5, max ≤ 1.0, NaN/Inf = 0 (AC-P05-14, REQ-P05-20/-21).

## 11. Danh mục TC SPEC-P06 (CHG-0064)
- `TC-INT-CRV-001`: N09 trung tính bị bỏ qua (`skipped`, key output = key input, Mega-Pass tắt `HAS_CURVE` giữ nguyên bit); cache key theo nội dung LUT (`A→B→A` trúng cache; đổi `splits` khi `parametric = 0` giữ nguyên khóa) (AC-P06-08, REQ-P06-10).

## 12. Danh mục TC SPEC-U07 (CHG-0067)
- `TC-INT-ONB-001`: `app_gpu_selftest` trên máy thật Tier B (≤ 2 s, trả `tier` khớp `gpu_list_adapters` NFR-025), `onboarding_get_state`/`onboarding_set_state` ghi nguyên tử + khôi phục `.corrupt-<ts>`, `samples_list`/`samples_open` sao chép idempotent có kiểm SHA-256 (AC-U07-07, REQ-U07-09/-11).

## 13. Danh mục TC SPEC-U08 (CHG-0065)
- `TC-INT-BAT-001`: `batch_copy` + `batch_paste` nhóm mặc định và nhóm `masks` (giữ mask cọ ảnh đích, lọc mask cọ nguồn, nhớ lựa chọn lần sau) (AC-U08-01).
- `TC-INT-BAT-002`: Dán 10 ảnh có 1 sidecar chỉ đọc và 1 sidecar `schema_version` mới hơn → 8 ảnh đổi với 1 entry `common.history.paste_settings` cùng `batchId`, 2 ảnh vào `skipped[]`, hash ảnh gốc không đổi, ảnh đang mở cập nhật preview ≤ 100 ms (AC-U08-02).
- `TC-INT-BAT-003`: `batch_undo` lô 200 ảnh khi ảnh #7 đã chỉnh tiếp → 199 ảnh về tham số trước lô (< 3 s), ảnh #7 giữ nguyên và báo `edited_after_batch` (AC-U08-04).
- `TC-INT-BAT-004`: Đồng bộ nhóm `retouch` qua `GuardrailEngine::limit(LimitSource::Sync, …)` theo ngữ cảnh ảnh đích → kẹp đúng trần, `SyncReport.limited` liệt kê ảnh bị kẹp (AC-U08-05).
- `TC-INT-BAT-005`: Đồng bộ có `liquify` khi ảnh chủ 1 mặt và 6 ảnh đích (4 ảnh 1 mặt, 1 không mặt, 1 ba mặt) → đòi `liquifyConfirmed=true`; áp đúng 4 ảnh 1 mặt, bỏ nhóm `liquify` với `no_face`/`ambiguous_face` cho 2 ảnh còn lại mà vẫn áp nhóm khác (AC-U08-06).
- `TC-INT-BAT-006`: Tự đồng bộ (`batch_auto_sync_set`/`get`) trên 50 ảnh: debounce 300 ms, lan giá trị tuyệt đối, không lan Undo/crop/mask/heal/retouch/liquify, tự tắt khi chọn ≤ 1 ảnh hoặc đổi thư mục (AC-U08-07).
- `TC-INT-BAT-007`: *(Hoãn v1.x)* Đồng ý nhóm theo người (`face_consent_*`), lưu mã hóa DPAPI trong `faces.db`, 0 vector/ảnh cắt trong sidecar/xuất/log/chẩn đoán (AC-U08-10).
- `TC-INT-BAT-008`: *(Hoãn v1.x)* `face_data_delete` ≤ 2 s xóa sạch dữ liệu thư mục trong `faces.db`, giữ thiết lập đã áp (AC-U08-11).
- `TC-INT-BAT-009`: *(Hoãn v1.x)* Gom cụm `FACE-GROUP-300` tất định giữa CPU/GPU, BCubed F1 ≥ 0,90, chênh theo Monk ≤ 0,05 (AC-U08-12).
- `TC-INT-BAT-010`: Đồng bộ `retouch` với hệ số Amount 0–150 % qua `limit()` cho nhiều tập ảnh rồi xuất (AC-U08-14).
- `TC-INT-BAT-011`: `exp_pause` (≤ 2 s, xóa `.tmp`, phát `job://paused{reason:'user'}`), `exp_resume` (làm lại ảnh dở), `exp_cancel` (≤ 2 s / p95 ≤ 200 ms, tóm tắt `k/N`) (AC-U08-16).
- `TC-INT-BAT-012`: Bền vững `queue.json` (`schema_version`, `seq`, bản chụp tham số trong core): kill khi đang xuất → mở lại không tự chạy, Tiếp tục xuất nốt phần còn lại theo bản chụp cũ và giữ nguyên `{seq}` (AC-U08-17).
- `TC-INT-BAT-013`: Kiểm tra log và gói chẩn đoán U08 với đường dẫn Unicode: 0 đường dẫn đầy đủ, tên tệp nguồn hay tên nhóm người (AC-U08-20).
- `TC-INT-BAT-014`: `batch_match` trên `BATCH-MATCH-20` (đường CPU): |Δmean L\*| ≤ 2, trung tính ≤ ΔE00 2, 1 entry History `paste_settings` cùng `batchId`, bit-identical giữa 1/8 luồng và có/không GPU (AC-U08-21).
- `TC-INT-BAT-015`: `batch_match` với ảnh cháy > 40 %, |ΔEV| > 3, đơn sắc không trung tính → vào `skipped[]` (`clipped`/`extreme`/`no_neutral`, không đổi sidecar); tham chiếu cháy > 40 % → `job://failed{E_INVALID_ARG}` trước khi ghi ảnh nào; `batch_undo` khôi phục < 3 s (AC-U08-22).
