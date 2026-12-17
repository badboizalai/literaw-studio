# Hợp đồng endpoint cập nhật (SPEC-D03; DEC-127, DEC-128)

## 1. Yêu cầu từ client
```
GET https://updates.<domain>/v1/{channel}/windows-x86_64/{current_version}
User-Agent: LiteRAW/<current_version>
X-Install-Bucket: <0..99>
Accept: application/json
```
| Phần | Quy tắc |
|---|---|
| `<domain>` | Theo DEC-141 (SPEC-D05); dev/test dùng placeholder `literaw.example` hoặc `127.0.0.1:<port>` (`config/test.toml`) |
| `{channel}` | `stable` \| `beta` — app chèn lúc chạy theo `updates.channel` |
| `{current_version}` | SemVer của binary đang chạy |
| `X-Install-Bucket` | `u16_le(blake3("literaw-bucket-v1" ‖ install_uuid)[0..2]) mod 100`; `install_uuid` không bao giờ rời máy |
| Header khác | **Không**: không cookie, không `Accept-Language`, không license/machine id |
| Timeout | kết nối 10 s, đọc manifest 30 s |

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
- `url` chỉ thuộc `https://dl.<domain>/v<version>/…` (client kiểm host); object bất biến, `Cache-Control: public, max-age=31536000, immutable` (REQ-D05-05); hỗ trợ `Range`.

## 5. Phía client — kiểm tra sau khi nhận
| Kiểm tra | Lỗi |
|---|---|
| JSON hợp lệ schema client | `E_UPDATE_MANIFEST` |
| `version` > hiện tại; không skip/rolled_back_from; major ≤ `max_major` (nếu licensed) | im lặng / `needs_license_upgrade` |
| key id của `signature` ∈ {current, next} | `E_UPDATE_SIGNATURE{unknown_key}` |
| minisign trên byte tải | `E_UPDATE_SIGNATURE{minisign}` |
| Authenticode `Valid` + subject allowlist | `E_UPDATE_SIGNATURE{authenticode}` |
| Kích thước ≤ `size` và ≤ 2 × installer hiện hành | `E_UPDATE_MANIFEST{size}` |
