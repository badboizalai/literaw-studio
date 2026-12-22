import { commands, type AppInfo, type AppState } from "./bindings";
import { apiCompatible, LiteRawError, UI_API_VERSION, unwrap, type VersionGate } from "./client";

/** First IPC calls of a (re)loaded webview: version check, then resync (REQ-F04-13, -15). */
export async function bootstrap(gate: VersionGate): Promise<{ info: AppInfo; state: AppState }> {
  const info = await unwrap(commands.appGetInfo());
  if (!apiCompatible(info.apiVersion)) {
    throw new LiteRawError({
      code: "E_API_VERSION",
      messageKey: "common.error.api_version",
      params: { uiVersion: UI_API_VERSION, coreVersion: info.apiVersion },
      severity: "fatal",
      recoverable: false,
    });
  }
  const state = await unwrap(commands.appGetState());
  for (const s of state.openSessions) gate.reset(s.sessionId, s.paramsVersion);
  return { info, state };
}
