// TC-E2E-AIRT-003 (component half): About → AI models & licences (REQ-M02-21, AC-M02-13).
import { cleanup, render, screen } from "@testing-library/svelte";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it } from "vitest";
import vi from "../../../../locales/vi.json";
import { builtinSections } from "../settings/registry";
import ModelsLicenses from "./ModelsLicenses.svelte";

const text = vi.common.about.models;
const model = {
  id: "face_detector",
  task: "face_detect",
  version: "1.2.0",
  sizeBytes: 2 * 1024 * 1024,
  state: "ready",
  precision: ["fp32"],
  licenses: { code: "Apache-2.0", weights: "MIT", dataset: null },
  attribution: "Example © Someone, Apache License 2.0",
  bundled: true,
};

afterEach(() => {
  cleanup();
  clearMocks();
});

describe("models & licences", () => {
  it("lists id, version, size, state, the three licences and attribution", async () => {
    mockIPC((cmd) => (cmd === "ai_models_list" ? [model] : null));
    render(ModelsLicenses);
    const row = (await screen.findByText("face_detector")).closest("tr")!;
    const cells = [...row.cells].map((c) => c.textContent?.trim());
    expect(cells).toEqual(["face_detector", "1.2.0", "2 MB", text.state_ready, "Apache-2.0", "MIT", "—", model.attribution]);
    for (const head of [text.col_license_code, text.col_license_weights, text.col_license_dataset, text.attribution])
      expect(screen.getByRole("columnheader", { name: head })).toBeTruthy();
  });

  it("says so when no model ships", async () => {
    mockIPC(() => []);
    render(ModelsLicenses);
    expect(await screen.findByText(text.empty)).toBeTruthy();
  });

  it("is a Settings section", async () => {
    const about = builtinSections.find((s) => s.id === "about")!;
    expect((await about.component!()).default).toBe(ModelsLicenses);
  });
});
