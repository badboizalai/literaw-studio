// TC-INT-FND-002 (UI smoke): App renders the placeholder label from locale JSON.
import { render, screen } from "@testing-library/svelte";
import { describe, expect, it } from "vitest";
import App from "../src/App.svelte";
import vi from "../../locales/vi.json";

describe("App", () => {
  it("TC-INT-FND-002 renders placeholder label from vi locale", () => {
    render(App);
    expect(screen.getByRole("heading").textContent).toBe(vi.common.shell.placeholder.label);
  });
});
