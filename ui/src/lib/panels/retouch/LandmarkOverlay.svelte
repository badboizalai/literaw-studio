<script module lang="ts">
  import { parseHeader } from "../../ipc/frames";

  const LANDMARKS = 5;
  const POINTS = 478;
  const POINT_FIELDS = 3;
  const FACE_BYTES = 12 + POINTS * POINT_FIELDS * 4;

  export interface LandmarkViewport {
    width: number;
    height: number;
    dpr: number;
    /** Maps normalized analysis-space coordinates to CSS pixels in this viewport. */
    toCss(x: number, y: number): readonly [number, number];
  }

  export function decodeLandmarks(buffer: ArrayBuffer): Map<string, Float32Array> | null {
    const frame = parseHeader(buffer);
    if (!frame || frame.kind !== LANDMARKS || frame.body.byteLength < 4) return null;
    const { body } = frame;
    const count = body.getUint16(0, true);
    if (body.byteLength !== 4 + count * FACE_BYTES) return null;

    // eslint-disable-next-line svelte/prefer-svelte-reactivity -- the decoder returns a plain data snapshot
    const faces = new Map<string, Float32Array>();
    for (let offset = 4; offset < body.byteLength; offset += FACE_BYTES) {
      const id = body.getBigUint64(offset, true).toString(16).padStart(16, "0");
      if (faces.has(id) || body.getUint16(offset + 8, true) !== POINTS) return null;
      const points = new Float32Array(POINTS * POINT_FIELDS);
      for (let i = 0; i < points.length; i++) {
        const value = body.getFloat32(offset + 12 + i * 4, true);
        if (!Number.isFinite(value)) return null;
        points[i] = value;
      }
      faces.set(id, points);
    }
    return faces;
  }

  type Points = readonly (readonly (number | null)[])[];

  /** SPEC-R05 REQ-R05-22: post-warp control points and influence ellipse of the selected face. */
  export function drawLiquifyOverlay(
    ctx: CanvasRenderingContext2D,
    overlay: { controlPoints: Points; ellipsePoints: Points },
    toCss: (u: number, v: number) => readonly [number, number],
  ) {
    const css = (points: Points) => points.flatMap(([u, v]) =>
      typeof u === "number" && typeof v === "number" ? [toCss(u, v)] : []);
    const [first, ...rest] = css(overlay.ellipsePoints);
    if (first) {
      ctx.beginPath();
      ctx.moveTo(...first);
      for (const point of rest) ctx.lineTo(...point);
      ctx.closePath();
      ctx.strokeStyle = "#000";
      ctx.lineWidth = 3;
      ctx.stroke();
      ctx.strokeStyle = "#fff";
      ctx.lineWidth = 1;
      ctx.stroke();
    }
    for (const [x, y] of css(overlay.controlPoints)) {
      ctx.fillStyle = "#000";
      ctx.fillRect(x - 3, y - 3, 6, 6);
      ctx.fillStyle = "#fff";
      ctx.fillRect(x - 2, y - 2, 4, 4);
    }
  }

  // MediaPipe (Apache-2.0), from literaw-ai/src/face/regions.rs.
  const CONTOURS = [
    [10, 109, 67, 103, 54, 21, 162, 127, 234, 93, 132, 58, 172, 136, 150, 149, 176, 148,
      152, 377, 400, 378, 379, 365, 397, 288, 361, 323, 454, 356, 389, 251, 284, 332, 297, 338],
    [249, 263, 466, 388, 387, 386, 385, 384, 398, 362, 382, 381, 380, 374, 373, 390],
    [7, 33, 246, 161, 160, 159, 158, 157, 173, 133, 155, 154, 153, 145, 144, 163],
    [0, 37, 39, 40, 185, 61, 146, 91, 181, 84, 17, 314, 405, 321, 375, 291, 409, 270, 269, 267],
  ];
</script>

<script lang="ts">
  import { Channel } from "@tauri-apps/api/core";
  import { t } from "../../i18n";
  import { commands } from "../../ipc/bindings";
  import { normalizeError, unwrap } from "../../ipc/client";

  let { sessionId, faceIds, enabled, viewport }: {
    sessionId: string;
    faceIds: string[];
    enabled: boolean;
    viewport: LandmarkViewport;
  } = $props();

  let canvas = $state<HTMLCanvasElement>();
  let faces = $state.raw(new Map<string, Float32Array>());
  let error = $state.raw<ReturnType<typeof normalizeError>>();

  $effect(() => {
    faces = new Map();
    error = undefined;
    if (!enabled || !faceIds.length) return;
    const ids = [...faceIds];
    const requested = new Set(ids);
    // eslint-disable-next-line svelte/prefer-svelte-reactivity -- each Channel publishes its own snapshots
    const received = new Map<string, Float32Array>();
    let current = true;
    const channel = new Channel<ArrayBuffer>((buffer) => {
      if (!current) return;
      const decoded = buffer instanceof ArrayBuffer ? decodeLandmarks(buffer) : null;
      if (!decoded) {
        error = normalizeError(undefined);
        return;
      }
      for (const [id, points] of decoded) {
        if (requested.has(id)) received.set(id, points);
      }
      faces = new Map(received);
    });
    void unwrap(commands.retFaceLandmarksStream(sessionId, ids, channel)).catch((cause) => {
      if (current) error = normalizeError(cause);
    });
    return () => {
      current = false;
      channel.onmessage = () => {};
    };
  });

  $effect(() => {
    const ctx = canvas?.getContext("2d");
    if (!enabled || !ctx) return;
    const { width, height, dpr, toCss } = viewport;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, width, height);
    for (const points of faces.values()) {
      const at = (i: number) => toCss(points[i * POINT_FIELDS], points[i * POINT_FIELDS + 1]);
      ctx.beginPath();
      for (const [first, ...rest] of CONTOURS) {
        ctx.moveTo(...at(first));
        for (const i of rest) ctx.lineTo(...at(i));
        ctx.closePath();
      }
      ctx.strokeStyle = "#000";
      ctx.lineWidth = 3;
      ctx.stroke();
      ctx.strokeStyle = "#fff";
      ctx.lineWidth = 1;
      ctx.stroke();

      for (let i = 0; i < POINTS; i++) {
        const [x, y] = at(i);
        ctx.fillStyle = "#000";
        ctx.fillRect(x - 2, y - 2, 4, 4);
        ctx.fillStyle = "#fff";
        ctx.fillRect(x - 1, y - 1, 2, 2);
      }
    }
  });
</script>

{#if enabled}
  <canvas
    bind:this={canvas}
    width={Math.round(viewport.width * viewport.dpr)}
    height={Math.round(viewport.height * viewport.dpr)}
    style:width={`${viewport.width}px`}
    style:height={`${viewport.height}px`}
    aria-hidden="true"
  ></canvas>
  {#if error}
    <p role="status">{t(error.messageKey, error.params ?? undefined)}</p>
  {/if}
{/if}

<style>
  canvas {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
</style>
