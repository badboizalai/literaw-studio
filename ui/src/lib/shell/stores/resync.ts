// Session restore & webview reload resync (SPEC-U01 REQ-U01-24, REQ-U01-25).
import {
  commands,
  type AppState,
  type GetParamsResp,
  type ImageSummary_Serialize,
  type JobBrief,
  type SessionBrief,
} from "../../ipc/bindings";
import { unwrap } from "../../ipc/client";

export type ModuleId = "library" | "edit" | "retouch" | "effects" | "export";
export type UiLevel = "oneclick" | "basic" | "advanced";

export interface SessionFlagData {
  clean_exit: boolean;
  open_images: string[];
  module?: ModuleId;
}

export interface RestoreItem {
  imageId: string;
  basename: string;
}

export interface PendingRestore {
  items: RestoreItem[];
  module: ModuleId;
}

export interface UiSnapshot {
  module: ModuleId;
  level: UiLevel;
  activeSessionId?: string | null;
}

export interface ResyncResult {
  module: ModuleId;
  level: UiLevel;
  activeSessionId: string | null;
  openSessions: SessionBrief[];
  runningJobs: JobBrief[];
  safeMode: boolean;
  paramsBySession: Record<string, GetParamsResp>;
}

const SNAPSHOT_KEY = "literaw:shell:reload-snapshot";
const VALID_MODULES = new Set<ModuleId>(["library", "edit", "retouch", "effects", "export"]);
const VALID_LEVELS = new Set<UiLevel>(["oneclick", "basic", "advanced"]);

type Result<T> = { status: "ok"; data: T } | { status: "error"; error: unknown };

export interface RestoreDeps {
  getSummary?: (
    imageIds: string[],
  ) => Promise<Result<Pick<ImageSummary_Serialize, "imageId" | "filename">[]>>;
}

export interface ResyncDeps {
  appGetState?: () => Promise<Result<AppState>>;
  devGetParams?: (sessionId: string) => Promise<Result<GetParamsResp>>;
  fallback?: Partial<UiSnapshot>;
}

/** Extracts the basename, stripping both POSIX and Windows directory prefixes (AC-U01-19). */
export function toBasename(pathOrName: string): string {
  const parts = pathOrName.split(/[/\\]/);
  return parts[parts.length - 1] ?? pathOrName;
}

/**
 * Checks if the previous run ended uncleanly with open images and resolves their basenames
 * through `lib_get_summary` (U02) so full paths are never stored or displayed.
 */
export async function checkPendingRestore(
  flag: SessionFlagData | null | undefined,
  deps: RestoreDeps = {},
  crashPending = false,
): Promise<PendingRestore | null> {
  if (!flag || flag.open_images.length === 0) return null;
  if (flag.clean_exit && !crashPending) return null;

  const getSummary = deps.getSummary ?? ((ids: string[]) => commands.libGetSummary(ids));
  const summaries = await unwrap(getSummary(flag.open_images));
  const byId = new Map(summaries.map((s) => [s.imageId, toBasename(s.filename)]));

  const items: RestoreItem[] = [];
  for (const imageId of flag.open_images) {
    const basename = byId.get(imageId);
    if (basename) items.push({ imageId, basename });
  }
  if (items.length === 0) return null;

  const module = flag.module && VALID_MODULES.has(flag.module) ? flag.module : "edit";
  return { items, module };
}

/** Persists minimal UI state in sessionStorage so a webview reload keeps module and level. */
export function saveUiSnapshot(snapshot: UiSnapshot): void {
  try {
    sessionStorage.setItem(SNAPSHOT_KEY, JSON.stringify(snapshot));
  } catch {
    // sessionStorage unavailable (e.g. restricted environment); ignore.
  }
}

export function loadUiSnapshot(): Partial<UiSnapshot> {
  try {
    const raw = sessionStorage.getItem(SNAPSHOT_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    const out: Partial<UiSnapshot> = {};
    if (typeof parsed.module === "string" && VALID_MODULES.has(parsed.module as ModuleId)) {
      out.module = parsed.module as ModuleId;
    }
    if (typeof parsed.level === "string" && VALID_LEVELS.has(parsed.level as UiLevel)) {
      out.level = parsed.level as UiLevel;
    }
    if (typeof parsed.activeSessionId === "string" || parsed.activeSessionId === null) {
      out.activeSessionId = parsed.activeSessionId;
    }
    return out;
  } catch {
    return {};
  }
}

export function clearUiSnapshot(): void {
  try {
    sessionStorage.removeItem(SNAPSHOT_KEY);
  } catch {
    // ignore
  }
}

/**
 * Re-synchronizes the shell with the running core after a webview reload (REQ-U01-25, AC-U01-20).
 * Reads open sessions and running jobs from `app_get_state` and fetches current params for each
 * open session so no edits are lost.
 */
export async function resyncAfterReload(deps: ResyncDeps = {}): Promise<ResyncResult> {
  const appGetState = deps.appGetState ?? (() => commands.appGetState());
  const devGetParams = deps.devGetParams ?? ((id: string) => commands.devGetParams(id));

  const state = await unwrap(appGetState());
  const stored = { ...deps.fallback, ...loadUiSnapshot() };

  const paramsBySession: Record<string, GetParamsResp> = {};
  await Promise.all(
    state.openSessions.map(async (session) => {
      paramsBySession[session.sessionId] = await unwrap(devGetParams(session.sessionId));
    }),
  );

  const savedActive = stored.activeSessionId ?? null;
  const activeSessionId =
    savedActive && state.openSessions.some((s) => s.sessionId === savedActive)
      ? savedActive
      : (state.openSessions[0]?.sessionId ?? null);

  const module: ModuleId =
    stored.module ?? (state.openSessions.length > 0 ? "edit" : "library");
  const level: UiLevel = stored.level ?? "basic";

  return {
    module,
    level,
    activeSessionId,
    openSessions: state.openSessions,
    runningJobs: state.runningJobs,
    safeMode: state.safeMode,
    paramsBySession,
  };
}
