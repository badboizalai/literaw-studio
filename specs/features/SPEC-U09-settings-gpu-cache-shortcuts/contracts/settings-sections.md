# Registry mục Cài đặt — SPEC-U09

```ts
export interface SettingsSection {
  id: string;                    // "general", "ai", …
  order: number;                 // bội số 10
  titleKey: MessageKey;          // common.settings.section.<id>
  component?: () => Promise<typeof import("*.svelte")>; // vắng → mục không hiển thị (REQ-U09-07)
  minLevel?: "oneclick" | "basic" | "advanced";          // ẩn theo chế độ U01 (vd Vulkan chỉ ở advanced)
  keywords: MessageKey[];        // từ khóa tìm kiếm (vi + en đều được index)
  controls: ToolKey[];           // tool-leaf trong mục — index tìm kiếm + kiểm phủ tooltip
}
export interface SettingsRegistry { register(s: SettingsSection): void; list(level: UiLevel): SettingsSection[]; search(q: string, locale: string): Array<{ sectionId: string; control?: ToolKey; score: number }> }
```

| order | id | Chủ sở hữu nội dung | Trạng thái 1.0 |
|---|---|---|---|
| 10 | `general` | SPEC-U09 (ngôn ngữ F05, giao diện/cỡ chữ U01) | U09 (T-U09-04) |
| 20 | `hints` | SPEC-U09 (control tooltip F05; nút "Bật lại gợi ý" do U07 thêm) | U09 (T-U09-04) |
| 30 | `performance` | SPEC-U09 (GPU) + SPEC-P11 (chất lượng, luồng) | U09 (T-U09-06, -14) |
| 40 | `ai` | SPEC-M02 (`ui/src/lib/ai/AiSettings.svelte`, đã merge) | U09 đăng ký component có sẵn (T-U09-14) |
| 50 | `storage` | SPEC-U09 (cache, đường dẫn, sidecar) + P13 (`history_persist`); nút xóa kho `faces.db` do U08 thêm | U09 (T-U09-15) |
| 60 | `shortcuts` | SPEC-U09 | U09 (T-U09-11) |
| 70 | `export` | SPEC-P12 (mặc định xuất, preset xuất) | tùy P12 |
| 80 | `privacy` | SPEC-D06 + SPEC-F06 (chẩn đoán, mức log) | tùy D06/F06 |
| 90 | `updates` | SPEC-D03 | tùy D03 |
| 100 | `license` | SPEC-D04 | tùy D04 |
| 110 | `about` | SPEC-M02 (T-M02-14 "Model AI & giấy phép") | M02 đăng ký; vắng → không hiện |

Spec khác thêm mục bằng `register` và tự thêm key `common.settings.section.<id>` của mình (vi + en); U09 chỉ thêm key cho mục nó đăng ký.

Kiểm tra trong test (TC-UNIT-SET-004): `id` duy nhất, `order` duy nhất, mọi `controls` có đủ 4 trường tooltip (DEC-007), mọi `keywords` có trong `vi.json` và `en.json`.
