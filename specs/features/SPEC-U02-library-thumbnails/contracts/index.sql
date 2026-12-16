-- SPEC-U02 — index.db schema v1 (%LOCALAPPDATA%/LiteRAW/cache/index.db)
-- Tinh chỉnh từ docs/04-architecture/06_DATA_MODEL_FORMATS.md §6. CACHE ONLY: xóa tệp này không mất dữ liệu người dùng
-- (sidecar .literaw.json là nguồn sự thật — ADR-007). Đường dẫn tuyệt đối chỉ ở đây, không bao giờ ra log/event (REQ-U02-26).
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;
PRAGMA user_version = 1;

CREATE TABLE folders (
  id            TEXT PRIMARY KEY,            -- "f" + 32 hex blake3(path chuẩn hóa)
  path          TEXT NOT NULL UNIQUE,        -- đường dẫn tuyệt đối (chuẩn hóa, không tiền tố \\?\)
  last_scan     INTEGER,                     -- unix ms
  image_count   INTEGER NOT NULL DEFAULT 0,
  recursive     INTEGER NOT NULL DEFAULT 0,
  last_opened   INTEGER                      -- cho "Gần đây"
);

CREATE TABLE images (
  id                TEXT PRIMARY KEY,        -- imageId = "i" + 32 hex blake3(path chuẩn hóa) (REQ-U02-03)
  folder_id         TEXT NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
  filename          TEXT NOT NULL,           -- tên gốc (byte nguyên vẹn, có thể NFD)
  filename_nfc      TEXT NOT NULL,           -- dùng sắp xếp/so sánh
  ext               TEXT NOT NULL,           -- chữ thường, không dấu chấm
  kind              TEXT NOT NULL CHECK (kind IN ('raw','jpeg','tiff','png')),
  src_size          INTEGER NOT NULL,
  src_mtime         INTEGER NOT NULL,        -- unix ms
  fast_hash         BLOB,                    -- P01 REQ-P01-16 (tính nền)
  make TEXT, model TEXT, lens TEXT,
  iso INTEGER, shutter REAL, aperture REAL, focal REAL,
  capture_time      INTEGER,                 -- unix ms (UTC); NULL → dùng src_mtime
  capture_time_estimated INTEGER NOT NULL DEFAULT 1,
  width INTEGER, height INTEGER, orientation INTEGER,
  rating            INTEGER NOT NULL DEFAULT 0 CHECK (rating BETWEEN 0 AND 5),
  flag              TEXT CHECK (flag IN ('pick','reject')),            -- NULL = không cờ
  color_label       TEXT CHECK (color_label IN ('red','yellow','green','blue','purple')),
  meta_source       TEXT NOT NULL DEFAULT 'none' CHECK (meta_source IN ('none','literaw','xmp')),
  has_sidecar       INTEGER NOT NULL DEFAULT 0,
  sidecar_mtime     INTEGER,
  sidecar_hash      BLOB,                    -- blake3 bytes sidecar (vô hiệu thumbnail đã chỉnh)
  edited            INTEGER NOT NULL DEFAULT 0,   -- sidecar có tham số khác mặc định
  error_code        TEXT,                    -- ErrorCode F04 nếu thumbnail/metadata lỗi (vd. E_DECODE_CORRUPT)
  crash_marked      INTEGER NOT NULL DEFAULT 0,   -- REQ-U02-21: không thử lại trong phiên (reset khi khởi động)
  UNIQUE(folder_id, filename)
);
CREATE INDEX idx_images_folder_name   ON images(folder_id, filename_nfc);
CREATE INDEX idx_images_folder_time   ON images(folder_id, capture_time);
CREATE INDEX idx_images_folder_rating ON images(folder_id, rating);
CREATE INDEX idx_images_folder_flag   ON images(folder_id, flag);
CREATE INDEX idx_images_folder_label  ON images(folder_id, color_label);
CREATE INDEX idx_images_folder_iso    ON images(folder_id, iso);

CREATE TABLE thumbs (
  image_id      TEXT NOT NULL REFERENCES images(id) ON DELETE CASCADE,
  size_px       INTEGER NOT NULL CHECK (size_px IN (256, 1024)),
  src_size      INTEGER NOT NULL,            -- khóa hợp lệ (REQ-U02-07)
  src_mtime     INTEGER NOT NULL,
  sidecar_hash  BLOB,                        -- NULL = thumbnail ảnh nhúng; có giá trị = bản render đã chỉnh
  source        TEXT NOT NULL CHECK (source IN ('embedded','halfsize','edited')),
  format        TEXT NOT NULL DEFAULT 'jpeg',
  width INTEGER NOT NULL, height INTEGER NOT NULL,
  bytes         INTEGER NOT NULL,
  data          BLOB NOT NULL,
  last_access   INTEGER NOT NULL,            -- LRU (REQ-U02-09)
  PRIMARY KEY (image_id, size_px)
);
CREATE INDEX idx_thumbs_lru ON thumbs(last_access);

CREATE TABLE kv (k TEXT PRIMARY KEY, v TEXT);   -- vd. 'cache_bytes' (đếm tăng dần), 'last_vacuum'

-- Truy vấn lọc mẫu (tham số hóa; REQ-U02-15):
-- SELECT id, filename, rating, flag, color_label, edited, kind, capture_time
--   FROM images
--  WHERE folder_id = :folder
--    AND rating >= :min_rating
--    AND (:flag IS NULL OR flag IS :flag)
--    AND (:labels_json IS NULL OR color_label IN (SELECT value FROM json_each(:labels_json)))
--    AND (:edited IS NULL OR edited = :edited)
--    AND (:kinds_json IS NULL OR kind IN (SELECT value FROM json_each(:kinds_json)))
--    AND (:iso_min IS NULL OR iso >= :iso_min) AND (:iso_max IS NULL OR iso <= :iso_max)
--    AND (:camera IS NULL OR (make || ' ' || model) = :camera)
--  ORDER BY COALESCE(capture_time, src_mtime) ASC, filename_nfc ASC
--  LIMIT :limit OFFSET :offset;
