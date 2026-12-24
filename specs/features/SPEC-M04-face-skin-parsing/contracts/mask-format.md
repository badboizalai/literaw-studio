# Hợp đồng `MaskSet` — SPEC-M04 (dùng bởi R01–R06, M01, L04)

| Mục | Nội dung |
|---|---|
| Mục đích | Định dạng duy nhất cho mask bộ phận người: lớp, giá trị, toạ độ, độ phân giải, lưu cache, cách consumer lấy mask ở mức render/export |
| Trạng thái | Approved (CHG-0052). Node `A03/A04` theo REQ-P02-23…32; tham chiếu sidecar theo REQ-P13-27…30 |

## 1. Giá trị & toạ độ
- **Giá trị:** R8 `u8`, tuyến tính: `α = v/255` (0 = ngoài, 1 = trong). Là trọng số mask (Concept Clarity "Mask"), không phải gamma.
- **Không gian:** *analysis space* = khung O của `GeomMap` P10 (M03 Q8): ảnh đã khử méo ống kính + áp orientation, **trước phối cảnh/crop**; toạ độ chuẩn hóa [0,1]². Crop/geometry (N17) áp khi lấy mẫu ở N14/N15 (02_IMAGE_PIPELINE ghi chú thứ tự).
- **Plane toàn cục:** độ phân giải mask `W_m×H_m`, cạnh dài = min(cạnh gốc, 4096), cùng tỉ lệ ảnh.
- **Plane cục bộ (theo mặt):** chữ nhật bao vừa lớp đó (cắt theo ảnh) `local_w×local_h` (IOD cục bộ = min(IOD gốc, 256) px) + `to_analysis: Affine2` (local px → analysis chuẩn hóa). Ngoài chữ nhật: α = 0.

## 2. Lớp (`MaskClass`)
| Lớp | Phạm vi | Nguồn (Full) | Cấp có | Consumer chính |
|---|---|---|---|---|
| `face_skin` | theo mặt (lưu toàn cục + chỉ số mặt sở hữu) | multiclass+polygon+JB | F, R, B | R01 mịn da, R02 blemish, R03 đều màu, R06 TRS/plastic |
| `body_skin` | toàn cục | multiclass+JB | F, R | R03 (mặt–cổ–tay), R01 tùy chọn |
| `neck` | theo mặt | body_skin ∩ hình học | F, R | R03, R06 G-05 |
| `skin_all` | toàn cục (dẫn xuất, không lưu: max(face_skin, body_skin)) | — | F, R, B | M01 "Da" 1 click (FR-078) |
| `hair` | toàn cục | multiclass+JB | F | M01 mask tóc; R01 loại trừ |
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
- JB = joint bilateral (plan §2.6). Mã `u8` của `MaskClass` chỉ được thêm vào cuối (M05), không đổi mã cũ; `255` dành cho `face_owner`.

## 3. Cấu trúc trong bộ nhớ (xem `parsing_types.rs`)
`MaskSet { capability, faceset_hash, faces:[FaceMasks{face_id, planes: Map<MaskClass, MaskPlane>}], global: Map<MaskClass, MaskPlane>, face_owner: Option<MaskPlane /*u8 chỉ số mặt sở hữu face_skin, 255 = không*/>, mask_w, mask_h, models[], impl_version }`
`MaskPlane { w, h, to_analysis: Affine2, data: Arc<[u8]>, confidence: f32, low_confidence: bool, source: Multiclass|Segmenter|Polygon|Classic|Heuristic }`

## 4. Payload LRMK trong `AiResultCache` (M02)
Bản ghi `.lrai` của M02 (header 64 B + zstd có checksum) bọc payload này, nên plane lưu **không nén**.
```
magic "LRMK" | version u16 = 1 | capability u8 | flags u8 = 0
mask_w u32 | mask_h u32 | n_faces u16 | n_planes u16 | impl_version u32 | faceset_hash [u8; 32]
models_len u16 | models utf8 ("id@ver;id@ver")
face table × n_faces: face_id u64
plane table × n_planes: class u8 (255 = face_owner) | face_idx u16 (0xFFFF = toàn cục) | source u8 | conf f32 | w u32 | h u32 | affine f32×6 | offset u64
data: w·h byte mỗi plane, nối tiếp; offset tính từ đầu vùng data
```
- Little-endian; mọi độ dài được kiểm giới hạn (w,h ≤ 8192; n_faces ≤ 32; n_planes ≤ 512; offset + w·h ≤ độ dài payload) trước khi cấp phát; lỗi → cache miss (không panic) — fuzz ở T-M04-07.
- `faceset_hash` khác `FaceSet` hiện tại → miss, tính lại, ghi đè (REQ-M04-12).
- Payload > 256 MiB: `AiResultCache` không ghi đĩa (giới hạn đã merge) → chỉ giữ trong RAM phiên.
- Không chứa ảnh nguồn, không chứa landmark (đã có ở FaceSet), không đường dẫn.

## 5. Node đồ thị & lấy mask cho render/export
| Node | Input | Output | Cache key thêm |
|---|---|---|---|
| `A03 PersonParsing` | A01, A02 | `MaskSet` (mask res) | `analysis_key` (REQ-P02-26): `params_hash(ai.parsing)`, `analysis_ctx_hash`, `model@version[]` |
| `A04 MaskRefine` | A03 (và A05 — M05) + guide nguồn ở level/tile (biến đổi trung tính A01) | R8 texture/tile cho lớp yêu cầu | `mask_key`: key A03 + `(class snake_case, face_idx, level, roi)` |
- API consumer: `mask_at(class, face: Option<FaceId>, region: RenderRegion) -> R8` (`RenderRegion` của M01) — A04 dùng song tuyến + joint bilateral (plan §2.6), halo tự tính. N14 lấy qua `MaskSource` của M01 (T-M01-07); N15 gọi trực tiếp.
- Tham số develop sáng tạo **không** nằm trong key của A03/A04.

## 6. Tham chiếu trong sidecar (REQ-P13-28, -32)
```json
{ "id": "m1", "name_key": "edit.mask.person_face_skin.label", "type": "ai",
  "face_ref": { "faceId": "9f2c4e1a0b7d6c5e", "bboxNorm": [0.41, 0.22, 0.12, 0.18] },
  "ai": { "task": "face_parts", "classes": ["face_skin"], "model": "mediapipe-selfie-multiclass-256@1.0.0",
          "capability": "full", "maskset_hash": "blake3:0a1b2c3d" },
  "adjust": { }, "invert": false, "opacity": 100, "feather": 0 }
```
- `ai.capability` chỉ nhận `full|lite|cpu` (P13): Full → `full`; Reduced/Basic → `lite`; M04 không ghi `cpu`. `ai.model`: Multiclass (Full), Segmenter (Reduced), `classic@<impl_version>` (Basic).
- `maskset_hash` = blake3 của payload LRMK. `task: "person"` không có `face_ref`. `classes` ≤ 16 phần tử (giới hạn M01).
- Tham chiếu hợp đồng: `SPEC-P13/contracts/sidecar.schema.json` (`$id` `https://literaw.app/schema/sidecar/3.json`, `$defs/ai_owner`, `$defs/ai_mask_ref`, `$defs/face_ref`) và `SPEC-P02/contracts/params.schema.json` (`$id` `https://literaw.app/schema/params/2.json`, `params.ai.parsing`, `masks`).
- `face_ref` ở cấp mask/layer (anh em `ai`), không lồng trong `ai` (DEC-151).
- Mở trên máy khác/cache trống → tính lại; nếu `maskset_hash` khác (model/provider khác) vẫn dùng kết quả mới nhưng ghi `info` + đánh dấu "đã tính lại" (AC-M04-11: IoU ≥ 0,98).
- Brush bổ sung người dùng lưu delta RLE (04_AI §7) — thuộc M01.
