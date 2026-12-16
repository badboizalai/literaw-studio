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
  "$schema": "https://literaw.app/schema/sidecar/1.json",
  "schema_version": 1,
  "app": {"name": "LiteRAW Studio", "version": "1.0.0"},
  "source": {
    "filename": "IMG_0001.RAF", "size": 52428800,
    "fast_hash": "b3:9f2c…",
    "camera": {"make": "FUJIFILM", "model": "X-T5"},
    "orientation": 1
  },
  "meta": {"rating": 4, "flag": "pick", "color_label": "green", "keywords": ["cuoi","studio"], "caption": ""},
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
    {"id": "m1", "name": "Da mặt", "type": "ai", "ai": {"task": "face_parsing", "classes": ["skin"], "model": "mediapipe-selfie-multiclass@1.0.0", "face_index": 0},
     "refine": {"feather": 6, "expand": 0, "delta_rle": null}, "invert": false, "opacity": 100,
     "adjust": {"exposure": 0.1, "texture": -12}},
    {"id": "m2", "type": "linear", "geom": {"x0":0.5,"y0":0.0,"x1":0.5,"y1":0.4,"feather":0.5}, "adjust": {"exposure": -0.4}},
    {"id": "m3", "type": "brush", "strokes": [{"r": 0.03, "feather": 0.5, "flow": 1.0, "pts": [[0.31,0.4],[0.32,0.41]]}], "adjust": {"shadows": 20}}
  ],
  "retouch": {
    "layers": [
      {"id": "r1", "type": "skin_smooth", "algo": "natural", "params": {"smooth": 0.45, "tex_keep": 0.65, "dnb": 0.3}, "mask": {"ref": "m1"}, "opacity": 100, "enabled": true},
      {"id": "r2", "type": "heal", "spots": [{"x":0.41,"y":0.33,"r":0.006,"src":{"x":0.43,"y":0.34}}]},
      {"id": "r3", "type": "liquify", "face_index": 0, "sliders": {"face_slim": 20, "eye_enlarge": 10}, "manual_field": null}
    ]
  },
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
### 1.3 Versioning & migration
- `schema_version` số nguyên; loader hỗ trợ đọc ≤ N, ghi luôn N hiện tại.
- Migration là chuỗi hàm thuần `migrate_vN_to_vN+1(Value) -> Value` trong `literaw-io::migrate`, có test snapshot (`insta`) với fixture mỗi version (`testdata/sidecars/v1/*.json`).
- Mở file có `schema_version` > hỗ trợ: chế độ **chỉ đọc + cảnh báo** (không ghi đè) — "Hãy cập nhật ứng dụng".
- Thay đổi tương thích (thêm trường tùy chọn) không tăng version; thay đổi phá vỡ (đổi nghĩa/đơn vị) tăng version + migration.

## 2. Edit history & snapshots
```json
{"history": {"head": 3, "entries": [
  {"i": 1, "t": "2026-03-01T10:00:02Z", "label_key": "history.wb.set", "patch": [{"op":"replace","path":"/params/wb/temp_k","value":5600,"old":5200}]},
  {"i": 2, "t": "…", "label_key": "history.tone.shadows", "patch": [{"op":"replace","path":"/params/tone/shadows","value":25,"old":0}]},
  {"i": 3, "t": "…", "label_key": "history.preset.apply", "meta": {"preset_id": "vn_cream_film"}, "patch": ["…"]}
]}}
```
- Dạng **JSON-Patch (RFC 6902) có `old`** (để undo không cần giữ state cũ). Gộp thay đổi liên tiếp cùng `path` trong 800 ms (coalesce — kéo slider chỉ thành 1 entry).
- Giới hạn: giữ **200 entry** gần nhất; cũ hơn gộp thành 1 "baseline" snapshot ẩn.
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
| `HealInfo` (spot) | | `retouch.heal` | v1 |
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
- Thumbnail 2 cỡ: 256 và 1024 (JPEG q85, hoặc WebP); dọn LRU khi cache > 2 GB (cấu hình). **Cache chỉ là cache**: xóa file DB không mất dữ liệu (sidecar là nguồn sự thật, RAW gốc là nguồn). Tạo lại bằng rescan.
- Dữ liệu người dùng (sao/cờ) lưu trong sidecar `meta`; DB chỉ phản chiếu để lọc nhanh (đồng bộ khi quét).

## 7. Settings
`%APPDATA%/LiteRAW/settings.json`:
```json
{"schema_version":1,"locale":"vi","theme":"auto","ui_level":"basic",
 "tooltip":{"enabled":true,"delay_ms":450,"detail_level":"rich"},
 "paths":{"export_default":"","models_dir":null,"cache_dir":null,"cache_max_gb":2},
 "performance":{"gpu_adapter":"auto","ai_provider":"auto","max_sessions":3,"preview_quality":"auto"},
 "color":{"work_space":"prophoto","monitor_profile":"auto","default_output":"srgb"},
 "export":{"quality":92,"sharpen_for":"screen","embed_icc":true,"strip_gps":true},
 "privacy":{"telemetry":false,"crash_reports":false,"consent_version":null},
 "updates":{"channel":"stable","auto_check":true},
 "retouch":{"guardrail":"strict"},
 "shortcuts":{"…":"…"}}
```
Giá trị lỗi/không hợp lệ → dùng default + log; ghi atomic. License lưu riêng `license.lic` (07).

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
- Key phân cấp, namespace ổn định: `tool.<id>.name`, `tool.<id>.tooltip.short`, `tool.<id>.tooltip.detail`, `tool.<id>.tooltip.tip`, `tool.<id>.tooltip.shortcut_note`, `param.<path>.label`, `error.<code>`, `history.*`, `ui.*`, `guide.*`, `preset.<id>.name`.
- ICU MessageFormat cho số nhiều/biến (`{count, plural, one {# ảnh} other {# ảnh}}`; tiếng Việt không số nhiều nhưng khung có sẵn).
- Tooltip schema (mỗi tool): `name`, `short` (≤ 80 ký tự), `detail` (≤ 400), `tip`, `range`, `shortcut`, `learn_more` (guide anchor), `when_to_use` (ngữ cảnh: chân dung/cưới/phong cảnh).
- CI: script `tools/i18n-check` — mọi key có đủ ở tất cả locale; không key thừa; không chuỗi cứng trong UI (eslint rule); placeholder khớp giữa locale.
