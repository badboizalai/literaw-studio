# Test vector — SPEC-D04 (CHỈ DÙNG TEST)

> Khóa dưới đây **công khai, chỉ cho test** (`kid = kt`, `akid = at`), sinh tất định: `seed = SHA-256(nhãn ASCII)`. Build release SHALL không chứa `kt`/`at` (feature `test-keys`, CI kiểm). Sinh bằng Ed25519 chuẩn (RFC 8032); `literaw-license` và Worker phải tái tạo đúng từng byte.

## 1. Khóa
| Tên | Nhãn sinh seed | Seed (hex) | Public key (hex) |
|---|---|---|---|
| `kt` (phát hành) | `literaw-test-issuer-kt` | `f1a253cc7295fae6f223d8d031a0c74353f3a84ca10c84ae37221976a73c0acf` | `10302f8eddf13ca6eecaea04296f0bd5696669f66da13141e6c468ed5d765d95` |
| `at` (kích hoạt) | `literaw-test-activation-at` | `b24fa56971cbe742cd9f8c7a81d8d7bff34f85a5c7e1284347a0a82f944d480e` | `2cb53a0fde811397fb40dbbb6035a2f7fd77e40f31fef51340599e461bd75064` |

## 2. V1 — license hợp lệ (`max_major = 1`, app major 1 → `licensed`)
Payload canonical (JCS, 153 byte):
```
{"edition":"personal","features":["core","ai_retouch"],"issued":"2026-12-01","kid":"kt","lid":"01JF8Z3K6Q2W9X4M7N5P0R1T2V","max_major":1,"seats":2,"v":1}
```
License:
```
LRL1.eyJlZGl0aW9uIjoicGVyc29uYWwiLCJmZWF0dXJlcyI6WyJjb3JlIiwiYWlfcmV0b3VjaCJdLCJpc3N1ZWQiOiIyMDI2LTEyLTAxIiwia2lkIjoia3QiLCJsaWQiOiIwMUpGOFozSzZRMlc5WDRNN041UDBSMVQyViIsIm1heF9tYWpvciI6MSwic2VhdHMiOjIsInYiOjF9.EMoj74R99sVTAYaOKDkeuGWy0BVivAJqT17hMUHXphrGfqKsUs2iMwyCULPQOKXVGhgl9P3pWOhYPzne9nwyDA
```

## 3. V2 — chữ ký đúng nhưng `max_major = 0` → `E_LICENSE_INVALID{wrong_major}`
```
LRL1.eyJlZGl0aW9uIjoicGVyc29uYWwiLCJmZWF0dXJlcyI6WyJjb3JlIiwiYWlfcmV0b3VjaCJdLCJpc3N1ZWQiOiIyMDI2LTEyLTAxIiwia2lkIjoia3QiLCJsaWQiOiIwMUpGOFozSzZRMlc5WDRNN041UDBSMVQyViIsIm1heF9tYWpvciI6MCwic2VhdHMiOjIsInYiOjF9.6xser6N68qdk3fo-dA0_GEUVzKhXhhjtDmU7lCuV9opGiYUf7Wjl0-WWZgV2AhlB0bJUbCShguaEdp0INpGHAA
```

## 4. V3 — chữ ký đúng trên JSON **không canonical** (có khoảng trắng) → `non_canonical`
```
LRL1.eyJlZGl0aW9uIjogInBlcnNvbmFsIiwgImZlYXR1cmVzIjogWyJjb3JlIiwgImFpX3JldG91Y2giXSwgImlzc3VlZCI6ICIyMDI2LTEyLTAxIiwgImtpZCI6ICJrdCIsICJsaWQiOiAiMDFKRjhaM0s2UTJXOVg0TTdONVAwUjFUMlYiLCAibWF4X21ham9yIjogMSwgInNlYXRzIjogMiwgInYiOiAxfQ.vhBd43y6g0Idmh075OyBbmC8OoAHytn3Ph7TfwLbfTRyVzPfSX7DevWdRRxAwXODcQNF3JMC78t8QCa4JQroBQ
```

## 5. V4 — machine_hash + activation token
- `MachineGuid` giả: `4c4c4544-0042-3510-8051-b4c04f4e4b32`
- `machine_hash = base32_rfc4648_upper_nopad(HMAC-SHA256(key = "literaw-act-v1" ‖ lid, msg = MachineGuid (UTF-8, chữ thường)))[..26]` = `TS62DY2G5XLZKZB6W35ONI54UC`
- Token payload: `{"akid":"at","iat":"2026-12-02T08:00:00Z","lid":"01JF8Z3K6Q2W9X4M7N5P0R1T2V","mh":"TS62DY2G5XLZKZB6W35ONI54UC","v":1}`
```
LRT1.eyJha2lkIjoiYXQiLCJpYXQiOiIyMDI2LTEyLTAyVDA4OjAwOjAwWiIsImxpZCI6IjAxSkY4WjNLNlEyVzlYNE03TjVQMFIxVDJWIiwibWgiOiJUUzYyRFkyRzVYTFpLWkI2VzM1T05JNTRVQyIsInYiOjF9.EeIPwCF2G_ijwAlnOswcITf16u5Kp4A3JV0n6deN4XIBB02_k8ED2tq7Ua2HMk4uHZtyduPufBYw9JCkcSEUAQ
```

## 6. Biến thể sinh trong test (không lưu cố định)
| ID | Biến đổi từ V1 | Kỳ vọng |
|---|---|---|
| V5 | Lật 1 bit bất kỳ trong payload/chữ ký (proptest 10 000) | `signature` hoặc `format` |
| V6 | `kid` → `kx` (ký lại bằng `kt`) | `unknown_key` |
| V7 | Thêm `"name":"Lan"` (ký lại) | `format` (schema `additionalProperties:false`) |
| V8 | Thiếu tiền tố `LRL1.` / padding `=` / ký tự ngoài base64url | `format` |
| V9 | Chữ ký với `S ≥ L` (malleable) hoặc public key small-order | `signature` (`verify_strict`) |
| V10 | V4 nhưng `MachineGuid` khác | token bị bỏ qua, state vẫn `licensed`, `activated=false` |
| V11 | RFC 8032 §7.1 TEST 1, 2, 3 | khớp chữ ký chuẩn |
