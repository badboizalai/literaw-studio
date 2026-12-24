// Nhãn khung so sánh. Nằm dưới `common.` vì locale.schema.json chỉ cho tool-leaf ngoài `common` (như common.canvas.*).
import { t } from "../../i18n";
import type { CompareBase } from "./compareStore.svelte";

export const beforeLabel = (base: CompareBase) =>
  t(base === "pre_retouch" ? "common.compare.label.before_retouch" : "common.compare.label.before");
export const afterLabel = () => t("common.compare.label.after");
