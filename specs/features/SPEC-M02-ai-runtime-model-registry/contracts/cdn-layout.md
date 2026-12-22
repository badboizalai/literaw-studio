# CDN, chữ ký, gói offline, health/blocklist — SPEC-M02

| Mục | Nội dung |
|---|---|
| Mục đích | Hợp đồng giữa app (`ModelDownloader`, `ModelRegistry`) và hạ tầng phát hành model (R2 `literaw-models`, Terraform 09-devops/04) |
| Trạng thái | Approved (CHG-0029). `{MODELS_HOST}` = `models.<var.domain>` lấy từ allowlist `config/<env>.toml` (DEC-029, DEC-141); test/tài liệu dùng `models.literaw.example` tới khi chốt tên (BLK-003) |

## 1. Layout URL (bất biến, chỉ thêm)
```
https://{MODELS_HOST}/v1/models.lock.json            # bản lock mới nhất (đã lọc ship:true)
https://{MODELS_HOST}/v1/models.lock.json.sig        # chữ ký ed25519
https://{MODELS_HOST}/v1/<model_id>/<version>/<file> # = files[].url_path; không bao giờ ghi đè
https://{MODELS_HOST}/v1/packs/<pack_name>.lrmodels  # gói offline (tùy chọn, cũng tải từ website)
```
- Header: `Cache-Control: public, max-age=31536000, immutable` cho file model; `max-age=3600` cho lock. `ETag` bắt buộc (dùng cho `If-Range`). `Accept-Ranges: bytes`.
- Không cookie, không query định danh; CDN log tối thiểu, cắt IP (07_SEC §6 tinh thần). App gửi `User-Agent: LiteRAW/<semver> (Windows)` — không ID máy.
- Allowlist host trong `literaw-app::net` + CSP không đổi (mạng chỉ từ Rust).

## 2. Chữ ký lock
- `models.lock.json.sig` = chữ ký ed25519 trên byte chính xác của `models.lock.json` (Q11: định dạng minisign hoặc 64 byte thô base64).
- App nhúng `MODELS_PUBKEYS = [current, backup]`. Xoay khóa: phát hành app có khóa mới làm `backup` trước ≥ 1 phiên bản.
- Kiểm: chữ ký hợp lệ với một khóa → `schema_version` hỗ trợ → `lock_seq` > hiện hành → `min_app_version` ≤ app → mỗi entry qua `license_gate(Release)`.
- Khóa riêng: GitHub environment `release` (reviewer bắt buộc), không trong repo (07_SEC §7).

## 3. Thư mục cục bộ
```
%LOCALAPPDATA%/LiteRAW/models/
  models.lock.json(.sig)          # bản cập nhật đã ký gần nhất (nếu có)
  state.json                      # {modelId: {version, state, files:{name:{verified_size, verified_mtime}}}}
  ai-health.json                  # cấu hình provider hỏng theo driver
  <model_id>/<version>/<file>     # file model; .part / .part.meta khi đang tải; .quarantine khi sai hash
%LOCALAPPDATA%/LiteRAW/cache/ai/  # AiResultCache (M03/M04 payload), LRU 2 GB
<install_dir>/resources/models/<model_id>/<version>/<file>   # bundled (read-only)
```
- Thứ tự tìm file: bundled → store. Model bundled không xóa được.
- ACL: thư mục per-user (installer per-user, NFR-028).

## 4. Gói offline `.lrmodels`
- Zip (store, không nén) gồm `manifest.json` `{format:1, models:[{id, version, files:[{name, sha256}]}]}` + file.
- App **không tin** manifest: mọi file phải khớp (id, version, name, sha256) với lock đang hiệu lực và qua gate. Tên file regex `^[A-Za-z0-9._-]{1,128}$` (chống zip-slip); tổng ≤ 1 GB; giải nén vào `models/.import-<uuid>/` rồi rename.

## 5. `ai-health.json`
```json
{ "version": 1,
  "entries": [ { "adapter": "<luidHash>", "vendor": "0x10DE", "device": "0x1F82", "driver": "31.0.15.5222",
                 "model": "mediapipe-face-landmarker@1.0.0", "precision": "fp16",
                 "status": "bad", "reason": "canary_mismatch", "at": "2027-01-10T08:00:00Z" } ] }
```
- Mục bị bỏ qua khi `driver` đổi. Nút "Thử lại GPU" (`ai_reset_health`) xóa file.

## 6. Blocklist
- Nằm trong lock (`blocklist[]`, delta schema), cập nhật cùng lock đã ký. Khớp theo vendor + device (tùy chọn) + khoảng driver + precision + model (tùy chọn).
- Nguồn dữ liệu ban đầu: SPEC-F03 SQ6, beta (Phase 6) qua crash report opt-in (chỉ GPU/driver, không ảnh).
