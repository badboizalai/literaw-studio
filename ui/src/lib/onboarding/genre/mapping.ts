import type { UiLevel } from "../../shell/registry/panels";
import type { Genre } from "../types";
import mapping from "./genre-mapping.json";

export function mapGenres(genres: readonly Genre[]): {
  profiles: string[];
  suggestedLevel: UiLevel;
} {
  const choices = genres.map((genre) => mapping.genres[genre]);
  const levelIndex = Math.min(...choices.map(({ suggestedLevel }) =>
    mapping.levelOrder.indexOf(suggestedLevel)));
  const suggestedLevel = (mapping.levelOrder[levelIndex] ?? "basic") as UiLevel;

  const profiles = new Set<string>();
  const rounds = Math.max(0, ...choices.map((choice) => choice.profiles.length));
  for (let round = 0; round < rounds && profiles.size < 6; round++) {
    for (const choice of choices) {
      const profile = choice.profiles[round];
      if (profile !== undefined) profiles.add(profile);
      if (profiles.size === 6) break;
    }
  }

  return { profiles: [...profiles], suggestedLevel };
}
