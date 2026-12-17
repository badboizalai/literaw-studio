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
| 10 | `general` | SPEC-U09 (ngôn ngữ F05, giao diện/cỡ chữ U01) | U09 |
| 20 | `hints` | SPEC-U09 (control tooltip F05, gợi ý U07) | U09 |
| 30 | `performance` | SPEC-U09 (GPU) + SPEC-P11 (chất lượng, luồng) | U09 |
| 40 | `ai` | SPEC-M02 | M02 gắn component |
| 50 | `storage` | SPEC-U09 (cache, đường dẫn, sidecar) + U08 (nút "Xóa dữ liệu khuôn mặt") | U09 |
| 60 | `shortcuts` | SPEC-U09 | U09 |
| 70 | `export` | SPEC-P12 (mặc định xuất, preset xuất) | tùy P12 |
| 80 | `privacy` | SPEC-D06 + SPEC-F06 (chẩn đoán, mức log) | tùy D06/F06 |
| 90 | `updates` | SPEC-D03 | tùy D03 |
| 100 | `license` | SPEC-D04 | tùy D04 |
| 110 | `about` | SPEC-U09 khung + M02 "Model AI & giấy phép" | U09 |

Kiểm tra trong test (TC-UNIT-SET-004): `id` duy nhất, `order` duy nhất, mọi `controls` có đủ 4 trường tooltip (DEC-007), mọi `keywords` có trong `vi.json` và `en.json`.
