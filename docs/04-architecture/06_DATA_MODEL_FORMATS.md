# 06 — Data Model & File Formats

- **Mục đích:** Định nghĩa schema sidecar, history, preset, mapping .xmp, .cube, SQLite cache, settings, locale.
- **Phạm vi:** `literaw-io`, `literaw-preset`, `literaw-core::params`.
- **Chủ sở hữu:** Tech Lead
- **Trạng thái:** Draft
- **Liên kết:** [02_IMAGE_PIPELINE](02_IMAGE_PIPELINE.md), [ADR-007](adr/ADR-007-sidecar-vs-catalog.md), [ADR-008](adr/ADR-008-i18n-library.md)

## 1. Sidecar `.literaw.json`
Đặt cạnh ảnh: `IMG_0001.RAF` → `IMG_0001.RAF.literaw.json` (giữ đuôi gốc để tránh trùng RAW+JPEG cùng tên). Mã hóa UTF-8, JSON, pretty (indent 2) để diff/backup dễ; file < 64 KB thường lệ.
### 1.1 Cấu trúc
```json
{
  "$schema": "https://literaw.app/schema/sidecar/3.json",
  "schema_version": 3,
  "app": {"name": "LiteRAW Studio", "version": "1.0.0"},
  "source": {
    "filename": "IMG_0001.RAF", "size": 52428800,
    "fast_hash": "b3:9f2c…",
    "camera": {"make": "FUJIFILM", "model": "X-T5"},
    "orientation": 1
  },
  "meta": {"rating": 4, "flag": "pick", "color_label": "green", "keywords": ["cuoi","studio"], "caption": "", "last_batch_id": "01J…"},
  "params": {
    "wb": {"mode": "custom", "temp_k": 5600, "tint": 8},
    "exposure": {"ev": 0.35, "hl_reconstruct": "opposed"},
    "tone": {"highlights": -35, "shadows": 25, "whites": 5, "blacks": -10, "contrast": 8, "method": "auto"},
    "curve": {"rgb": [[0,0],[0.25,0.22],[0.75,0.80],[1,1]], "r": [], "g": [], "b": []},
    "presence": {"texture": 5, "clarity": -8, "dehaze": 0, "skin_protect": true},
    "hsl": {"red": {"h": 0, "s": -5, "l": 3}, "orange": {"h": -4, "s": -8, "l": 6}},
    "vibrance": 12, "saturation": -4,
    "grading": {"shadows": {"h": 200, "s": 15, "l": 0}, "mids": {"h":30,"s":5,"l":0}, "highlights": {"h": 45, "s": 10, "l": 0}, "global": {"h":0,"s":0,"l":0}, "blending": 50, "balance": 0},
    "profile": {"id": "vn_neutral", "intensity": 100},
    "look": {"lut_id": "vn_cream_film", "amount": 80, "skin_protect": 60},
    "denoise": {"luma": 20, "chroma": 30, "mode": "classic"},
    "sharpen": {"amount": 40, "radius": 1.0, "detail": 25, "mask": 20},
    "lens": {"enable": true, "profile_id": "auto"},
    "geometry": {"crop": {"x": 0.02, "y": 0.03, "w": 0.95, "h": 0.94, "angle": -0.4, "aspect": "4:5"}},
    "effects": {"grain": {"amount": 15, "size": 35, "roughness": 50}, "vignette": {"amount": -10, "midpoint": 50, "feather": 60, "roundness": 0}}
  },
  "masks": [
    {"id": "m1", "name": "Da mặt", "type": "ai", "face_ref": {"faceId": "9f2c4e7a1b3d5c60", "bboxNorm": [0.31, 0.22, 0.18, 0.26]}, "ai": {"task": "face_parts", "classes": ["face_skin"], "model": "mediapipe-selfie-multiclass@1.0.0", "capability": "full"},
     "refine": {"feather": 6, "expand": 0, "delta_rle": null}, "invert": false, "opacity": 100,
     "adjust": {"exposure": 0.1, "texture": -12}},
    {"id": "m2", "type": "linear", "geom": {"x0":0.5,"y0":0.0,"x1":0.5,"y1":0.4,"feather":0.5}, "adjust": {"exposure": -0.4}},
    {"id": "m3", "type": "brush", "strokes": [{"r": 0.03, "feather": 0.5, "flow": 1.0, "pts": [[0.31,0.4],[0.32,0.41]]}], "adjust": {"shadows": 20}}
  ],
  "retouch": {
    "layers": [
      {"id": "r1", "type": "skin_smooth", "algo": "natural", "params": {"smooth": 0.45, "tex_keep": 0.65, "dnb": 0.3}, "mask": {"ref": "m1"}, "opacity": 100, "enabled": true},
      {"id": "r3", "type": "liquify", "face_ref": {"faceId": "9f2c4e7a1b3d5c60", "bboxNorm": [0.31, 0.22, 0.18, 0.26]}, "sliders": {"face_slim": 20, "eye_enlarge": 10}, "manual_field": null}
    ]
  },
  "heal": {"ops": [{"id": "01JF8Z5K2Q9W3X4Y5Z6A7B8C9D", "mode": "heal", "shape": {"kind": "spot", "c": [0.41, 0.33], "r": 0.006}, "feather": 50, "opacity": 1, "enabled": true, "source": {"offset": [0.02, 0.01], "picked": "auto"}}]},
  "history": {"head": 12, "entries": ["…xem §2"]},
  "snapshots": [{"id": "s1", "name": "Bản trước retouch", "created": "2026-03-01T10:20:00Z", "params_ref": "inline"}],
  "ext": {}
}
```
### 1.2 Quy tắc
- Mọi giá trị **trung tính = mặc định** có thể **bỏ khỏi file** (sparse) → file nhỏ; loader điền default từ `ParamSchema`.
- Tọa độ chuẩn hóa 0..1 theo ảnh **sau lens, trước crop** (xem 02).
- `fast_hash`: blake3 của 64 KB đầu + 64 KB cuối + size; dùng nhận diện khi file đổi tên/di chuyển; nếu lệch → hiển thị cảnh báo "ảnh gốc đã thay đổi" nhưng vẫn áp tham số.
- Trường lạ: **giữ nguyên** (forward-compat) trong `ext` hoặc nơi gốc; không xóa.
- Ghi atomic, `.bak` 1 bản; khóa file mềm (`.literaw.lock`) tránh 2 instance ghi.
- `meta.last_batch_id?` (ULID/UUID, tùy chọn; CHG-008): id lô chép/dán/đồng bộ gần nhất áp lên ảnh, dùng để hoàn tác lô; ghi cùng lần ghi nguyên tử với params + entry History (xem §2). Thiếu ⇒ ảnh không thuộc lô nào. Không đổi `schema_version`.
- Mặt tham chiếu bằng `face_ref {faceId, bboxNorm}` (CHG-002) đặt ở cấp mask/layer, không lồng trong `ai` (DEC-151), **không** lưu `face_index`, landmark hay pixel mặt. Sidecar **không chứa embedding/nhãn nhóm người** (DEC-108; xem §6.2).
### 1.3 Versioning & migration
- `schema_version` số nguyên (hiện tại **3**: v2 CHG-002/004 `face_index` → `face_ref`, `migrate_v1_to_v2`; v3 CHG-006 section `heal` ở gốc tài liệu — phong bì P02 `params/2`, op theo M06 — và `meta.context_id`, `migrate_v2_to_v3`; DEC-160); loader hỗ trợ đọc ≤ N, ghi luôn N hiện tại.
- Migration là chuỗi hàm thuần `migrate_vN_to_vN+1(Value) -> Value` trong `literaw-io::migrate`, có test snapshot (`insta`) với fixture mỗi version (`testdata/sidecars/v<N>/*.json`).
- Mở file có `schema_version` > hỗ trợ: chế độ **chỉ đọc + cảnh báo** (không ghi đè) — "Hãy cập nhật ứng dụng".
- Thay đổi tương thích (thêm trường tùy chọn) không tăng version; thay đổi phá vỡ (đổi nghĩa/đơn vị) tăng version + migration.

## 2. Edit history & snapshots
```json
{"history": {"head": 3, "entries": [
  {"i": 1, "t": "2026-03-01T10:00:02Z", "label_key": "edit.basic.temp_k", "patch": [{"op":"replace","path":"/params/wb/temp_k","value":5600,"old":5200}]},
  {"i": 2, "t": "…", "label_key": "edit.basic.shadows", "patch": [{"op":"replace","path":"/params/tone/shadows","value":25,"old":0}]},
  {"i": 3, "t": "…", "label_key": "common.history.preset_apply", "meta": {"preset_id": "vn_cream_film"}, "patch": ["…"]}
]}}
```
- Entry của lô chép/dán/đồng bộ (U08) có `label_key = common.history.paste_settings` và `batch_id` (= `meta.last_batch_id` lúc ghi, tùy chọn, CHG-008).
- Dạng **JSON-Patch (RFC 6902) có `old`** (để undo không cần giữ state cũ). Gộp thay đổi liên tiếp cùng `path` trong 800 ms (coalesce — kéo slider chỉ thành 1 entry).
- Giới hạn: giữ **≥ 1 000 entry** gần nhất (REQ-P13-20, RAM ≤ 16 MB; sidecar chỉ lưu 50 entry cuối; tool-leaf hoặc `common.history.*` làm `label_key`, Q-P13-05); cũ hơn gộp thành 1 "baseline" snapshot ẩn.
- **Snapshot** (người dùng đặt tên): lưu **toàn bộ params** inline (sparse) — độc lập history. Tối đa 20/ảnh. Có "Virtual copy" (v1): nhiều phiên bản params cho cùng RAW → `versions[]` (v1, ngoài MVP).
- History có thể tắt lưu vào sidecar (cài đặt "Không lưu lịch sử vào file") — mặc định bật 50 entry cuối khi lưu; đầy đủ trong RAM.

## 3. Preset JSON
```json
{
  "$schema": "https://literaw.app/schema/preset/1.json",
  "schema_version": 1,
  "id": "vn_cream_film",
  "version": "1.2.0",
  "name": {"vi": "Cream Film (Da kem)", "en": "Cream Film"},
  "description": {"vi": "Tông kem ấm, da mịn, đen lift nhẹ.", "en": "Warm cream, soft skin, lifted blacks."},
  "category": "portrait",
  "tags": ["film","warm","vietnam","wedding"],
  "author": "LiteRAW", "license": "proprietary-bundled",
  "scene_hint": {"camera_brand": ["any"], "lighting": ["daylight","window"], "skin": ["light","medium"]},
  "supports": {"raw": true, "jpeg": true},
  "amount_default": 100, "amount_range": [0, 200],
  "params": { "tone": {"highlights": -30}, "look": {"lut_id": "vn_cream_film", "amount": 80, "skin_protect": 60} },
  "includes": {"wb": false, "crop": false, "retouch": false, "masks": false},
  "assets": {"lut": {"file": "luts/vn_cream_film.cube", "sha256": "…", "input_space": "srgb"}},
  "thumbnail": "thumb.jpg",
  "requires_models": [],
  "skin_delta_max": 6.0
}
```
- **Amount 0–200:** với tham số số học: `p = p_neutral + (p_preset − p_neutral)·amount/100` (clamp theo range tham số; vượt 100 = extrapolate); tham số rời rạc (lut_id, method) không scale (amount LUT scale riêng); curve: nội suy điểm.
- `includes` quyết định nhóm nào ghi đè (mặc định **không** áp WB/crop/retouch/masks – tránh phá ảnh).
- Gói preset `.literaw-pack` = zip: `pack.json` + preset JSON + luts/ + thumbs; ký ed25519 (marketplace v2).
- Preset người dùng: `%APPDATA%/LiteRAW/presets/user/*.json`; preset hệ thống: trong tài nguyên app (read-only).

## 4. Mapping `.xmp` (Lightroom/ACR `crs:`) → tham số nội bộ
Đọc XMP (XML RDF) tại `/x:xmpmeta/rdf:RDF/rdf:Description`; thuộc tính (`crs:Exposure2012="+0.35"`) hoặc phần tử; bỏ qua tên miền `crs:` không biết (ghi log "unmapped"). Phiên bản xử lý `crs:ProcessVersion` ≥ 11.0 (2012+) hỗ trợ; PV cũ (2003/2010) → cảnh báo "độ chính xác thấp".
| `crs:` field | Range LR | Tham số nội bộ | Chuyển đổi |
|---|---|---|---|
| `Temperature` (K) / `Tint` | 2000–50000 / −150..150 | `wb.temp_k`, `wb.tint` | trực tiếp; nếu `WhiteBalance="As Shot"` → mode `as_shot` |
| `Exposure2012` | −5..5 | `exposure.ev` | trực tiếp |
| `Contrast2012` | −100..100 | `tone.contrast` | trực tiếp (hệ số thực nghiệm k_c=1.0, hiệu chỉnh bằng test ΔE) |
| `Highlights2012`, `Shadows2012`, `Whites2012`, `Blacks2012` | −100..100 | `tone.highlights/shadows/whites/blacks` | trực tiếp |
| `Texture`, `Clarity2012`, `Dehaze` | −100..100 | `presence.texture/clarity/dehaze` | trực tiếp |
| `Vibrance`, `Saturation` | −100..100 | `vibrance`, `saturation` | trực tiếp |
| `ToneCurvePV2012` (+`Red/Green/Blue`) | list "x, y" 0–255 | `curve.rgb/r/g/b` | chia 255 → 0..1 |
| `ToneCurveName2012` | "Linear"/"Medium Contrast"/"Strong" | `curve.rgb` | tra bảng preset |
| `HueAdjustmentRed…Magenta` | −100..100 | `hsl.<band>.h` | LR dùng 8 band: Red, Orange, Yellow, Green, Aqua, Blue, Purple, Magenta → `red…magenta` (đổi `blue`→`blue`, `purple`→`purple`) |
| `SaturationAdjustment*` | −100..100 | `hsl.<band>.s` | trực tiếp |
| `LuminanceAdjustment*` | −100..100 | `hsl.<band>.l` | trực tiếp |
| `SplitToningShadowHue/Sat`, `SplitToningHighlightHue/Sat`, `SplitToningBalance` | 0–360/0–100, −100..100 | `grading.shadows/highlights`, `balance` | map vào color grading (mids=0) |
| `ColorGradeShadowLum/MidtoneHue/Sat/Lum/HighlightLum/GlobalHue/Sat/Lum/Blending/Balance` | | `grading.*` | trực tiếp |
| `Sharpness`, `SharpenRadius`, `SharpenDetail`, `SharpenEdgeMasking` | 0–150,0.5–3,0–100,0–100 | `sharpen.amount/radius/detail/mask` | amount: scale 100/150 |
| `LuminanceSmoothing`, `LuminanceNoiseReductionDetail`, `ColorNoiseReduction` | 0–100 | `denoise.luma`, `luma_detail`, `chroma` | trực tiếp |
| `GrainAmount`, `GrainSize`, `GrainFrequency` | 0–100 | `effects.grain.amount/size/roughness` | frequency→roughness |
| `PostCropVignetteAmount/Midpoint/Feather/Roundness` | −100..100,0–100,… | `effects.vignette.*` | trực tiếp |
| `LensProfileEnable`, `AutoLateralCA` | 0/1 | `lens.enable`, `lens.ca` | |
| `CropTop/Left/Bottom/Right`, `CropAngle` | 0..1, độ | `geometry.crop` | `x=Left,y=Top,w=Right−Left,h=Bottom−Top` |
| `ConvertToGrayscale` | True/False | `look.bw=true` | gọi mixer B&W (v1) |
| `Look`/`LookTable` (`crs:Table_<hash>` + `crs:LookTable`) với LUT nhúng | | `look.lut` | bóc LUT nhúng nếu parse được (định dạng LR "RGBTable" nhị phân); nếu không → cảnh báo "preset dùng Profile ẩn" |
| `RGBTable`/`RGBTableAmount` / Camera Profile | | `look.lut_id`, `amount` | như trên |
| `Brush/Gradient/Radial` (`crs:MaskGroupBasedCorrections`) | | `masks[]` | Linear/Radial/Brush ánh xạ hình học; Adjust exposure, HL, Sh, contrast, sat, clarity, … → `adjust`; **AI mask LR (subject/sky)** → "unsupported" (thay bằng mask AI của LiteRAW nếu người dùng đồng ý) |
| `HealInfo` (spot) | | `heal.ops[]` (DEC-063, DEC-160) | v1 |
| `CameraProfile`, `ProfileName`, `Distortion/Perspective*`, `Upright*` | | bỏ qua / cảnh báo | |
Quy trình import: parse → bảng map (data-driven `xmp_map.toml`) → `PresetDraft` + `ImportReport {mapped[], approximated[], unsupported[]}` → UI hiển thị báo cáo. Xuất .xmp (v1): ngược lại theo cùng bảng, ghi `crs:` tương thích (chỉ nhóm mapped). Không đọc `.lrtemplate` ở MVP (Lua) — v1.1.
Test: 30 file .xmp mẫu (do người dùng/beta cung cấp), fixture + snapshot `ImportReport`.

## 5. `.cube` LUT
- Đọc: `TITLE`, `DOMAIN_MIN/MAX`, `LUT_1D_SIZE`, `LUT_3D_SIZE`; thứ tự R nhanh nhất; số thực; bỏ `#`. Giới hạn kích thước file 50 MB, size ≤ 65. Cache: lưu LUT đã resample 33³ nhị phân `.lut33` trong `cache/luts/<sha256>`.
- Ghi (xuất look): 33³ trong không gian `look.input_space` (mặc định `srgb`).
- Thư viện LUT người dùng: `%APPDATA%/LiteRAW/luts/`; metadata `luts.json` (id, tên, input_space, sha256).

## 6. SQLite cache & index (`%LOCALAPPDATA%/LiteRAW/cache/index.db`)
Chế độ: WAL, `synchronous=NORMAL`, 1 writer thread, `PRAGMA user_version` = schema version, migration bằng `refinery`/tự viết.
```sql
CREATE TABLE folders (
  id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, last_scan INTEGER, image_count INTEGER);
CREATE TABLE images (
  id INTEGER PRIMARY KEY, folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
  filename TEXT NOT NULL, size INTEGER, mtime INTEGER, fast_hash BLOB,
  make TEXT, model TEXT, lens TEXT, iso INTEGER, shutter REAL, aperture REAL, focal REAL,
  capture_time INTEGER, width INTEGER, height INTEGER, orientation INTEGER,
  rating INTEGER DEFAULT 0, flag TEXT, color_label TEXT, has_sidecar INTEGER DEFAULT 0,
  sidecar_mtime INTEGER, blur_score REAL, eyes_closed INTEGER,
  UNIQUE(folder_id, filename));
CREATE INDEX idx_images_time ON images(capture_time);
CREATE INDEX idx_images_rating ON images(rating);
CREATE TABLE thumbs (
  image_id INTEGER NOT NULL REFERENCES images(id) ON DELETE CASCADE,
  size_px INTEGER NOT NULL, fast_hash BLOB, sidecar_hash BLOB,   -- invalidation
  format TEXT, data BLOB NOT NULL, last_access INTEGER,
  PRIMARY KEY(image_id, size_px));
CREATE TABLE keywords (image_id INTEGER, keyword TEXT, PRIMARY KEY(image_id, keyword));
CREATE VIRTUAL TABLE images_fts USING fts5(filename, keywords, caption, content='');
CREATE TABLE ai_cache (key TEXT PRIMARY KEY, path TEXT, bytes INTEGER, last_access INTEGER);
CREATE TABLE kv (k TEXT PRIMARY KEY, v TEXT);
```
- Thumbnail 2 cỡ: 256 và 1024 (JPEG q85, hoặc WebP); dọn LRU khi cache > `cache.thumbs_max_gb` (mặc định 2 GB, §7). **Cache chỉ là cache**: xóa file DB không mất dữ liệu (sidecar là nguồn sự thật, RAW gốc là nguồn). Tạo lại bằng rescan.
- Dữ liệu người dùng (sao/cờ) lưu trong sidecar `meta`; DB chỉ phản chiếu để lọc nhanh (đồng bộ khi quét).

### 6.2 Kho cục bộ không phải cache (CHG-008, DEC-114)
Hai kho dưới đây **không phải cache**: không bị "Xóa cache", không bị dọn LRU, không tính vào giới hạn cache; **không** vào sidecar/preset/xuất/log/mạng.
- `%LOCALAPPDATA%\LiteRAW\queue\queue.json` — `JobQueue` bền (DEC-110, CHG-0065); chỉ lưu job `export.batch` chưa xong; schema `SPEC-U08/contracts/queue.schema.json` (dùng `schema_version` riêng, thêm `seq` mỗi mục để giữ `{seq}` sau crash); ghi nguyên tử; chỉ `imageId` + đường dẫn đích người dùng chọn + bản chụp tham số (sparse); **không** embedding/ảnh. Bản mới hơn ⇒ không chạy, hỏi người dùng; hỏng ⇒ đổi tên `.corrupt-<ts>`, hàng đợi rỗng, thông báo.
- `%LOCALAPPDATA%\LiteRAW\faces\faces.db` *(hoãn v1.x — không tạo ở v1, CHG-0065)* — SQLite, nội dung mã hóa DPAPI (phạm vi người dùng Windows): embedding, ảnh cắt, nhãn nhóm người, đồng ý theo thư mục (DEC-108). Chỉ tạo khi cờ `batch-face-group` bật; gỡ thư mục khỏi thư viện ⇒ xóa dữ liệu thư mục đó (`face_data_delete`).

## 7. Settings (schema v2 — CHG-009, DEC-111)
`%APPDATA%/LiteRAW/settings.json`. **SPEC-U09 sở hữu tệp**; mỗi khối có chủ (`x-owner` trong `SPEC-U09/contracts/settings.schema.json`; nguồn sự thật Rust `settings_types.rs` + `schemars`, DEC-012). Spec chủ đổi khối ⇒ sửa schema qua CHG; chỉ ghi qua `settings_set`.
```json
{"schema_version":2,"locale":"vi","theme":"dark","ui":{"canvas_bg":"dark"},
 "tooltip":{"mode":"on","delay_ms":400,"detail_level":"rich"},
 "gpu":{"adapter":"auto","backend":"dx12","pending_switch":null},
 "performance":{"preview_quality":"auto","threads":0,"max_sessions":3},
 "ai":{"provider":"auto","adapter":"follow_pipeline","force_fp32":true},
 "cache":{"thumbs_max_gb":2,"ai_max_mb":2048},
 "paths":{"export_default":"","cache_dir":null,"models_dir":null,"presets_dir":null,"logs_dir":null,"sidecar_fallback":false},
 "color":{"monitor_profile":"auto","default_output":"srgb"},
 "export":{"quality":92,"sharpen_for":"screen","embed_icc":true,"strip_gps":true},
 "privacy":{"telemetry":false,"crash_reports":false,"consent_version":null},
 "updates":{"channel":"stable","auto_check":true},
 "logging":{},"retouch":{"guardrail":"strict"},"context":{},
 "batch":{"copy_groups_last":[],"face_group_enabled":false,"queue_max_concurrent_exports":1},
 "shortcuts":{"preset":"literaw","overrides":{}}}
```
| Khối | `x-owner` | Ghi chú v2 |
|---|---|---|
| `locale` | F05 | |
| `theme`, `ui` | U01 | `ui.canvas_bg` (dark\|gray18\|light) do U09 thêm; `ui.*` khác theo `SPEC-U01/contracts/ui-state.schema.json` |
| `tooltip` | F05 | `enabled` → `mode: on\|shift\|off`; `delay_ms` mặc định 400 (DEC-010) |
| `gpu` | U09 | mới: `adapter`, `backend` (dx12\|vulkan\|warp), `pending_switch` |
| `performance` | P11 | `preview_quality`, `threads`, `max_sessions`; **bỏ** `gpu_adapter`, `ai_provider` |
| `ai` | M02 | `provider`, `adapter` (mặc định `follow_pipeline`, DEC-112), `force_fp32` |
| `cache` | U09 | mới: `thumbs_max_gb` 1–50 (2), `ai_max_mb` 512–20480 (2048) (DEC-114) |
| `paths` | U09 | `export_default`, `cache_dir`, `models_dir`, `presets_dir`, `logs_dir`, `sidecar_fallback`; **bỏ** `cache_max_gb` |
| `color` | P04 | **bỏ** `work_space` (không gian làm việc cố định linear Rec.2020, DEC-019) |
| `export`, `privacy`, `updates`, `logging`, `retouch`, `context`, `batch` | P12, D06, D03, F06, R06, L04, U08 | `batch`: `copy_groups_last`, `face_group_enabled`, `queue_max_concurrent_exports = 1` (CHG-008; ở v1 hai khóa `face_group_enabled` và `queue_max_concurrent_exports` không dùng — nhóm theo người hoãn v1.x và số job xuất đồng thời cố định = 1, CHG-0065) |
| `shortcuts` | U09 | `preset` (literaw\|lightroom), `overrides{actionId: keys[]}`; `[]` = gỡ phím (DEC-113) |

- Trường lỗi/ngoài khoảng → default **riêng trường** + log `warn` path (không giá trị chứa đường dẫn); tệp hỏng → `.corrupt-<ts>` + default; ghi nguyên tử (tạm + fsync + rename); áp ngay, không nút Lưu. License lưu riêng `license.lic` (07).
- Trường lạ: giữ nguyên khi ghi (forward-compat), trừ khối có `additionalProperties:false` của U09 — bỏ + log `warn`. `shortcuts.overrides` tham chiếu `actionId` đã xóa ⇒ bỏ khi nạp, báo một lần.
- `schema_version` > hiện tại (hạ cấp app) ⇒ dùng default, không ghi đè.
### 7.1 Migration v1 → v2 (REQ-U09-02)
Bỏ `color.work_space`; `tooltip.enabled` true/false → `tooltip.mode` on/off; `paths.cache_max_gb` → `cache.thumbs_max_gb`; `performance.gpu_adapter` → `gpu.adapter`; `performance.ai_provider` → `ai.provider`; `tooltip.delay_ms` 450 → 400 chỉ khi bằng đúng giá trị mặc định cũ. Giữ `settings.v1.bak`; ghi v2 một lần (atomic ⇒ kill giữa chừng để lại v1 hoặc v2 hoàn chỉnh); trả `LoadReport{migrated_from, reset_fields, corrupt_backup}`.

## 8. Locale files
```
locales/
  vi.json   # nguồn sự thật (đầy đủ)
  en.json
  _meta.json            # {"vi":{"name":"Tiếng Việt","dir":"ltr"},"en":{...}}
  zh-CN.json (sau)
guide/
  vi/…md   en/…md       # sổ hướng dẫn (markdown + front-matter)
  index.json            # cấu trúc mục lục + từ khóa tìm kiếm
```
- Key schema (b) (Q-F05): JSON lồng, `<module>.<tool>.<field>` với `field` ∈ {`label`, `tooltip_short`, `tooltip_long`, `guide_anchor`}; `module` ∈ {view, edit, retouch, effects, preset, context, library, batch, export, common}; lỗi `common.error.<code_snake>`, lịch sử `common.history.*`.
- ICU MessageFormat cho số nhiều/biến (`{count, plural, one {# ảnh} other {# ảnh}}`; tiếng Việt không số nhiều nhưng khung có sẵn).
- Tooltip schema (mỗi tool): `label` (≤ 28), `tooltip_short` (≤ 80), `tooltip_long` (≤ 600), `guide_anchor` (Q-F05).
- CI: script `tools/i18n-check` — mọi key có đủ ở tất cả locale; không key thừa; không chuỗi cứng trong UI (eslint rule); placeholder khớp giữa locale.
