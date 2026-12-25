import { describe, expect, it } from "vitest";
import profiles from "../../../docs/06-research/context_profiles.json";
import contract from "../../../specs/features/SPEC-U07-onboarding/contracts/genre-mapping.json";
import mapping from "../../src/lib/onboarding/genre/genre-mapping.json";
import { mapGenres } from "../../src/lib/onboarding/genre/mapping";

// TC-UNIT-ONB-004
describe("mapGenres", () => {
  it("round-robins in selection order, skips duplicate profiles, and caps the result at six", () => {
    expect(mapGenres(["wedding", "yearbook", "portrait"])).toEqual({
      profiles: ["wedding", "graduation", "beauty_ad", "prewedding", "aodai", "fashion"],
      suggestedLevel: "oneclick",
    });
    expect(mapGenres(["studio", "portrait"])).toEqual({
      profiles: ["beauty_ad", "corporate", "fashion", "newborn", "mens", "aodai"],
      suggestedLevel: "basic",
    });
  });

  it("defaults to basic and preserves advanced as the sole suggestion", () => {
    expect(mapGenres([])).toEqual({ profiles: [], suggestedLevel: "basic" });
    expect(mapGenres(["studio"])).toEqual({
      profiles: ["beauty_ad", "corporate", "newborn", "aodai"], suggestedLevel: "advanced",
    });
  });

  it("ships the contract mapping and references only known context profiles", () => {
    expect(mapping).toEqual(contract);
    const ids = profiles.contexts.map(({ id }) => id);
    for (const { profiles: suggested } of Object.values(mapping.genres)) {
      for (const id of suggested) expect(ids).toContain(id);
    }
  });
});
