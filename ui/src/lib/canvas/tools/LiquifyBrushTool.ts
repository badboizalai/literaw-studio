// Cọ liquify tay + overlay sau warp trên CanvasToolHost (SPEC-R05 REQ-R05-16, REQ-R05-22).
// Dab ở toạ độ khung O chuẩn hoá theo cạnh dài; một lần kéo = một nét = một bước History.
import { commands, type LiquifyBrushToolDto, type LiquifyDabDto, type LiquifyOverlayDto } from "../../ipc/bindings";
import { unwrap } from "../../ipc/client";
import { drawLiquifyOverlay } from "../../panels/retouch/LandmarkOverlay.svelte";
import { invertMat3, mapViewToMask, type Mat3 } from "../maskOverlay";
import type { CanvasPointer, CanvasTool } from "./CanvasToolHost";

export interface LiquifyToolOptions {
  sessionId: string;
  size: { width: number; height: number };
  /** `undefined`: chỉ xem overlay. */
  brush(): LiquifyBrushToolDto | undefined;
  /** Bán kính theo cạnh dài, (0, 1]. */
  radius(): number;
  /** 1..100. */
  pressure(): number;
  overlay(): Pick<LiquifyOverlayDto, "controlPoints" | "ellipsePoints"> | undefined;
  onstroke(sizeWarning: boolean): void;
  onerror(cause: unknown): void;
  deactivate(): void;
}

const BATCH = 64;

export function createLiquifyTool(o: LiquifyToolOptions): CanvasTool {
  const long = Math.max(o.size.width, o.size.height, 1);
  let oToV: Mat3 | undefined;
  let vToO: Mat3 | null = null;
  let cursor: CanvasPointer | undefined;
  let stroke: { id: string | undefined; queue: CanvasPointer[]; last?: [number, number]; work: Promise<void> } | undefined;

  async function loadMap() {
    const map = await unwrap(commands.geomViewMap(o.sessionId));
    vToO = invertMat3(map.oToV);
    oToV = vToO ? (map.oToV as unknown as Mat3) : undefined;
  }
  void loadMap().catch(o.onerror);

  type Stroke = NonNullable<typeof stroke>;

  async function flush(current: Stroke) {
    while (current.id && current.queue.length) {
      const dabs: LiquifyDabDto[] = [];
      for (const point of current.queue.splice(0, BATCH)) {
        const mapped = vToO && mapViewToMask(vToO, point.u, point.v);
        if (!mapped) {
          current.last = undefined;
          continue;
        }
        const x = (mapped[0] * o.size.width) / long;
        const y = (mapped[1] * o.size.height) / long;
        dabs.push({ x, y, dx: x - (current.last?.[0] ?? x), dy: y - (current.last?.[1] ?? y) });
        current.last = [x, y];
      }
      if (dabs.length) await unwrap(commands.retLiquifyBrushAppend(current.id, dabs));
    }
  }

  function chain(current: Stroke, run: () => Promise<void>) {
    current.work = current.work.then(run).catch(o.onerror);
  }

  function add(p: CanvasPointer) {
    cursor = p;
    if (!stroke) return;
    const current = stroke;
    current.queue.push(p);
    // Một lượt flush cho mỗi lần hàng đợi hết rỗng: các điểm đến trong lúc chờ IPC gộp thành một lô.
    if (current.queue.length === 1) chain(current, () => flush(current));
  }

  return {
    id: "liquify",
    toolKey: "retouch.liquify.push_brush",
    cursor: "crosshair",
    onPointerDown(p) {
      const brush = o.brush();
      if (!brush) return;
      const current: Stroke = { id: undefined, queue: [], work: Promise.resolve() };
      stroke = current;
      chain(current, async () => {
        await loadMap();
        current.id = (await unwrap(commands.retLiquifyBrushBegin(o.sessionId, brush, o.radius(), o.pressure()))).strokeId;
      });
      add(p);
    },
    onPointerMove: add,
    onPointerUp() {
      const current = stroke;
      if (!current) return;
      stroke = undefined;
      chain(current, async () => {
        await flush(current);
        if (current.id) o.onstroke((await unwrap(commands.retLiquifyBrushEnd(current.id))).sizeWarning);
      });
    },
    onPointerCancel() {
      const current = stroke;
      if (!current) return;
      stroke = undefined;
      current.queue.length = 0;
      chain(current, async () => {
        if (current.id) await unwrap(commands.retLiquifyBrushCancel(current.id));
      });
    },
    onKey: () => false,
    draw(ctx, toCss) {
      const map = oToV;
      if (!map) return;
      const view = (x: number, y: number) => toCss(
        (map[0] * x + map[1] * y + map[2]) / (map[6] * x + map[7] * y + map[8]),
        (map[3] * x + map[4] * y + map[5]) / (map[6] * x + map[7] * y + map[8]),
      );
      ctx.save();
      const overlay = o.overlay();
      if (overlay) drawLiquifyOverlay(ctx, overlay, view);
      const at = cursor && vToO && mapViewToMask(vToO, cursor.u, cursor.v);
      if (at && o.brush()) {
        const [x, y] = view(...at);
        const [ex, ey] = view(at[0] + (o.radius() * long) / o.size.width, at[1]);
        ctx.strokeStyle = "white";
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.arc(x, y, Math.hypot(ex - x, ey - y), 0, Math.PI * 2);
        ctx.stroke();
      }
      ctx.restore();
    },
    deactivate() {
      this.onPointerCancel?.();
      o.deactivate();
    },
  };
}
