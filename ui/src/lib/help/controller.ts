// Pure tooltip state machine (plan §2.6). No DOM; timers go through setTimeout so tests use fake timers.
export type HelpMode = "on" | "shift" | "off";
export type HelpPhase = "idle" | "pending1" | "l1" | "l2";
export interface HelpState {
  phase: HelpPhase;
  key: string | null;
}
export interface HelpOptions {
  mode?: HelpMode;
  delayMs?: number;
  longMs?: number;
  warmupMs?: number;
  longPressMs?: number;
  bridgeMs?: number;
  now?: () => number;
  onChange?: (s: HelpState) => void;
  onOpenGuide?: (key: string) => void;
}

export function createHelpController(opts: HelpOptions = {}) {
  const o = { longMs: 1200, warmupMs: 600, longPressMs: 500, bridgeMs: 100, now: () => Date.now(), ...opts };
  let mode: HelpMode = o.mode ?? "on";
  let delay = o.delayMs ?? 400;
  let state: HelpState = { phase: "idle", key: null };
  let hover: string | null = null;
  let focused: string | null = null;
  let dragging = false;
  let menuOpen = false;
  let lastClose = -Infinity;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pressTimer: ReturnType<typeof setTimeout> | undefined;
  let inTooltip = false;

  const clear = () => {
    clearTimeout(timer);
    timer = undefined;
  };
  const set = (phase: HelpPhase, key: string | null) => {
    state = { phase, key };
    o.onChange?.(state);
  };
  const suppressed = () => dragging || menuOpen;
  const close = () => {
    clear();
    inTooltip = false;
    if (state.phase === "l1" || state.phase === "l2") lastClose = o.now();
    if (state.phase !== "idle") set("idle", null);
  };
  const showL2 = (key: string) => {
    clear();
    set("l2", key);
  };
  const showL1 = (key: string) => {
    clear();
    set("l1", key);
    timer = setTimeout(() => showL2(key), o.longMs);
  };
  const openGuide = () => {
    if (state.phase !== "l2" || !state.key) return;
    const key = state.key;
    close();
    o.onOpenGuide?.(key);
  };
  const begin = (key: string) => {
    if (suppressed() || mode !== "on") return;
    if (state.key === key && state.phase !== "idle") return;
    if (state.phase !== "idle") close();
    if (delay === 0 || o.now() - lastClose <= o.warmupMs) return showL1(key);
    set("pending1", key);
    timer = setTimeout(() => showL1(key), delay);
  };
  const leave = (key: string) => {
    if (state.key !== key) return;
    if (state.phase === "l2" && !inTooltip) {
      clear();
      timer = setTimeout(close, o.bridgeMs); // bridge: pointer may be travelling to the tooltip
    } else if (state.phase !== "l2") close();
  };

  return {
    get state() {
      return state;
    },
    pointerEnter(key: string) {
      hover = key;
      begin(key);
    },
    pointerLeave(key: string) {
      if (hover === key) hover = null;
      leave(key);
    },
    focus(key: string) {
      focused = key;
      begin(key);
    },
    blur(key: string) {
      if (focused === key) focused = null;
      if (state.key === key && !inTooltip) close();
    },
    tooltipEnter() {
      if (state.phase !== "l2") return;
      inTooltip = true;
      clear();
    },
    tooltipLeave() {
      if (!inTooltip) return;
      inTooltip = false;
      if (state.phase === "l2" && hover !== state.key) timer = setTimeout(close, o.bridgeMs);
    },
    keyDown(k: "Shift" | "F1" | "Escape") {
      if (suppressed() && k !== "Escape") return;
      if (k === "Escape") return close();
      const key = state.key ?? hover ?? focused;
      if (!key) return;
      // DEC-101: second F1 while L2 is showing opens the guide (tier 3).
      if (k === "F1") return state.phase === "l2" ? openGuide() : showL2(key);
      if (mode === "off") return;
      if (state.phase === "l1" || state.phase === "pending1" || mode === "on") showL2(key);
      else showL1(key); // mode=shift, nothing shown yet
    },
    iconClick: showL2,
    pressStart(key: string) {
      if (suppressed() || mode === "off") return;
      clearTimeout(pressTimer);
      pressTimer = setTimeout(() => showL1(key), o.longPressMs);
    },
    pressEnd() {
      clearTimeout(pressTimer);
    },
    openGuide,
    close,
    setDragging(v: boolean) {
      dragging = v;
      if (v) close();
    },
    setMenuOpen(v: boolean) {
      menuOpen = v;
      if (v) close();
    },
    setDelay(ms: number) {
      delay = ms;
    },
    setMode(m: HelpMode) {
      mode = m;
      if (m !== "on" && state.phase === "pending1") close();
      if (m === "off" && state.phase === "l1") close();
    },
  };
}
export type HelpController = ReturnType<typeof createHelpController>;
