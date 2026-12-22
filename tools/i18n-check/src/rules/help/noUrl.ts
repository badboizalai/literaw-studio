// HELP-NO-URL (SPEC-U05 REQ-U05-21): no network links in tooltip_* (allowlist is empty in the MVP).
import { flatten, type Diagnostic } from "../../check.ts";
import { diag, type Locales } from "./uiKey.ts";

export function helpNoUrl(locales: Locales): Diagnostic[] {
  return Object.values(locales).flatMap((doc) =>
    [...flatten(doc.tree)]
      .filter(([path, v]) => /(^|\.)tooltip_[a-z]+$/.test(path) && /https?:\/\/|www\./i.test(v))
      .map(([path]) => diag("HELP-NO-URL", "error", doc, path, "URL is not allowed in tooltip text")),
  );
}
