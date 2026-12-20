# Quy trình nội dung tooltip & media — SPEC-U05

## 1. Nguồn và luồng
1. Tác giả (UX Lead/Trend Curator) viết **vi** trực tiếp trong `locales/vi.json` (tool-leaf 4 trường) theo TT §6 và mẫu `tooltip_long`: `<Là gì>. Khi nào dùng: … Giá trị thường dùng: … Lưu ý: …` (nhãn phần lấy đúng chuỗi `common.tooltip.{when,typical,pitfall}`).
2. Ghi chú nguồn trend/độ tin cậy (cột phụ của catalog cũ) chuyển sang `locales/_notes/vi.notes.json` (không đóng gói vào app, không qua i18n runtime).
3. i18n-translator (Haiku nháp, người duyệt bắt buộc) viết **en** cùng PR; dùng thuật ngữ Lightroom.
4. `pnpm help:catalog` sinh lại `docs/05-ux/04_TOOLTIP_CONTENT_CATALOG.md` (bảng theo module, cột: Key, VI nhãn/ngắn/dài, EN nhãn/ngắn/dài, anchor, media ✓, ghi chú từ `_notes`).
5. `pnpm i18n:check` xanh; reviewer kiểm checklist §4.

## 2. Ai sở hữu chữ
| Nhóm key | Viết | Duyệt |
|---|---|---|
| Tham số Develop `edit.*` | spec P05–P10 (chữ), U05 (vá anchor/cấu trúc) | UX Lead + Imaging Lead |
| Retouch/Mask/AI | R01–R06, M01–M06 | UX Lead + Trend Curator |
| Preset/Context/Effects | L01–L04 | Trend Curator |
| Shell/View/Library/Export | U01–U04, P12 | UX Lead |
| Help/Guide/Onboarding | U05–U07 | UX Lead |

## 3. Media
- Nguồn (CHG-0030): chỉ ảnh CC0-1.0 hoặc ảnh nội bộ có giấy đồng ý chân dung (model release, lưu ngoài repo); cấm ảnh khách hàng/người dùng và ảnh web không rõ license. Mỗi tệp ghi `{source, license, releaseRef?}` trong `tools/help-media/sources.json` (`HELP-MEDIA-SOURCE`). PM chịu trách nhiệm (A), Content/Trend Curator tạo (R), UX Lead duyệt.
- Khung 240×150 (và 480×300 @2x tùy chọn); trước/sau chia đôi tĩnh **ưu tiên**; động chỉ khi chuyển động truyền tải ý (kéo slider, vẽ cọ).
- Mã hóa: `tools/help-media/encode.sh <src.mp4|png> <key>` → `img2webp`/`cwebp` (libwebp, BSD) `-q 70 -m 6 -loop 2`, ≤ 3 s, ≤ 15 fps; xuất thêm `.poster.webp` (khung đầu).
- Đặt tên `ui/public/assets/help/<tool-leaf-key>.webp` (dấu chấm giữ nguyên; URL `assets/help/…`).
- `pnpm help:media` sinh `help-media.json` (schema `help-media.schema.json`).

## 4. Checklist duyệt (reviewer)
- [ ] Ngắn ≤ 80, nói hậu quả kéo lên/xuống, không thuật ngữ thừa.
- [ ] Dài có đủ 4 phần, có con số "thường dùng" có nguồn (`_notes`).
- [ ] Anchor trỏ đúng mục nói về control (mở thử bằng U06 dev).
- [ ] Phím tắt trong chữ khớp registry.
- [ ] Trung lập thẩm mỹ; không đổ lỗi; không URL.
- [ ] Media: rõ ở 240×150, không chứa chữ cứng (chữ trong media không dịch được), alt tự sinh hợp lý.
