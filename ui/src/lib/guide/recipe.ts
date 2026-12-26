// Guide recipes (SPEC-U06 REQ-U06-15..17, plan §2.5).
import { controlFactory } from "../develop/controls/ControlFactory";
import { formatNumeric } from "../develop/controls/numeric";
import { t } from "../i18n";
import { commands, type ParamMeta, type SourceKind } from "../ipc/bindings";
import { normalizeError, LiteRawError, unwrap } from "../ipc/client";
import { showIpcError } from "../shell/hosts/showIpcError";
import { toasts } from "../shell/hosts/ToastHost.svelte";
import { loadTrySession } from "./tryResolver";

export type Recipe = {
  id: string;
  nameKey: string;
  sourceKinds: SourceKind[];
  patch: Record<string, unknown>;
};
export type RecipeSession = { id: string; catalog: ParamMeta[]; sourceKind: SourceKind };
export type RecipeState =
  | { lines: string[] }
  | { reason: "common.guide.recipe_needs_image" | "common.guide.recipe_invalid" };

export async function loadRecipe(id: string): Promise<Recipe | undefined> {
  const response = await fetch(`/guide/recipes/${id}.json`);
  return response.ok ? ((await response.json()) as Recipe) : undefined;
}

export async function loadRecipeSession(): Promise<RecipeSession | undefined> {
  const session = await loadTrySession();
  if (session) return { ...session, sourceKind: (await unwrap(commands.devGetParams(session.id))).sourceKind };
}

function leaves(patch: object, prefix = ""): [string, unknown][] {
  return Object.entries(patch).flatMap(([key, value]) =>
    value !== null && typeof value === "object" && !Array.isArray(value)
      ? leaves(value, `${prefix}/${key}`)
      : [[`${prefix}/${key}`, value]],
  );
}

/** Checks the recipe against the open session's catalog and formats one line per parameter. */
export function resolveRecipe(recipe: Recipe | undefined, session: RecipeSession | undefined, locale: string): RecipeState {
  if (!session) return { reason: "common.guide.recipe_needs_image" };
  const invalid = { reason: "common.guide.recipe_invalid" } as const;
  if (!recipe?.sourceKinds.includes(session.sourceKind)) return invalid;
  const lines: string[] = [];
  for (const [path, value] of leaves(recipe.patch)) {
    const meta = session.catalog.find((entry) => entry.path === path);
    if (!meta || typeof value !== typeof meta.default) return invalid;
    let text = String(value);
    if (typeof value === "number") {
      if (meta.min == null || meta.max == null || value < meta.min || value > meta.max) return invalid;
      const sign = meta.neutral === 0 && value > 0 ? "+" : "";
      text = sign + formatNumeric(value, controlFactory.describe(meta), locale);
    }
    lines.push(`${meta.i18n ? t(`${meta.i18n}.label`) : path} ${text}`);
  }
  return { lines };
}

/** One `dev_set_params`, so one History step. The session is re-read: the page may be older than it. */
export async function applyRecipe(recipe: Recipe, locale: string): Promise<void> {
  try {
    const session = await loadRecipeSession();
    const state = resolveRecipe(recipe, session, locale);
    if (!session || "reason" in state) {
      toasts.show({ messageKey: "reason" in state ? state.reason : "common.guide.recipe_invalid", severity: "warning" });
      return;
    }
    await unwrap(commands.devSetParams(session.id, recipe.patch as never, recipe.nameKey, null));
    toasts.show({
      messageKey: "common.guide.recipe_applied",
      params: { name: t(recipe.nameKey) },
      severity: "info",
      undo: () => void unwrap(commands.devUndo(session.id)).catch(report),
    });
  } catch (error) {
    report(error);
  }
}

function report(error: unknown) {
  showIpcError(error instanceof LiteRawError ? error.ipc : normalizeError(error));
}
