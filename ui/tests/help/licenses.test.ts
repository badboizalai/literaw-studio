// TC-E2E-SBOM-001 / TC-PERF-SBOM-001 unit coverage for OpenSourceLicenses.svelte
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import OpenSourceLicenses from "../../src/lib/help/OpenSourceLicenses.svelte";
import { setLocale } from "../../src/lib/i18n";

const SAMPLE_NOTICES = {
  v: 1,
  app_version: "0.1.0",
  generated: "1970-01-01T00:00:00Z",
  components: [
    {
      name: "serde",
      version: "1.0.230",
      group: "library",
      spdx: "MIT OR Apache-2.0",
      copyright: "Copyright (c) Serde Developers",
      source_url: "https://github.com/serde-rs/serde",
    },
    {
      name: "LibRaw",
      version: "0.22.3",
      group: "dll",
      spdx: "LGPL-2.1-only",
      copyright: "Copyright (c) 2008-2025 LibRaw LLC",
      source_url: "https://www.libraw.org/",
      text_paths: ["texts/LGPL-2.1-only.txt"],
      note_key: "common.licenses.libraw_note",
    },
    {
      name: "lensfun-db",
      version: "0.3.4",
      group: "data",
      spdx: "CC-BY-SA-3.0",
      attribution: "Lensfun Database Contributors",
    },
    {
      name: "Inter",
      version: "4.0",
      group: "font",
      spdx: "OFL-1.1",
    },
    {
      name: "FaceLandmark",
      version: "1.0.0",
      group: "model",
      spdx: "Apache-2.0",
      model_id: "face_landmark",
      model_files: [{ name: "face_landmark.onnx", size: 1024 }],
      model_revoked: false,
      model_licenses: {
        code: "Apache-2.0",
        weights: "Apache-2.0",
        dataset: "CC-BY-4.0",
      },
    },
  ],
  licenses: {
    "MIT": "texts/MIT.txt",
    "Apache-2.0": "texts/Apache-2.0.txt",
    "LGPL-2.1-only": "texts/LGPL-2.1-only.txt",
    "CC-BY-SA-3.0": "texts/CC-BY-SA-3.0.txt",
    "OFL-1.1": "texts/OFL-1.1.txt",
  },
};

const LGPL_TEXT = "GNU LESSER GENERAL PUBLIC LICENSE\nVersion 2.1, February 1999\n";

let target: HTMLElement;
let instance: Record<string, unknown> | undefined;

async function settle() {
  for (let i = 0; i < 5; i++) await Promise.resolve();
  await new Promise((r) => setTimeout(r, 0));
  flushSync();
}

function mockFetch(responses: Record<string, { ok: boolean; status?: number; body: string }>) {
  return vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
    const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
    const hit = responses[url];
    if (!hit) {
      return new Response("Not Found", { status: 404 });
    }
    return new Response(hit.body, {
      status: hit.status ?? (hit.ok ? 200 : 500),
      headers: { "content-type": url.endsWith(".json") ? "application/json" : "text/plain" },
    });
  });
}

beforeEach(async () => {
  await setLocale("vi");
  target = document.body.appendChild(document.createElement("div"));
});

afterEach(() => {
  if (instance) unmount(instance);
  instance = undefined;
  document.body.innerHTML = "";
  vi.restoreAllMocks();
});

// TC-E2E-SBOM-001
describe("OpenSourceLicenses (offline license viewer)", () => {
  it("loads grouped components from same-origin notices.json and shows LibRaw note + LGPL text", async () => {
    const fetchSpy = mockFetch({
      "/licenses/notices.json": { ok: true, body: JSON.stringify(SAMPLE_NOTICES) },
      "/licenses/texts/LGPL-2.1-only.txt": { ok: true, body: LGPL_TEXT },
    });
    const onclose = vi.fn();
    instance = mount(OpenSourceLicenses, { target, props: { onclose } });
    await settle();

    expect(fetchSpy).toHaveBeenCalledWith("/licenses/notices.json");
    const headings = [...target.querySelectorAll("section h3")].map((el) => el.textContent?.trim());
    expect(headings).toEqual(["Thư viện", "Thư viện hệ thống (DLL)", "Dữ liệu", "Phông chữ", "Model AI"]);

    // Select LibRaw
    const librawBtn = [...target.querySelectorAll<HTMLButtonElement>("[data-component]")].find((b) =>
      b.textContent?.includes("LibRaw"),
    )!;
    expect(librawBtn).toBeTruthy();
    librawBtn.click();
    flushSync();

    // LibRaw note is shown in Vietnamese
    expect(target.textContent).toContain("libraw.dll");
    expect(target.textContent).toContain("LGPL-2.1-only");

    // Click View full license text
    const viewBtn = target.querySelector<HTMLButtonElement>("[data-view-license]")!;
    expect(viewBtn).toBeTruthy();
    viewBtn.click();
    await settle();

    expect(fetchSpy).toHaveBeenCalledWith("/licenses/texts/LGPL-2.1-only.txt");
    const pre = target.querySelector("pre");
    expect(pre?.textContent).toContain("GNU LESSER GENERAL PUBLIC LICENSE");

    // Switch locale to English: UI labels and LibRaw note update, license text stays original
    await setLocale("en");
    flushSync();
    expect(target.querySelector("h2")?.textContent?.trim()).toBe("Open-source licenses");
    expect(target.textContent).toContain("ABI-compatible build");
    expect(target.querySelector("pre")?.textContent).toContain("GNU LESSER GENERAL PUBLIC LICENSE");
  });

  it("displays 3-layer license info for AI models", async () => {
    mockFetch({
      "/licenses/notices.json": { ok: true, body: JSON.stringify(SAMPLE_NOTICES) },
    });
    instance = mount(OpenSourceLicenses, { target, props: { onclose: vi.fn() } });
    await settle();

    const modelBtn = [...target.querySelectorAll<HTMLButtonElement>("[data-component]")].find((b) =>
      b.textContent?.includes("FaceLandmark"),
    )!;
    modelBtn.click();
    flushSync();

    expect(target.textContent).toContain("Giấy phép mã");
    expect(target.textContent).toContain("Giấy phép trọng số");
    expect(target.textContent).toContain("Giấy phép dữ liệu");
    expect(target.textContent).toContain("CC-BY-4.0");
  });

  it("shows localized unavailable message when notices.json fails to load or parse", async () => {
    mockFetch({
      "/licenses/notices.json": { ok: false, status: 500, body: "boom" },
    });
    instance = mount(OpenSourceLicenses, { target, props: { onclose: vi.fn() } });
    await settle();

    expect(target.querySelector('[role="alert"]')?.textContent).toContain("Không thể tải dữ liệu giấy phép cục bộ.");
  });

  it("shows localized empty message when component list is empty", async () => {
    mockFetch({
      "/licenses/notices.json": {
        ok: true,
        body: JSON.stringify({ ...SAMPLE_NOTICES, components: [] }),
      },
    });
    instance = mount(OpenSourceLicenses, { target, props: { onclose: vi.fn() } });
    await settle();

    expect(target.textContent).toContain("Không có thành phần nào.");
  });

  it("closes on Escape and Close button", async () => {
    mockFetch({
      "/licenses/notices.json": { ok: true, body: JSON.stringify(SAMPLE_NOTICES) },
    });
    const onclose = vi.fn();
    instance = mount(OpenSourceLicenses, { target, props: { onclose } });
    await settle();

    const dialog = target.querySelector<HTMLElement>('[role="dialog"]')!;
    dialog.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(onclose).toHaveBeenCalledTimes(1);

    const closeBtn = target.querySelector<HTMLButtonElement>('[data-help-key="common.button.close"]')!;
    closeBtn.click();
    expect(onclose).toHaveBeenCalledTimes(2);
  });
});
