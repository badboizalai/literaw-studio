import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const root = new URL("../../", import.meta.url);

// TC-INT-RAW-007 — documentation of the pinned decoder's Nikon NEF support.
test("lists Nikon cameras and distinguishes HE/HE* from supported NEF modes", async () => {
  const { renderMatrix } = await import("./generate.mjs");
  const guide = renderMatrix(["Nikon Z 8"]);
  assert.match(guide, /Nikon Z 8 \(HE\/HE\* formats are not supported yet\)/);
  assert.match(guide, /\| Nikon Z 8 \|/);
  assert.match(guide, /\| Nikon Z 9 \|/);
  assert.match(guide, /^- Nikon Z 8 — có mẫu RAW đạt kiểm thử\.$/m);
  assert.match(guide, /Sigma dp0 Quattro \(DNG only\)/);
  assert.doesNotMatch(guide, /Sigma SD9 \(raw decode only\)/);
  assert.match(renderMatrix(), /Chưa có kết quả P01-core/);
  assert.throws(() => renderMatrix(["Unknown camera"]), /Unknown camera/);
});

// TC-INT-RAW-011 — bilingual message contract; real RAW handling is a separate check.
test("unsupported camera translations identify the camera and suggest DNG", () => {
  for (const locale of ["vi", "en"]) {
    const messages = JSON.parse(readFileSync(new URL(`locales/${locale}.json`, root), "utf8"));
    const message = messages.common.error.decode_unsupported_camera;
    for (const text of ["{make}", "{model}", "DNG"]) assert.ok(message.includes(text), locale);
  }
});
