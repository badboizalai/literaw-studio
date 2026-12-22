// IpcError (SPEC-F04) -> UI (REQ-U01-20). `detail` is deliberately not part of the input.
import type { Params } from "../../i18n";
import { dialogs } from "./DialogHost.svelte";
import { toasts, type ToastSpec } from "./ToastHost.svelte";

export function showIpcError(e: {
  code: string;
  messageKey: string;
  params?: Params | null;
  severity: ToastSpec["severity"];
}): void {
  const params = e.params ?? undefined;
  if (e.severity !== "fatal") return toasts.show({ messageKey: e.messageKey, params, severity: e.severity });
  void dialogs.confirm({
    titleKey: "common.app.name",
    bodyKey: e.messageKey,
    params,
    primaryKey: "common.button.close",
  });
}
