# Nguồn dữ liệu kiểm thử XMP

## Kiểm tra nguồn

Chạy từ gốc repo.

```sh
sed -n '/^```js$/,/^```$/p' testdata/xmp/README.md | sed '1d;$d' | node --input-type=module
```

```js
// TC-UNIT-XMP-007
import assert from 'node:assert/strict';
import { existsSync, readdirSync, readFileSync } from 'node:fs';

const root = 'testdata/xmp';
const readme = readFileSync(`${root}/README.md`, 'utf8');
const rows = [...readme.matchAll(/^\| `((?:set|hostile)\/[\w.-]+\.xmp)` \| ([^|]+) \| (\d{4}-\d{2}-\d{2}) \| ([^|]+) \|$/gm)];
const listed = rows.map(([, path]) => path).sort();
const files = ['hostile', 'set']
  .filter(dir => existsSync(`${root}/${dir}`))
  .flatMap(dir => readdirSync(`${root}/${dir}`).map(name => `${dir}/${name}`))
  .sort();

assert.equal(new Set(listed).size, listed.length, 'Mỗi tệp có đúng một dòng nguồn');
assert.deepEqual(listed, files, 'Mỗi fixture phải có người tạo, ngày và nguồn trong README');
assert.equal(listed.filter(path => path.startsWith('hostile/')).length, 25, 'Cần 25 tệp từ chối');

const banned = readdirSync('resources', { recursive: true })
  .filter(path => /\.(?:dcp|lrtemplate|xmp)$/i.test(path));
assert.deepEqual(banned, [], 'resources/ chứa tệp preset hoặc profile ngoài phạm vi');
console.log('TC-UNIT-XMP-007 (phạm vi T-L02-01): 25 tệp từ chối có nguồn, resources/ sạch');
```

## Manifest

`hostile/` gồm các tệp thử tổng hợp do nhóm tự tạo cho TC-UNIT-PRESET-014.
Parser phải từ chối `xxe-file` và `billion-laughs` ngay ở DOCTYPE; không mở
hai tệp này bằng công cụ XML có mở rộng entity.

`set/` đang chờ các preset R1 do QA/Imaging xuất từ Lightroom hoặc Camera
Raw có giấy phép và ghi nhận phiên bản phần mềm, người tạo, ngày, nhóm
slider. Cần xác nhận nguồn từ Legal trước khi đánh dấu hoàn thành.
TC-INT-XMP-001 và các phép đo REA-02 còn chờ dữ liệu.

| Tệp | Người tạo | Ngày | Ca kiểm thử |
|---|---|---|---|
| `hostile/billion-laughs.xmp` | Claude Sonnet 5.6 (Claude Code) | 2027-01-02 | Billion laughs: 10 tầng entity lồng nhau |
| `hostile/bare-ampersand.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | Dấu & chưa escape |
| `hostile/depth-100.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | Độ sâu 100 với gốc ở mức 1 |
| `hostile/depth-65.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | Độ sâu 65 với gốc ở mức 1 |
| `hostile/depth-66.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | Độ sâu 66 với gốc ở mức 1 |
| `hostile/doctype-after-declaration.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | DTD sau khai báo XML |
| `hostile/doctype-internal-subset.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | DTD có tập con nội bộ |
| `hostile/duplicate-attribute.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | Thuộc tính trùng tên |
| `hostile/invalid-utf8.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | Byte UTF-8 không hợp lệ |
| `hostile/literal-null.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | Ký tự NUL trong giá trị thuộc tính |
| `hostile/mismatched-close.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | Thẻ đóng sai tên |
| `hostile/multiple-roots.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | Hai phần tử gốc |
| `hostile/size-1048577.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | UTF-8 dài 1 MiB + 1 byte |
| `hostile/size-5242880.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | UTF-16LE dài đúng 5 MiB |
| `hostile/too-many-elements.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | 10 001 phần tử gồm cả gốc |
| `hostile/truncated-attribute.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | Kết thúc giữa giá trị thuộc tính |
| `hostile/unbound-prefix.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | Tiền tố chưa khai báo |
| `hostile/unclosed-cdata.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | CDATA thiếu dấu kết thúc |
| `hostile/unclosed-comment.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | Chú thích thiếu dấu kết thúc |
| `hostile/unclosed-root.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | Thẻ gốc thiếu thẻ đóng |
| `hostile/unquoted-attribute.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | Giá trị thuộc tính thiếu dấu nháy |
| `hostile/utf16le-no-bom.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | UTF-16LE thiếu BOM |
| `hostile/utf32be-bom.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | UTF-32BE có BOM |
| `hostile/utf32le-bom.xmp` | GPT-6 (Codex CLI) | 2027-01-02 | UTF-32LE có BOM |
| `hostile/xxe-file.xmp` | Claude Sonnet 5.6 (Claude Code) | 2027-01-02 | XXE: entity ngoài trỏ `file:///` không tồn tại |
