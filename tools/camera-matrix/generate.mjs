import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

const root = new URL("../../", import.meta.url);
const libraw = new URL("third_party/libraw/", root);
const output = new URL("docs/09-user-guide/may-anh-ho-tro.md", root);

export function renderMatrix(passed = []) {
  const source = readFileSync(new URL("src/tables/cameralist.cpp", libraw), "utf8");
  const entries = source.match(/static_camera_list\[\]\s*=\s*\{([\s\S]*?)^\};/m)?.[1];
  if (!entries) throw new Error("Không tìm thấy bảng camera LibRaw");

  // The vendored build leaves GPRSDK, X3FTOOLS and 6BY9RPI disabled.
  const listing = execFileSync("cpp", ["-P", "-undef", "-"], { input: entries, encoding: "utf8" });
  const cameras = [...new Set(listing.trim().split("\n").map((line) => line.trim())
    .filter((line) => line !== "NULL")
    .map((line) => JSON.parse(line.replace(/,$/, ""))))].sort();
  const versionHeader = readFileSync(new URL("libraw/libraw_version.h", libraw), "utf8");
  const version = ["MAJOR", "MINOR", "PATCH"].map((part) => {
    const versionPart = versionHeader.match(new RegExp(`^#define LIBRAW_${part}_VERSION (\\d+)`, "m"));
    if (!versionPart) throw new Error(`Thiếu phiên bản LibRaw (${part})`);
    return versionPart[1];
  }).join(".");
  const model = (name) => name.replace(/ \([^()]*\)$/, "");
  const models = new Set(cameras.map(model));
  if (!Array.isArray(passed)) throw new Error("Kết quả P01-core phải là mảng tên máy ảnh");
  for (const name of passed) {
    if (!models.has(name)) throw new Error(`Tên máy ảnh ngoài danh sách LibRaw: ${name}`);
  }

  const groups = new Map();
  for (const camera of cameras) {
    const group = camera.split(" ")[0];
    if (!groups.has(group)) groups.set(group, []);
    groups.get(group).push(camera);
  }
  const cell = (value) => value.replaceAll("|", "\\|");
  const table = [...groups].map(([group, names]) => `| ${cell(group)} | ${names.map(cell).join("<br>")} |`);
  const limitations = cameras.filter((name) => name.endsWith("(HE/HE* formats are not supported yet)"));

  return [
    "<!-- Sinh bởi tools/camera-matrix/generate.mjs. Chỉnh nguồn rồi sinh lại. -->",
    "# Máy ảnh hỗ trợ",
    "",
    `LibRaw ${version} (bản ghim của LiteRAW) liệt kê ${cameras.length} mục. Khả năng mở ảnh còn phụ thuộc chế độ RAW và các giới hạn ghi cạnh tên máy.`,
    "",
    "| Nhóm tên | Mục trong danh sách LibRaw |",
    "|---|---|",
    ...table,
    "",
    "## Chế độ RAW chưa hỗ trợ đã biết",
    "",
    "| Máy ảnh | Chế độ chưa hỗ trợ |",
    "|---|---|",
    ...limitations.map((name) => `| ${cell(model(name))} | NEF HE / HE\\* |`),
    "",
    "Xem [cách xử lý khi máy ảnh chưa được hỗ trợ](12-cau-hoi-thuong-gap.md#may-anh-khong-ho-tro).",
    "",
    "## Kết quả kiểm thử P01-core",
    "",
    ...(passed.length
      ? [...new Set(passed)].sort().map((name) => `- ${name} — có mẫu RAW đạt kiểm thử.`)
      : ["Chưa có kết quả P01-core cho từng máy ảnh."]),
    "",
  ].join("\n");
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [flag, report, ...extra] = process.argv.slice(2);
  if (extra.length || (flag && !["--check", "--write"].includes(flag))) {
    throw new Error("Cách dùng: node tools/camera-matrix/generate.mjs [--check|--write] [passed-cameras.json]");
  }
  const markdown = renderMatrix(report ? JSON.parse(readFileSync(report, "utf8")) : []);
  if (flag === "--check") {
    if (readFileSync(output, "utf8") !== markdown) throw new Error("Bảng máy ảnh cần được sinh lại");
    console.log("Bảng máy ảnh đã cập nhật");
  } else {
    writeFileSync(output, markdown);
  }
}
