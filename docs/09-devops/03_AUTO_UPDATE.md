# 03 — Auto-update
- **Mục đích**: Cơ chế cập nhật an toàn, kênh stable/beta, rollout, rollback.
- **Chủ sở hữu**: QA/Release Engineer. **Trạng thái**: Draft
- **Liên kết**: `01_CI_CD.md`, `04_INFRA_TERRAFORM.md`, `../10-release-ops/01_RELEASE_PROCESS.md`

## 1. Kiến trúc
`tauri-plugin-updater` kiểm tra endpoint → nhận JSON manifest → so sánh version → tải installer NSIS → **xác minh chữ ký minisign** bằng `pubkey` nhúng trong app → chạy installer (`passive`). Hai lớp tin cậy độc lập: Authenticode (SmartScreen) và minisign (updater).

Update là **tùy chọn, không chặn**: app hỏi, người dùng có thể "Để sau"; có thể tắt hẳn trong Cài đặt (offline-first). Không tự cài khi đang chỉnh/export.

## 2. Quản lý khóa minisign
```bash
pnpm tauri signer generate -w ~/.literaw/updater.key
```
| Mục | Quy định |
|---|---|
| Private key | Lưu trong GitHub Environment secret `production` + bản sao mã hoá (age/gpg) offline ở 2 nơi (két/USB) |
| Passphrase | Tách riêng, người giữ khác người giữ key |
| Public key | Nhúng `tauri.conf.json`; đổi khóa = cần release "cầu nối" ký bằng key cũ chứa pubkey mới |
| Mất key | Người dùng phải cài tay bản mới → rủi ro cao; vì vậy backup bắt buộc (BLK) |
| Xoay vòng | 12 tháng hoặc khi nghi lộ; quy trình ở `06_ENVIRONMENTS_SECRETS.md` |

## 3. Kênh (channel)
| Kênh | Đối tượng | Endpoint |
|---|---|---|
| `stable` | Mọi người dùng | `https://updates.literaw.vn/stable/windows-x86_64/{current_version}` |
| `beta` | Tester đăng ký (30–50 người closed beta, mở rộng sau) | `.../beta/...` |
Người dùng đổi kênh trong Cài đặt → Nâng cao. Beta → stable: cài bản stable mới hơn; hạ kênh không tự downgrade.

## 4. Manifest (`latest.json`)
Định dạng Tauri v2 static JSON; Worker mở rộng thêm điều khiển rollout.
```json
{
  "version": "1.2.0",
  "notes": "- Preset Hàn Quốc mới\n- Sửa lỗi X-Trans",
  "notes_en": "- New Korean preset pack\n- Fix X-Trans bug",
  "pub_date": "2026-05-12T03:00:00Z",
  "platforms": {
    "windows-x86_64": {
      "signature": "dW50cnVzdGVkIGNvbW1lbnQ6...",
      "url": "https://dl.literaw.vn/v1.2.0/LiteRAW-Studio_1.2.0_x64-setup.exe"
    }
  }
}
```
Trường mở rộng (Worker tự xử lý, không gửi cho client): `rollout_percent`, `min_supported_version`, `blocked_versions`.

## 5. Staged rollout
Worker quyết định theo `hash(install_id) % 100 < rollout_percent`. `install_id` là UUID ngẫu nhiên cục bộ (không liên kết danh tính), gửi qua header `X-Install-Bucket` (chỉ giá trị 0–99, không gửi UUID đầy đủ).
Lịch: 10% (24h) → 30% (24h) → 100% nếu crash-free-rate ≥ 99.5% (Sentry) và không có lỗi P0.
```ts
// worker/update.ts (rút gọn)
export default {
  async fetch(req: Request, env: Env) {
    const url = new URL(req.url);
    const [, channel, target, current] = url.pathname.split("/");
    const bucket = Number(req.headers.get("X-Install-Bucket") ?? 0);
    const m = JSON.parse(await env.RELEASES.get(`${channel}/manifest.json`) ?? "null");
    if (!m || m.blocked_versions?.includes(m.version)) return new Response(null, { status: 204 });
    if (semver.gte(current, m.version) || bucket >= m.rollout_percent) return new Response(null, { status: 204 });
    const { rollout_percent, blocked_versions, min_supported_version, ...clientManifest } = m;
    return Response.json(clientManifest, { headers: { "Cache-Control": "public, max-age=300" } });
  },
};
```
204 = không có bản cập nhật (đúng theo spec Tauri).

## 6. Rollback
- **Chặn nhanh**: đặt `rollout_percent=0` hoặc thêm vào `blocked_versions` → ngừng phát tán (hiệu lực ≤ 5 phút do cache).
- **Người đã cài bản lỗi**: phát hành hotfix với version **cao hơn** (không downgrade bằng updater); nếu cần, manifest chỉ vào build mới là bản code cũ + số version mới (ví dụ 1.2.1 = nội dung 1.1.x đã vá).
- **Dữ liệu**: migration sidecar luôn tương thích tiến-lùi 1 minor (đọc `schema_version` cao hơn thì mở read-only, cảnh báo) để rollback không phá edit.
- Giữ bản installer cũ trên R2 ít nhất 12 tháng cho cài tay.

## 7. Delta update
Tauri updater tải toàn bộ installer (~70 MB). Giai đoạn 1.0: **không delta** (đơn giản, an toàn). Giảm tác động: model AI tách riêng (không nằm trong installer), nén lzma, CDN R2 không tính phí egress. Hướng tương lai (ghi backlog): tách ONNX Runtime/lensfun thành "component pack" tải riêng; bsdiff/zstd `--patch-from` tự cài đặt — chỉ cân nhắc khi lượt cập nhật > vài nghìn/tháng.

## 8. Hành vi client
- Kiểm tra khi khởi động (sau 30 giây) và mỗi 24 giờ; có nút "Kiểm tra cập nhật".
- Hiển thị ghi chú phiên bản theo ngôn ngữ UI.
- Lỗi xác minh chữ ký → hủy, báo lỗi, ghi log, tự báo (nếu bật telemetry) sự kiện `update_failed{reason}`.
- Sau cập nhật: chạy migration cache; lần chạy đầu mở màn hình "Có gì mới".
- Bản portable: chỉ thông báo, không tự cài.

## 9. Kiểm thử cập nhật (TC)
- Nâng cấp từ N-1, N-2, và từ beta → stable.
- Chữ ký sai/manifest bị sửa → phải từ chối.
- Mất mạng giữa chừng → tải lại được.
- Per-user và per-machine đều cập nhật được (per-machine cần UAC).
