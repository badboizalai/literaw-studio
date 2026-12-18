# Hợp đồng `MaskSet` — SPEC-M04 (dùng bởi R01–R06, M01, L04)

| Mục | Nội dung |
|---|---|
| Mục đích | Định dạng duy nhất cho mask bộ phận người: lớp, giá trị, toạ độ, độ phân giải, lưu cache, cách consumer lấy mask ở mức render/export |
| Trạng thái | Draft. Node `A03/A04` theo CHG-001 (REQ-P02-23…32, spec Q7); tham chiếu sidecar theo CHG-002 (REQ-P13-27…30, Q9) |

## 1. Giá trị & toạ độ
- **Giá trị:** R8 `u8`, tuyến tính: `α = v/255` (0 = ngoài, 1 = trong). Là trọng số mask (Concept Clarity "Mask"), không phải gamma.
- **Không gian:** *analysis space* (M03): ảnh đã áp orientation + hiệu chỉnh méo ống kính, **trước crop**; toạ độ chuẩn hóa [0,1]². Crop/geometry (N17) áp khi lấy mẫu ở N14/N15 (02_IMAGE_PIPELINE ghi chú thứ tự).
- **Plane toàn cục:** độ phân giải mask `W_m×H_m`, cạnh dài = min(cạnh gốc, 4096), cùng tỉ lệ ảnh.
- **Plane cục bộ (theo mặt):** chữ nhật `local_w×local_h` (IOD cục bộ = min(IOD gốc, 256) px) + `to_analysis: Affine2` (local px → analysis chuẩn hóa). Ngoài chữ nhật: α = 0.

## 2. Lớp (`MaskClass`)
| Lớp | Phạm vi | Nguồn (Full) | Cấp có | Consumer chính |
|---|---|---|---|---|
| `face_skin` | theo mặt (lưu toàn cục + chỉ số mặt sở hữu) | multiclass+polygon+GF | F, R, B | R01 mịn da, R02 blemish, R03 đều màu, R06 TRS/plastic |
| `body_skin` | toàn cục | multiclass+GF | F, R | R03 (mặt–cổ–tay), R01 tùy chọn |
| `neck` (Q10) | theo mặt | body_skin ∩ hình học | F, R | R03, R06 G-05 |
| `skin_all` | toàn cục (dẫn xuất, không lưu: max(face_skin, body_skin)) | — | F, R, B | M01 "Da" 1 click (FR-078) |
| `hair` | toàn cục | multiclass+GF RGB | F | M01 mask tóc; R01 loại trừ |
| `clothes` | toàn cục | multiclass | F | M01 |
| `others` | toàn cục | multiclass | F | M01 (phụ kiện) |
| `person` | toàn cục (1 − background) | multiclass / segmenter | F, R | M01, M05 tham khảo |
| `eye_l`, `eye_r` | theo mặt | polygon | F, R, B | R04 |
| `iris_l`, `iris_r` | theo mặt | polygon ∩ eye | F, R, B | R04 sáng mống mắt |
| `sclera_l`, `sclera_r` | theo mặt (dẫn xuất eye − iris) | polygon | F, R, B | R04 lòng trắng, giảm mạch đỏ |
| `brow_l`, `brow_r` | theo mặt | polygon | F, R, B | R01 bảo vệ; M01 |
| `lip_upper`, `lip_lower` | theo mặt | polygon | F, R, B | R04 môi |
| `mouth_inner` | theo mặt | polygon | F, R, B | R04 |
| `teeth` | theo mặt | heuristic | F, R, B | R04 trắng răng (FR-100) |
| `under_eye_l`, `under_eye_r` | theo mặt | polygon mềm | F, R, B | R02 quầng thâm |
| `nostrils` | theo mặt | polygon | F, R, B | R01 bảo vệ |
| `protect` | theo mặt (dẫn xuất) | max(eye⊕, brow⊕, lips⊕, mouth_inner, nostrils) | F, R, B | R01/R02 edge-protect |
- R05 liquify dùng **landmark** (M03), không dùng mask. R06 dùng `face_skin`, `neck`, `body_skin` để đo TRS, ΔL* mặt–cổ (09_BEAUTY G-01/G-05).
- Lớp "dẫn xuất" tính khi truy vấn, không lưu.

## 3. Cấu trúc trong bộ nhớ (xem `parsing_types.rs`)
`MaskSet { capability, faces:[FaceMasks{face_id, planes: Map<MaskClass, MaskPlane>}], global: Map<MaskClass, MaskPlane>, face_owner: Option<MaskPlane /*u8 chỉ số mặt sở hữu face_skin, 255 = không*/>, mask_w, mask_h, models[], impl_version }`
`MaskPlane { w, h, to_analysis: Affine2, data: Arc<[u8]>, confidence: f32, low_confidence: bool, source: Multiclass|Segmenter|Polygon|Classic|Heuristic }`

## 4. File cache `.lrai` payload kind `MASKSET` (trong `AiResultCache` — M02)
```
magic "LRMK" | version u16 = 1 | capability u8 | flags u8
mask_w u32 | mask_h u32 | n_faces u16 | n_planes u16 | impl_version u32 | models_len u16 | models utf8 ("id@ver;id@ver")
plane table × n_planes: class u8 | face_idx u16 (0xFFFF = toàn cục) | source u8 | conf f32 | w u32 | h u32 | affine f32×6 | offset u64 | zlen u32
data: các plane nén zstd (level 3) nối tiếp
```
- Little-endian; mọi độ dài được kiểm giới hạn (w,h ≤ 8192; n_planes ≤ 512) trước khi cấp phát; lỗi → cache miss (không panic) — fuzz ở T-M04-09.
- Không chứa ảnh nguồn, không chứa landmark (đã có ở FaceSet), không đường dẫn.

## 5. Node đồ thị & lấy mask cho render/export
| Node | Input | Output | Cache key thêm |
|---|---|---|---|
| `A03 PersonParsing` | A01, A02 | `MaskSet` (mask res) | `options_hash` (`max_parse_faces`, capability ép) |
| `A04 MaskRefine` | A03 + guide nguồn ở level/tile (biến đổi trung tính A01) | R8 texture/tile cho lớp yêu cầu | `(class, face_idx, level, roi)` |
- API consumer: `mask_at(class, face: Option<FaceId>, level, roi) -> R8Tile` — A04 dùng fast guided upsampling (plan §2.6), halo tự tính; N14/N15 ghép vào **mask atlas**.
- Tham số develop sáng tạo **không** nằm trong key của A03/A04.

## 6. Tham chiếu trong sidecar (CHG-002, REQ-P13-28, -32)
```json
{ "id": "m1", "name_key": "edit.mask.person_face_skin.label", "type": "ai",
  "face_ref": { "faceId": "9f3c…", "bboxNorm": [0.41,0.22,0.12,0.18] },
  "ai": { "task": "face_parts", "classes": ["face_skin"], "model": "mediapipe-selfie-multiclass-256@1.0.0",
          "capability": "full", "maskset_hash": "blake3:…" },
  "adjust": { }, "invert": false, "opacity": 100, "feather": 0, "combine": "add" }
```
- Tham chiếu hợp đồng: `SPEC-P13/contracts/sidecar.schema.json` (`$id` `https://literaw.app/schema/sidecar/3.json`, `$defs/ai_owner`, `$defs/ai_mask_ref`, `$defs/face_ref`) và `SPEC-P02/contracts/params.schema.json` (`$id` `https://literaw.app/schema/params/2.json`, `params.ai.parsing`, `masks`).
- `face_ref` ở cấp mask/layer (anh em `ai`), không lồng trong `ai` (DEC-151).
- Mở trên máy khác/cache trống → tính lại; nếu `maskset_hash` khác (model/provider khác) vẫn dùng kết quả mới nhưng ghi `info` + đánh dấu "đã tính lại" (AC-M04-11: IoU ≥ 0,98).
- Brush bổ sung người dùng lưu delta RLE (04_AI §7) — thuộc M01.
