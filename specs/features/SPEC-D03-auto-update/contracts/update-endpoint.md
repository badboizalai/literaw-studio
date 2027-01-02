# Hợp đồng endpoint cập nhật (SPEC-D03; DEC-127, DEC-128, DEC-141)

## 1. Yêu cầu từ client
```
GET https://updates.<domain>/v1/{channel}/windows-x86_64/{current_version}
User-Agent: LiteRAW/<current_version>
X-Install-Bucket: <0..99>
Accept: application/json
```
| Phần | Quy tắc |
|---|---|
| `<domain>` | Theo DEC-141 (SPEC-D05, đọc từ `config/<env>.toml`); dev/placeholder dùng `literaw.example`; `LITERAW_ENV=test` dùng loopback `http://127.0.0.1:<port>` (`config/test.toml`, bị chặn trên tag phát hành) |
| `{channel}` | `stable` \| `beta` — app chèn lúc chạy theo `updates.channel` |
| `{current_version}` | SemVer của binary đang chạy |
| `X-Install-Bucket` | `u16_le(blake3("literaw-bucket-v1" ‖ install_uuid)[0..2]) mod 100`; `install_uuid` chỉ lưu cục bộ trong `AppPaths::data_local/updates/state.json`, không gửi đi và không phơi qua `settings_get` |
| Header khác | **Không**: không cookie, không `Accept-Language`, không license/machine id |
| Timeout | kết nối 10 s, đọc manifest 30 s; không tự theo HTTP redirect sang host khác |

## 2. Phản hồi Worker
| Mã | Khi nào | Body | Cache |
|---|---|---|---|
| 200 | Có bản mới hơn, không bị chặn, `bucket < rollout_percent` | `latest.json` (`#/$defs/client`) | `public, max-age=60` |
| 204 | Không có bản mới / bị chặn / ngoài rollout / `current_version` không hợp lệ | rỗng | `public, max-age=60` |
| 404 | Đường dẫn sai, kênh lạ, method khác GET | rỗng | `no-store` |
| 5xx | Lỗi Worker/KV | rỗng | `no-store` — client coi như offline (REQ-D03-11) |
Header `Vary: X-Install-Bucket` để cache CDN không trộn bucket.

## 3. Quy tắc quyết định (Worker)
1. Đọc bản ghi kênh từ KV `literaw-config-<env>` khoá `update/<channel>` (schema `#/$defs/server`).
2. Bucket thiếu/sai định dạng → 99.
3. 204 nếu: không có bản ghi · `version ∈ blocked_versions` · `!(version > current)` (SemVer, tiền phát hành < bản chính thức) · `bucket ≥ rollout_percent`.
4. 200: trả bản ghi đã loại `channel`, `rollout_percent`, `blocked_versions`, `min_supported_version`, `audit`.
5. Không ghi log theo yêu cầu; chỉ cộng bộ đếm `(channel, version_offered|none, status)`.

## 4. Tải installer
- `url` chỉ thuộc `https://dl.<domain>/v<version>/…` (hoặc `http://127.0.0.1:<port>/...` khi `LITERAW_ENV=test`; client kiểm origin và tắt redirect); object bất biến, `Cache-Control: public, max-age=31536000, immutable` (REQ-D05-05); hỗ trợ `Range`.

## 5. Phía client — kiểm tra sau khi nhận
| Kiểm tra | Trạng thái (`UpdateFailure`) / Mã IPC (SPEC-F04) |
|---|---|
| JSON hợp lệ schema client | `Manifest{Schema}` → `E_UPDATE_SIGNATURE{reason:"manifest_schema"}` |
| URL thuộc `dl.<domain>` (hoặc loopback test) | `Manifest{ForeignUrl}` → `E_UPDATE_SIGNATURE{reason:"manifest_foreign_url"}` |
| `version` > hiện tại; không skip/`rolled_back_from`; major ≤ `max_major` (nếu licensed) | im lặng (`up_to_date`) / `needs_license_upgrade` |
| key id của `signature` ∈ {current, next} | `Signature{UnknownKey}` → `E_UPDATE_SIGNATURE{reason:"unknown_key"}` |
| minisign trên byte tải | `Signature{Minisign}` → `E_UPDATE_SIGNATURE{reason:"minisign"}` |
| Authenticode `Valid` + subject allowlist | `Signature{Authenticode}` → `E_UPDATE_SIGNATURE{reason:"authenticode"}` |
| Kích thước ≤ `size` và ≤ 2 × installer hiện hành | `Manifest{Size}` → `E_UPDATE_SIGNATURE{reason:"manifest_size"}` |
