---
id: PLAN-D03
spec: SPEC-D03
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-D03

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1.2 Dịch vụ mạng tùy chọn | Đạt | `updates.auto_check` tắt được; `privacy.air_gapped` chặn hẳn trong `net::update`; thủ công gửi đúng 1 yêu cầu |
| 1.4 Không gửi định danh | Đạt | Chỉ bucket 0–99 (DEC-128); `install_uuid` ở `updates/state.json` không qua IPC/log; Worker không log IP/bucket |
| 2.3 Không mất dữ liệu | Đạt | Flush `SidecarWriter` trước cài; hoãn khi có job; rollback giữ sidecar (cảnh báo read-only) |
| 3.4 UI không treo | Đạt | Kiểm tra/tải ở tokio task; job `JobKind::Download` có huỷ + tiến trình |
| 5.1 i18n | Đạt | Key `common.update.*`, `common.settings.section.updates`, `common.settings.update_*`; ghi chú phát hành vi/en |
| 12.3 Chỉ cài installer đã ký | Đạt (mạnh hơn) | minisign + Authenticode, cả hai bắt buộc |
| 10 Test-first | Đạt | Mock server + kịch bản viết trước module client |

## 2. Thiết kế
### 2.1 Vị trí mã
```
crates/literaw-app/src/net/
  update.rs       # Cổng mạng duy nhất cho updater: allowlist host, Air-gapped, timeout, Range, no-redirect
crates/literaw-app/src/update/
  mod.rs          # UpdateService: lịch, trạng thái, tích hợp SettingsStore & LicenseMajorLimit
  state.rs        # UpdateLocalState ở AppPaths::data_local/updates/state.json (install_uuid, last_run_version, rolled_back_from, whats_new_notes)
  check.rs        # dựng request (URL, bucket), phân tích manifest, quyết định (semver/kênh/skip/max_major)
  keys.rs         # pubkey nhúng (include_str! packaging/updater-pubkeys/*.pub), chọn theo key id
  download.rs     # job tải (JobKind::Download), Range/retry, ghi pending/, giới hạn kích thước
  verify.rs       # minisign (qua plugin + minisign-verify), Authenticode (WinVerifyTrust + subject allowlist)
  install.rs      # tiền cài (flush SidecarWriter, dừng --thumb-decoder & --crash-monitor, lưu rollback), gọi plugin install /P /UPDATE
  rollback.rs     # kho previous/, xác minh lại sha256 + Authenticode, chạy /P /UPDATE /ROLLBACK
  whats_new.rs    # so last_run_version, gọi VersionChangeHook, đọc notes đã lưu
crates/literaw-app/src/commands/
  update.rs       # 8 lệnh IPC update_* (ipc_guard, ErrorCode F04) + đăng ký ipc/mod.rs, build.rs, capabilities/main.json
workers/update/   # Cloudflare Worker TS (Vitest + Miniflare); deploy bởi SPEC-D05
  src/index.ts  src/manifest.ts  src/rollout.ts  test/*.test.ts
tools/update-mock/  # Rust bin (dev/test, dùng tokio + hyper có sẵn): kịch bản theo contracts/mock-server-scenarios.md
scripts/gen-latest-json.mjs  scripts/promote-manifest.mjs
packaging/updater-pubkeys/{current.pub,next.pub}
ui/src/lib/settings/sections/Updates.svelte  # đăng ký SettingsRegistry (order: 90), nạp lười
ui/src/lib/update/*  # banner không modal, dialog Có gì mới & rollback (nạp lười bằng import())
```

### 2.2 Máy trạng thái client
```mermaid
stateDiagram-v2
  [*] --> Idle
  Idle --> Checking: timer 30s/24h | manual
  Checking --> Idle: 204 / lỗi mạng (ghi log)
  Checking --> Available: 200 + manifest hợp lệ + version mới
  Checking --> Blocked: max_major / skipped / rolled_back_from
  Available --> Downloading: người dùng "Cập nhật"
  Downloading --> Verifying: tải xong
  Downloading --> Available: lỗi sau 3 lần (thử lại được) / huỷ
  Verifying --> Ready: minisign ✔ + Authenticode ✔
  Verifying --> Failed: chữ ký/manifest sai → xoá tệp, chặn version tới lần khởi động sau
  Ready --> Deferred: có job export/batch/model hoặc chưa ghi sidecar
  Deferred --> Ready: job kết thúc
  Ready --> Installing: "Cài ngay" | "Cài khi thoát" (khi thoát)
  Installing --> [*]: app thoát, installer /P /UPDATE, khởi động lại
```
- Mọi bước chạy trên tokio task; trạng thái phát qua `app://update-state` (≤ 16 KB, kiểm bởi `event_size.rs`); tải dùng khung job F04 (`JobKind::Download` / `"download"`, `jobId` gắn trong `UpdateState::Downloading`).
- `privacy.air_gapped` và `updates.auto_check = false` kiểm ở **lớp `net::update`** (lắng nghe `SettingsStore::subscribe`, không chỉ ở UI) để bảo đảm 0 kết nối.
- Giới hạn `max_major` tách khỏi SPEC-D04 bằng trait `LicenseMajorLimit` (mặc định trả `None` cho tới khi D04 nối vào `main.rs`; test tiêm giá trị giả `Some(1)`).
- Lỗi trả về ở ranh giới IPC ánh xạ về tập `ErrorCode` đóng của SPEC-F04 (`E_UPDATE_SIGNATURE`, `E_NETWORK_OFF`, `E_PERMISSION`, `E_INVALID_STATE`, `E_CANCELLED`, `E_UNKNOWN`) kèm `params.reason`; chi tiết cấu trúc nằm trong `UpdateFailure` của `UpdateState::Failed`.

### 2.3 Xác minh hai lớp và xoay khoá
1. Manifest `signature` = base64 của tệp `.sig` minisign. `keys.rs` đọc dòng chữ ký → lấy **key id** (8 byte) → chọn pubkey khớp trong `{current, next}`; không khớp ⇒ `UpdateFailure::Signature{layer: UnknownKey}` / `E_UPDATE_SIGNATURE{reason:"unknown_key"}` (không tải).
2. Dựng `tauri_plugin_updater::UpdaterBuilder` với pubkey đã chọn, endpoint theo kênh, header `X-Install-Bucket`, timeout; `Update::download` (plugin kiểm minisign trên byte tải về).
3. Ghi byte ra `AppPaths::data_local/updates/pending/<version>-setup.exe`, gọi `WinVerifyTrust` (`WTD_REVOKE_NONE`, không UI, qua `windows` feature `Win32_Security_WinTrust`) + so subject với allowlist biên dịch từ `packaging/signing-policy.json` (SPEC-D02); fail ⇒ xoá tệp.
4. `Update::install(bytes)` với `installMode: passive` + tham số `/UPDATE` (bytes giữ trong bộ nhớ = đúng bytes đã kiểm).
- Xoay khoá (06 §4): bản cầu nối nhúng `next.pub`; khi ≥ 80 % người dùng lên bản cầu nối → CI ký bằng khoá mới; bản sau đó đổi `current ← next`.

### 2.4 Worker `update`
```ts
// workers/update/src/index.ts (rút gọn — hợp đồng ở contracts/update-endpoint.md)
export default {
  async fetch(req: Request, env: Env): Promise<Response> {
    const m = /^\/v1\/(stable|beta)\/windows-x86_64\/([^/]+)$/.exec(new URL(req.url).pathname);
    if (!m || req.method !== "GET") return new Response(null, { status: 404 });
    const [, channel, current] = m;
    const bucket = parseBucket(req.headers.get("X-Install-Bucket")); // thiếu/sai → 99
    const rec = await loadChannel(env, channel);                     // KV literaw-config-<env> → schema server
    if (!rec || !semverValid(current) || rec.blocked_versions.includes(rec.version)
        || !semverGt(rec.version, current) || bucket >= rec.rollout_percent) return noUpdate();
    countMetric(env, channel, rec.version, 200);                       // tổng hợp, không IP/bucket
    return Response.json(toClient(rec), {
      headers: { "Cache-Control": "public, max-age=60", "Vary": "X-Install-Bucket" },
    });
  },
};
```
- Không đọc/ghi `CF-Connecting-IP`; tắt Workers Logs mặc định cho route (D05 cấu hình), chỉ Analytics Engine đếm tổng.

### 2.5 Release & rollout
```mermaid
flowchart LR
  B["build (D01) + Authenticode (D02)"] --> S["tauri signer sign → .sig (sau Authenticode, trước SHA256SUMS)"]
  S --> L["gen-latest-json.mjs (notes vi/en từ CHANGELOG)"]
  L --> V["verify-signatures (D02: Authenticode + minisign)"]
  V --> U["upload R2 v<ver>/ (artefact installer-build — D05)"]
  U --> P["promote-manifest.mjs: stable 10% · beta 100%"]
  P -.thủ công.-> Q["update-promote: 30% → 100% | 0% | blocked_versions"]
```
- Bước `.sig` và `latest.json` chạy trong job `build` (windows-2022) ngay sau ký Authenticode và trước `write-checksums.ps1` (SPEC-D01); `verify-signatures` kiểm lại thứ tự (REQ-D02-09); job `publish` (`needs: [build, verify-signatures]`, tải artefact `installer-build`) chỉ chạy khi cả hai xanh và giữ nguyên job `models` hiện hữu trong `release.yml`.
- Tiêu chí nâng 10 → 30 → 100 %: 24 h mỗi nấc, crash-free (người opt-in) ≥ 99,5 %, 0 bug P0 (03_AUTO_UPDATE §5) — quyết định thủ công, ghi audit.

### 2.6 Rollback cục bộ (DEC-129, Q-19)
- Kho `AppPaths::data_local/updates/previous/`: tối đa 1 installer `{version}-setup.exe` + `meta.json {version, sha256, authenticode_subject, saved_at}`.
- Nạp kho trong v1.0: khi cập nhật N → N+1 qua updater, nếu `updates/pending/` còn installer đã xác minh của phiên bản N thì chuyển nguyên tử sang `updates/previous/` và xoá bản cũ hơn (giữ tối đa 1 tệp ~80 MB). Tự động tải nền installer N sau khi cài tay từ web được hoãn sang v1.x; khi kho trống, mục rollback trong Settings bị vô hiệu kèm giải thích (`common.update.rollback_unavailable`).
- Thực thi: xác minh lại sha256 + Authenticode → cảnh báo sidecar (`common.update.rollback_warning_sidecar`) → ghi `rolled_back_from = N+1` vào `updates/state.json` → gọi `BeforeInstallHook` → chạy installer `/P /UPDATE /ROLLBACK` (D01 kiểm `PreviousVersion`).

### 2.7 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| `tauri-plugin-updater` 2.x + Worker (chọn — 03_AUTO_UPDATE) | Chuẩn Tauri, minisign sẵn, passive NSIS |
| Kiểm tra từ webview (`@tauri-apps/plugin-updater` JS) | Loại: mạng chỉ từ Rust (07_SEC §2), CSP chặt, không cấp `updater:default` cho webview |
| Gửi install_id để rollout chính xác | Loại: trái NFR-048; bucket 0–99 đủ (DEC-128) |
| Lưu `install_uuid` trong `settings.json` | Loại: `settings_get` trả toàn bộ `Settings` sang webview và `settings_reset` có thể xoá; tách ra `updates/state.json` cục bộ |
| Delta update | Hoãn sau v1 (DEC-130) |
| Tự động tải nền installer cũ sau cài web | Hoãn v1.x: tránh tải ngầm 80 MB ngoài ý muốn sau cài thủ công; kho rollback nạp từ lần cập nhật qua updater |
| Hạ cấp qua updater (server trả bản cũ) | Loại: mở đường tấn công downgrade; rollback chỉ cục bộ, từ bản đã ký (DEC-129) |
| Chỉ minisign | Thêm Authenticode phòng khi khoá minisign lộ (attacker cần cả 2 khoá) |

## 3. Contracts
- `contracts/update-manifest.schema.json`, `contracts/update_types.rs`, `contracts/update-endpoint.md`, `contracts/mock-server-scenarios.md`, `contracts/ci/updater-steps.yml`.
- IPC/event/settings: spec §7 (đăng ký theo SPEC-F04 `tauri-specta`, không dùng `u64`, không thêm `ErrorCode`/`JobKind` mới ngoài F04).

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit (Rust) | SemVer + kênh + skip + `rolled_back_from` + `max_major` | TC-UNIT-UPD-001 |
| Unit (Rust) | minisign: chữ ký sai/đúng; chọn pubkey theo key id; key lạ | TC-UNIT-UPD-002, TC-UNIT-UPD-006 |
| Unit (Rust) | Lịch 30 s/24 h với clock giả; chi phí main thread | TC-UNIT-UPD-004 |
| Unit (Rust) | Bucket: công thức, phân bố χ²; request không chứa định danh; `settings_get` không chứa `install_uuid` | TC-UNIT-UPD-005 |
| Unit (TS, Vitest + Miniflare) | Worker: rollout, blocked, 204/200, strip trường nội bộ, cache header `max-age=60` + `Vary`, bucket thiếu, không log IP | TC-UNIT-UPD-007, TC-UNIT-UPD-008 |
| Integration (Rust + `tools/update-mock`) | Kịch bản mock: 001–007, 011–013, 015 | TC-INT-UPD-001…007, TC-INT-UPD-011, TC-INT-UPD-012, TC-INT-UPD-013, TC-INT-UPD-015 |
| Integration (CI release dry-run) | `.sig` sau Authenticode, `latest.json` schema, upload/promote vào R2 staging | TC-INT-UPD-014 |
| E2E (windows-latest, cài thật) | 0.0.1-test → 0.0.2-test; installer lỗi; rollback offline | TC-E2E-UPD-001, TC-E2E-UPD-002, TC-E2E-UPD-003 |
Build test: `LITERAW_ENV=test` nhúng `config/test.toml` (endpoint `http://127.0.0.1:<port>`, host allowlist `127.0.0.1`), pubkey test sinh trong job (`tauri signer generate --ci`), allowlist Authenticode = chứng chỉ test tự cấp (SPEC-D02 T-D02-05). Cấu hình `test` **không bao giờ** được build trên tag (CI kiểm qua `tools/ci/check-release-features.sh`).

## 5. Rollout
- Triển khai lõi: mock server + module client + Worker (Vitest) — chạy trên PR/nightly; chưa cần endpoint thật.
- Beta: D05 triển khai Worker `staging` rồi `prod`; kênh `beta` 100 % cho tester; tester bật kênh beta qua Settings → Cập nhật.
- 1.0: kênh `stable` với rollout 10 → 30 → 100 %; rollback cục bộ 1 phiên bản theo Q-19/DEC-129; cổng Legal BLK-011 cho `X-Install-Bucket` xác nhận trước Beta/GA.
- Tương thích ngược: bản đầu tiên có updater là mốc — người dùng bản không có updater phải cài tay (ghi release notes).

## 6. Rủi ro & spike
| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| Plugin không cho truyền tham số `/UPDATE`/khởi động lại như mong đợi | TB | Spike T-D03-01 trên bản Tauri 2.x đã ghim |
| Mất/lộ khoá minisign | Cao | Backup offline 2 nơi, 2 người; Authenticode là lớp hai; quy trình khẩn cấp 06 §4 |
| Worker sập/kill switch chậm | Thấp | App không phụ thuộc (REQ-D03-11); cache 60 s + `Vary: X-Install-Bucket` |
| E2E cài thật chậm/khó ổn định trên runner | TB | Giới hạn kịch bản E2E cốt lõi; phần lớn ca lỗi kiểm ở integration với mock |
| Rollback hỏng dữ liệu bản mới | TB | P13 read-only cho schema cao hơn; cảnh báo trước rollback |
| Cổng Legal BLK-011 đối với `X-Install-Bucket` | Thấp | Theo dõi ở `verification.md` §6; dự phòng ngừng gửi header không phá Worker (mặc định bucket 99) |
