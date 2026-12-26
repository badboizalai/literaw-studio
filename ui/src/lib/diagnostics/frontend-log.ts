import { ports } from "../i18n";
import { commands, type FrontendLevel } from "../ipc/bindings";

// The core enforces the real 4 KB record and 20/min limits (REQ-F06-15); this only bounds the IPC payload.
const MAX = 4096;

function send(level: FrontendLevel, message: string, stack?: string) {
  // Never let a failure here raise another unhandled rejection.
  void commands
    .appLogFrontend(level, message.slice(0, MAX), stack?.slice(0, MAX) ?? null)
    .catch(() => {});
}

export function installFrontendLog(target: EventTarget = window) {
  target.addEventListener("error", (e) => {
    const { message, error } = e as ErrorEvent;
    send("error", message, error instanceof Error ? error.stack : undefined);
  });
  target.addEventListener("unhandledrejection", (e) => {
    const { reason } = e as PromiseRejectionEvent;
    if (reason instanceof Error) send("error", reason.message, reason.stack);
    else send("error", String(reason));
  });
  const report = ports.report;
  ports.report = (key, locale) => {
    report(key, locale);
    send("warn", `i18n: missing key ${key} (${locale})`);
  };
}
