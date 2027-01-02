function nearestRank(samples, fraction) {
  if (!samples.length || samples.some((n) => !Number.isFinite(n) || n < 0))
    throw new Error("Expected finite, nonnegative samples");
  const sorted = [...samples].sort((a, b) => a - b);
  return sorted[Math.ceil(sorted.length * fraction) - 1];
}

export const p95 = (samples) => nearestRank(samples, 0.95);

export function presentFps(csv, pid, swapChain) {
  const [header, ...rows] = csv.trim().replace(/^\uFEFF/, "").split(/\r?\n/);
  const fields = header.split(",");
  const columns = ["ProcessID", "SwapChainAddress", "Dropped", "MsBetweenDisplayChange"];
  const [process, chain, dropped, duration] = columns.map((field) => fields.indexOf(field));
  if ([process, chain, dropped, duration].includes(-1))
    throw new Error("Expected a PresentMon v1 CSV with display tracking");
  const intervals = [];
  let drops = 0;
  for (const row of rows) {
    const cells = row.split(",");
    if (Number(cells[process]) !== pid || cells[chain]?.toLowerCase() !== swapChain.toLowerCase()) continue;
    if (cells[dropped] === "1") drops++;
    const ms = Number(cells[duration]);
    if (cells[dropped] === "0" && Number.isFinite(ms) && ms > 0) intervals.push(ms);
  }
  if (!intervals.length) throw new Error("No display intervals for the selected swap chain");
  return { samples: intervals.length, dropped: drops, fpsP5: nearestRank(intervals.map((ms) => 1000 / ms), 0.05) };
}

export function surfaceUiP95(frames) {
  const qualifying = new Map();
  for (const frame of frames) {
    if (Math.abs(frame.width / 2560 - 1) <= 0.1 && Math.abs(frame.height / 1440 - 1) <= 0.1)
      qualifying.set(frame.gen, frame.uiMs);
  }
  if (qualifying.size < 300) throw new Error(`Need 300 distinct fit-screen draws (~2560×1440); got ${qualifying.size}`);
  return p95([...qualifying.values()]);
}

export function ledgerDelta(baseline, during) {
  const samples = [baseline, ...during].map((sample) => sample?.vramUsedMb);
  if (!during.length || samples.some((n) => !Number.isInteger(n) || n < 0))
    throw new Error("Expected baseline and Before VRAM snapshots in MiB");
  return Math.max(...samples.slice(1)) - samples[0];
}

export function firstTileMs(draws, sessionId, afterGen, zoomAt) {
  const first = draws.find((f) => f.sessionId === sessionId && f.variant !== "before" &&
    f.gen > afterGen && f.drawnAt >= zoomAt && f.level === 0 && f.roi);
  return first ? first.drawnAt - zoomAt : null;
}
