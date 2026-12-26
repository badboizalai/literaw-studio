<script lang="ts">
  import { tick } from "svelte";
  import { help } from "../help/help.action";
  import { effectiveShortcuts, type LiveShortcutRegistry } from "../help/HelpTipBody.svelte";
  import { locale, t } from "../i18n";
  import type { PanelRegistry, UiLevel } from "../shell/registry/panels";
  import { loadTrySession, resolveTry, type TrySession } from "./tryResolver";
  import { restoreOffset, type createGuideNav } from "./guideNav.svelte";
  import type { GuideRef } from "./moduleAnchors";
  import { applyRecipe, loadRecipe, loadRecipeSession, resolveRecipe, type Recipe, type RecipeSession } from "./recipe";

  let { entry, onopen, registry, level, ontry, shortcuts }: {
    entry: NonNullable<ReturnType<typeof createGuideNav>["current"]>;
    onopen: (ref: GuideRef) => void;
    registry: PanelRegistry;
    level: UiLevel;
    ontry: (session: TrySession, panelId: string, key: string) => void;
    shortcuts?: LiveShortcutRegistry;
  } = $props();
  let article: HTMLElement;
  let session = $state.raw<TrySession>();
  let buttons = $state.raw<HTMLButtonElement[]>([]);

  $effect(() => {
    const html = entry.html;
    session = undefined;
    let cancelled = false;
    void tick().then(async () => {
      if (cancelled) return;
      buttons = [...article.querySelectorAll<HTMLButtonElement>("button[data-guide-try]")];
      if (html && buttons.length) {
        const current = await loadTrySession().catch(() => undefined);
        if (!cancelled) session = current;
      }
    });
    return () => { cancelled = true; };
  });

  $effect(() => {
    const cleanup = buttons.map((button) => {
      const key = button.dataset.guideTry ?? "";
      const resolution = resolveTry(key, session, registry, level);
      const reason = "reason" in resolution ? resolution.reason : undefined;
      button.textContent = t("common.guide.try_action", { tool: t(`${key}.label`) });
      button.dataset.helpKey = "common.guide.try";
      button.setAttribute("aria-disabled", String(Boolean(reason)));
      button.title = reason ? t(reason) : "";
      const action = help(button, { key: "common.guide.try", disabledReasonKey: reason });
      return () => action.destroy();
    });
    return () => cleanup.forEach((destroy) => destroy());
  });

  type Card = { section: HTMLElement; recipe?: Recipe };
  let cards = $state.raw<Card[]>([]);
  let recipeSession = $state.raw<RecipeSession>();
  let applying = false;

  $effect(() => {
    void entry.html;
    cards = [];
    recipeSession = undefined;
    let cancelled = false;
    void tick().then(async () => {
      if (cancelled) return;
      const sections = [...article.querySelectorAll<HTMLElement>("section[data-guide-recipe]")];
      if (!sections.length) return;
      const [current, loaded] = await Promise.all([
        loadRecipeSession().catch(() => undefined),
        Promise.all(sections.map(async (section) => ({
          section,
          recipe: await loadRecipe(section.dataset.guideRecipe ?? "").catch(() => undefined),
        }))),
      ]);
      if (cancelled) return;
      recipeSession = current;
      cards = loaded;
    });
    return () => { cancelled = true; };
  });

  // The Markdown text stays as the description; values come from the patch and ParamMeta.
  $effect(() => {
    const cleanup = cards.map(({ section, recipe }) => {
      const state = resolveRecipe(recipe, recipeSession, locale.current);
      const reason = "reason" in state ? state.reason : undefined;
      const box = document.createElement("div");
      if (recipe) {
        const title = box.appendChild(document.createElement("strong"));
        title.textContent = t("common.guide.recipe_title", { name: t(recipe.nameKey) });
      }
      if ("lines" in state) {
        const list = box.appendChild(document.createElement("ul"));
        for (const line of state.lines) list.appendChild(document.createElement("li")).textContent = line;
      }
      const button = box.appendChild(document.createElement("button"));
      button.type = "button";
      button.textContent = t("common.guide.apply_recipe.label");
      button.dataset.helpKey = "common.guide.apply_recipe";
      button.setAttribute("aria-disabled", String(Boolean(reason)));
      button.title = reason ? t(reason) : "";
      button.onclick = () => {
        if (reason || !recipe || applying) return;
        applying = true;
        void applyRecipe(recipe, locale.current).finally(() => { applying = false; });
      };
      section.append(box);
      const action = help(button, { key: "common.guide.apply_recipe", disabledReasonKey: reason });
      return () => { action.destroy(); box.remove(); };
    });
    return () => cleanup.forEach((destroy) => destroy());
  });

  let shortcutHosts = $state.raw<HTMLElement[]>([]);
  let shortcutVersion = $state(0);

  $effect(() => {
    void entry.html;
    shortcutHosts = [];
    let cancelled = false;
    void tick().then(() => {
      if (cancelled) return;
      shortcutHosts = [...article.querySelectorAll<HTMLElement>("div[data-guide-shortcuts]")];
    });
    return () => { cancelled = true; };
  });

  const shortcutRegistry = $derived(shortcuts ?? effectiveShortcuts.registry);

  $effect(() => {
    const reg = shortcutRegistry;
    if (!reg) return;
    return reg.onChange(() => { shortcutVersion += 1; });
  });

  $effect(() => {
    void shortcutVersion;
    const reg = shortcutRegistry;
    const currentLocale = locale.current;
    if (!reg || !shortcutHosts.length) return;
    const listed = reg.list(currentLocale);
    const colAction = t("common.menu.tools");
    const colKey = t("common.tooltip.shortcut");
    const tables = shortcutHosts.map((host) => {
      const scope = host.dataset.guideShortcuts ?? "";
      const rows = listed.filter((item) => item.scope === scope);
      const table = document.createElement("table");
      const thead = table.appendChild(document.createElement("thead"));
      const headRow = thead.appendChild(document.createElement("tr"));
      for (const heading of [colAction, colKey]) {
        const th = headRow.appendChild(document.createElement("th"));
        th.scope = "col";
        th.textContent = heading;
      }
      const tbody = table.appendChild(document.createElement("tbody"));
      for (const row of rows) {
        const tr = tbody.appendChild(document.createElement("tr"));
        tr.dataset.action = row.actionId;
        const th = tr.appendChild(document.createElement("th"));
        th.scope = "row";
        th.textContent = row.label;
        const td = tr.appendChild(document.createElement("td"));
        const kbd = td.appendChild(document.createElement("kbd"));
        kbd.textContent = row.keys.join(" / ");
      }
      host.append(table);
      return table;
    });
    return () => tables.forEach((table) => table.remove());
  });

  $effect(() => {
    const anchor = entry.ref.split("#")[1];
    let cancelled = false;
    void tick().then(() => {
      if (cancelled) return;
      const heading = anchor
        ? article.querySelector<HTMLElement>(`[id="${anchor}"]`)
        : article.querySelector<HTMLElement>("h1, h2, h3");
      if (heading) {
        heading.tabIndex = -1;
        heading.scrollIntoView?.({ block: "start" });
        heading.focus({ preventScroll: true });
        if (entry.offsetRatio) restoreOffset(heading.id, entry.offsetRatio);
      }
    });
    return () => { cancelled = true; };
  });

  function onclick(event: MouseEvent) {
    const target = event.target as Element;
    const key = target.closest<HTMLButtonElement>("button[data-guide-try]")?.dataset.guideTry;
    if (key) {
      const resolution = resolveTry(key, session, registry, level);
      if (session && "panelId" in resolution) ontry(session, resolution.panelId, key);
      return;
    }
    const href = target.closest("a")?.getAttribute("href");
    if (!href) return;
    event.preventDefault();
    const [file] = entry.ref.split("#");
    const ref = href.startsWith("#") ? file + href : href.replace(/^guide:(?:\/\/)?/, "");
    if (/^\d{2}-[a-z0-9-]+(?:#[a-z0-9-]+)?$/.test(ref)) {
      onopen((ref.includes("#") ? ref : `${ref}#`) as GuideRef);
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions (Delegates keyboard and pointer activation of native links and buttons.) -->
<article lang={entry.shownLocale} bind:this={article} {onclick}>
  <!-- eslint-disable-next-line svelte/no-at-html-tags -- Guide HTML is sanitized and checked against an allowlist at build time. -->
  {@html entry.html}
</article>

<style>
  article { overflow-wrap: anywhere; }
  article :global(img) { max-width: 100%; height: auto; }
  article :global(pre) { overflow: auto; }
  article :global(button[aria-disabled="true"]) { cursor: not-allowed; }
  article :global(section[data-guide-recipe]) { border-inline-start: 3px solid var(--accent); padding-inline-start: 0.75rem; }
  :global(.guide-try-highlight) {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
</style>
