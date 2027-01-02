---
id: PLAN-D04
spec: SPEC-D04
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-D04

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1.1 Offline-first | Đạt | Verify cục bộ; kích hoạt online tùy chọn; không kiểm định kỳ bắt buộc (REQ-D04-18) |
| 1.2 Dịch vụ mạng tùy chọn | Đạt | Chỉ `api.<domain>` qua `literaw-app::net`; tôn trọng Air-gapped |
| 1.3 Ảnh không rời máy | Đạt | Request chỉ có `license`, `machine_hash`, `app_version` |
| 1.4 / NFR-048 Không PII | Đạt | Payload không tên/email/băm email (DEC-136); Worker không lưu IP/UA |
| 2 Không phá hủy | Đạt | Hết hạn/thu hồi không khóa dữ liệu (REQ-D04-07) |
| 3 Ngân sách | Đạt | verify ≤ 1 ms, khởi động +≤ 5 ms |
| 8 License dependency | Cần BOM | `ed25519-dalek` BSD-3 ✔; `hmac`/`sha2`/`base64` MIT/Apache; ưu tiên Cargo.lock, bổ sung BOM khi `cargo deny check` đạt (Q-D04-03) |
| 10 Test-first | Đạt | Test vector + proptest viết trước verify (T-D04-01) |
| 12.1 Không panic qua IPC | Đạt | Mọi lỗi → `E_LICENSE_INVALID{reason}` / `E_NETWORK_OFF{reason}` |
| 12.3 License ký số | Đạt | Ed25519 `verify_strict`, KeyRing theo `kid` |

## 2. Thiết kế
### 2.1 Vị trí mã
```
crates/literaw-license/            # không phụ thuộc tauri, không mạng (01_REPO_STRUCTURE)
  src/format.rs     # LicenseText parse "LRL1.<p>.<s>", base64url, JCS check
  src/verify.rs     # KeyRing{kid -> VerifyingKey}, verify_strict, Claims
  src/trial.rs      # TrialStore (file + registry qua trait KvStore), HMAC, clock trait
  src/state.rs      # LicenseState machine + ExportPolicy
  src/activation.rs # machine_hash, ActivationToken verify, OfflineRequest/Response codec (Crockford + CRC-16)
  src/crl.rs        # Crl verify + lookup
  tests/vectors.rs  # contracts/test-vectors.md
crates/literaw-app/src/license/    # glue: lưu tệp nguyên tử, DPAPI, registry, net client, commands lic_*
tools/license-issuer/              # CLI offline (Rust): keygen, issue, crl, offline-respond
workers/license/                   # TypeScript Worker + D1 schema + vitest (Miniflare)
ui/src/lib/license/                # LicensePanel.svelte, TrialBanner.svelte, OfflineActivation.svelte
```
### 2.2 Định dạng & xác minh
```mermaid
flowchart LR
  T["LRL1.payload_b64.sig_b64"] --> P[parse + base64url decode]
  P --> C{"bytes == JCS(parse(bytes))?"}
  C -- không --> E1[E non_canonical]
  C -- có --> K{"kid trong KeyRing?"}
  K -- không --> E2[E unknown_key]
  K -- có --> V{verify_strict}
  V -- sai --> E3[E signature]
  V -- đúng --> M{"max_major ≥ APP_MAJOR?"}
  M -- không --> E4[E wrong_major]
  M -- có --> R{"lid ∈ CRL?"}
  R -- có --> S1[state revoked]
  R -- không --> S2[state licensed]
```
- KeyRing nhúng lúc build: `const ISSUER_KEYS: &[(&str,[u8;32])]` (kid `k1`, `k2` dự phòng); `ACTIVATION_KEYS` tương tự (`a1`, `a2`). Khóa test (`kt`) chỉ có trong `cfg(test)`/feature `test-keys`; CI kiểm release không chứa `kt`.
- JCS: tự viết canonicalizer cho tập con JSON dùng ở payload (object, string, integer, array string) ; không thêm `serde_jcs`; số thực bị cấm trong schema.
- Token: `LRT1.<payload>.<sig>` với payload `{v, lid, mh, akid, iat}`; verify bằng `ACTIVATION_KEYS[akid]`; khớp `lid` license + `mh` máy.
### 2.3 Máy trạng thái
```mermaid
stateDiagram-v2
  [*] --> trial: lần đầu, không license
  trial --> trial_expired: now - start > 14 ngày
  trial --> licensed: license hợp lệ
  trial_expired --> licensed: license hợp lệ
  licensed --> revoked: CRL chứa lid (tùy chọn, khi online)
  revoked --> licensed: license mới hợp lệ khác lid
```
- `activated` là cờ phụ (có token khớp máy), không phải trạng thái — không ảnh hưởng tính năng (ràng buộc mềm).
- `ExportPolicy` tính từ trạng thái: `trial_expired|revoked` → watermark nhẹ, `max_long_edge_px = None`; các trạng thái còn lại có policy rỗng. Giữ nguyên ảnh gốc, sidecar và chỉnh sửa trong cả hai trạng thái. P12 gọi `license::export_policy()` trong `exp_start` (một lần mỗi job).
### 2.4 Dùng thử
- `trial.json = {start, last_seen, hmac}`; registry `Start`, `LastSeen`, `Hmac` (REG_BINARY). Khóa HMAC 32 byte sinh lần đầu, lưu `trial.key` bảo vệ DPAPI CurrentUser.
- Khởi động: đọc 2 nguồn → lọc HMAC hợp lệ → `start = min`, `last_seen = max`; `now < last_seen − 48h` → coi `now = last_seen` (chống tua lùi); cập nhật `last_seen = max(now, last_seen)` tối đa 1 lần/giờ.
- Gỡ cài đặt (D01) giữ nguyên 2 nguồn; cài lại không reset dùng thử (chấp nhận người dùng xóa tay được — không cố chống tuyệt đối, 03_LIC §4).
### 2.5 Kích hoạt online & offline
```mermaid
sequenceDiagram
  participant A as App (literaw-app::net)
  participant W as Worker api.<domain>
  participant D as D1
  A->>W: POST /v1/activate {license, machine_hash, app_version}
  W->>W: verify license (ISSUER pubkey), rate limit
  W->>D: SELECT revoked / COUNT activations(lid)
  alt đã có (lid, mh)
    W->>D: UPDATE last_seen
  else còn slot
    W->>D: INSERT activation
  else hết slot
    W-->>A: 409 {error:"seats_full", active: n}
  end
  W->>W: token = sign(ACTIVATION_SK, {lid, mh, akid, iat})
  W-->>A: 200 {token}
  A->>A: verify token cục bộ, lưu activation.tok (nguyên tử)
```
- Worker tạo bản ghi `licenses` lười từ payload đã xác minh — không cần đồng bộ sổ phát hành lên server (DEC-139).
- Offline: ghép theo thứ tự `lid` (128 bit ULID), `machine_hash` (130 bit, lấy giá trị 5 bit của từng ký tự RFC 4648), `nonce` (64 bit), `app_major` (8 bit), tất cả theo thứ tự bit cao trước. Tính CRC-16/CCITT-FALSE trên 330 bit dữ liệu nối thêm 6 bit 0 để đủ 42 byte đầu vào CRC. Nối CRC 16 bit theo thứ tự bit cao trước trực tiếp vào 330 bit dữ liệu.
- Thêm 4 bit 0 vào cuối chuỗi 346 bit để mã hóa Crockford base32 chữ hoa. 350 bit cho 70 ký tự, chia thành 14 nhóm đúng 5 ký tự, thêm 13 dấu gạch nối giữa nhóm và tiền tố `LRQ1-` dài 5 ký tự: **88 ký tự cố định**, trần **96**. Ký tự cuối chỉ có thể là `0` hoặc `G`. Decoder kiểm tiền tố, chiều dài, nhóm, bảng chữ cái chính tắc, bit đệm và CRC.
- Support chạy `license-issuer offline-respond --code LRQ1-…` (cần khóa kích hoạt bản offline `a2`) hoặc gọi `POST /v1/activate-offline` để tạo `LRA1-…` (= token mã hóa base32, ~ 150 ký tự) hoặc tệp `.lact`. Endpoint ghi slot offline vào D1. CLI offline thuần ghi sổ cục bộ.
- Hủy kích hoạt: `POST /v1/deactivate {license, machine_hash}` → xóa hàng; app xóa `activation.tok`.
### 2.6 CRL
- `crl.json = {v, kid, issued, lids[]}` + chữ ký khóa phát hành; Worker phục vụ tĩnh từ KV (cập nhật bằng `license-issuer crl` + `wrangler kv put` thủ công, có review 2 người).
- Tải ≤ 1 lần/30 ngày cùng nhịp update check (SPEC-D03) — không tạo kết nối riêng ngoài lịch đó.
### 2.7 Phương án đã cân nhắc
| Phương án | Kết luận |
|---|---|
| JSON canonical + Ed25519 (chọn, ADR-010) | Dễ đọc, dễ audit, 1 tệp |
| CBOR + base32 (03_LIC §2) | Ngắn hơn nhưng khó audit; không cần vì license dán/tệp, không gõ tay |
| Khóa phát hành trong Worker | Lộ Worker = sinh key giả → **loại**; dùng khóa kích hoạt riêng (DEC-139) |
| Kiểm online định kỳ/grace N ngày | Trái ADR-010, phiền người mua → **loại** (DEC-140) |
| DPAPI mã hóa `license.lic` | Cản chuyển máy, không thêm bảo mật (chữ ký đã bảo vệ toàn vẹn) → không mã hóa |
| `machine_hash` từ CPU id + MachineGuid (07_SEC) | CPU id đổi khi thay phần cứng, thêm dấu vết → chỉ MachineGuid, HMAC theo lid (DEC-138) |

## 3. Contracts
- Rust API: `contracts/license_types.rs`
- JSON Schema: `contracts/license-payload.schema.json`
- HTTP: `contracts/activation-api.openapi.yaml`
- D1: `contracts/worker-d1.sql`
- Test vector: `contracts/test-vectors.md`
- IPC: spec §7 (đăng ký qua SPEC-F04 builder; cập nhật 05_API_CONTRACTS §12 khi review).

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit (crypto, viết trước) | Vector RFC 8032 + vector dự án; proptest lật bit; JCS; strict; kid; major; schema PII; trial HMAC/clock; ExportPolicy; machine_hash; codec LRQ1/LRA1 + CRC; CRL; issuer không khóa | TC-UNIT-LIC-001…011 |
| Integration (Rust + wiremock) | Trial tamper; xuất khi hết hạn; activate text 0 mạng; online thành công/lỗi; offline challenge/response; CRL | TC-INT-LIC-001…006, TC-INT-LIC-008 |
| Integration (Worker, Miniflare + D1) | Luồng seats/idempotent/deactivate/403; schema D1; không log IP; rate limit | TC-INT-LIC-007, TC-INT-LIC-009 |
| Secret scan | gitleaks + rule `LRSK1-` trên repo, bundle Worker, artefact | TC-INT-LIC-010 |
| E2E | Banner trial, nhập license, offline (tauri-driver) | TC-E2E-LIC-001 |
| Perf | verify, khởi động, Worker | TC-PERF-LIC-001, TC-PERF-LIC-002 |
| Thủ công | Security checklist 08-qa: license tamper test (IMP-QA-008) | verification §3 |

## 5. Rollout
- S8 (sau khi duyệt đặc tả): `literaw-license` + issuer + trial (bản beta dùng license beta tester, `edition=beta`, `max_major=1`).
- S9 (sau khi đóng cổng tương ứng ở spec §10): Worker trên staging (D05) → prod; kích hoạt online bật ở Beta, có cờ `license.online_activation` (config env) để tắt nếu Worker lỗi — app vẫn hoạt động đầy đủ.
- Cấp khóa 1.0 thủ công qua `license-issuer`; webhook hoãn sau 1.0. QA/Release Engineer sinh `k1`/`k2`, `a1`/`a2` trong buổi ký 2 người (runbook `docs/10-release-ops`), public key commit vào `crates/literaw-license/keys/*.pub`.

## 6. Rủi ro & spike
| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| Workers runtime thiếu Ed25519 WebCrypto | Thấp | Spike 0,5 ngày ở T-D04-08; dự phòng `@noble/ed25519` |
| Người dùng mất `MachineGuid` (cài lại Windows) | TB | Token không khớp chỉ bỏ qua; license vẫn chạy; deactivate qua support |
| Sai đồng hồ hợp lệ (pin CMOS) bị coi là tua lùi | Thấp | Chỉ phản ứng khi lùi > 48 h; không phạt — chỉ không tăng ngày |
| Sai định dạng LRQ1 giữa app, CLI và Worker | TB | Dùng chung vector kiểm mã 88 ký tự (trần 96), nhóm, bit đệm và CRC |
| Lộ khóa kích hoạt | Thấp | Chỉ tạo token cho license thật; xoay `a1→a2` bằng bản cập nhật |
