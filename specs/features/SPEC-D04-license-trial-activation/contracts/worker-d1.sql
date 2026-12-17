-- SPEC-D04 contract: schema D1 cho Worker license (thay bản phác ở 09-devops/04_INFRA_TERRAFORM §5).
-- Không lưu email, tên, IP, User-Agent (REQ-D04-20, DEC-136).
CREATE TABLE IF NOT EXISTS licenses (
  lid         TEXT PRIMARY KEY,                 -- ULID từ payload đã xác minh chữ ký
  edition     TEXT NOT NULL,
  seats       INTEGER NOT NULL CHECK (seats BETWEEN 1 AND 50),
  status      TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','revoked')),
  created_at  INTEGER NOT NULL                  -- unix s, tạo lười ở lần activate đầu
);
CREATE TABLE IF NOT EXISTS activations (
  lid           TEXT NOT NULL REFERENCES licenses(lid),
  machine_hash  TEXT NOT NULL CHECK (length(machine_hash) = 26),
  activated_at  INTEGER NOT NULL,
  last_seen     INTEGER,
  channel       TEXT NOT NULL DEFAULT 'online' CHECK (channel IN ('online','offline_support')),
  PRIMARY KEY (lid, machine_hash)
);
CREATE TABLE IF NOT EXISTS resets (            -- hỗ trợ đổi máy thủ công (03_LIC §3: ≤ 3 lần/năm)
  lid       TEXT NOT NULL REFERENCES licenses(lid),
  at        INTEGER NOT NULL,
  reason    TEXT NOT NULL CHECK (reason IN ('os_reinstall','hardware','other'))
);
CREATE INDEX IF NOT EXISTS idx_act_lid ON activations(lid);
