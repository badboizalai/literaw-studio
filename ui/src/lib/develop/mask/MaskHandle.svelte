<script lang="ts">
  import { cssToImage, imageToCss, type ViewTransform } from "../../canvas/transform";
  import { help } from "../../help/help.action";
  import { locale, tTool } from "../../i18n";
  import type { ToolKey } from "../../i18n/keys.gen";

  interface Props {
    toolKey: ToolKey;
    /** Handle position in normalized view coordinates. */
    point: [number, number];
    view: ViewTransform;
    move: (point: [number, number]) => void;
    /** Distinguishes the handles of a single shape for screen readers. */
    index?: number;
  }

  let { toolKey, point, view, move, index = 1 }: Props = $props();
  const [x, y] = $derived(imageToCss(view, point[0] * view.imageW, point[1] * view.imageH));
  const percent = $derived(new Intl.NumberFormat(locale.current, { style: "percent", maximumFractionDigits: 1 }));
  const label = $derived(`${tTool(toolKey, "label")} ${index} (${percent.format(point[0])}, ${percent.format(point[1])})`);
  let drag: { id: number; x: number; y: number } | undefined;
  const clamp = (v: number) => Math.min(1, Math.max(0, v));

  function moveTo(x: number, y: number) {
    move([clamp(x / view.imageW), clamp(y / view.imageH)]);
  }

  function onkeydown(event: KeyboardEvent) {
    const step = event.shiftKey ? 10 : 1;
    const dx = event.key === "ArrowLeft" ? -step : event.key === "ArrowRight" ? step : 0;
    const dy = event.key === "ArrowUp" ? -step : event.key === "ArrowDown" ? step : 0;
    if ((!dx && !dy) || event.altKey || event.ctrlKey || event.metaKey) return;
    event.preventDefault();
    event.stopPropagation();
    moveTo(point[0] * view.imageW + dx, point[1] * view.imageH + dy);
  }
</script>

<button
  type="button"
  aria-label={label}
  data-help-key={toolKey}
  use:help={{ key: toolKey }}
  style:left={`${x}px`}
  style:top={`${y}px`}
  {onkeydown}
  onpointerdown={(event) => {
    if (drag || event.button !== 0) return;
    drag = { id: event.pointerId, x: event.clientX - x, y: event.clientY - y };
    event.currentTarget.setPointerCapture(event.pointerId);
    event.stopPropagation();
  }}
  onpointermove={(event) => {
    if (drag?.id !== event.pointerId) return;
    event.stopPropagation();
    moveTo(...cssToImage(view, event.clientX - drag.x, event.clientY - drag.y));
  }}
  onlostpointercapture={(event) => {
    if (event.pointerId === drag?.id) drag = undefined;
  }}
></button>

<style>
  button {
    position: absolute;
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    transform: translate(-50%, -50%);
    touch-action: none;
    cursor: move;
  }
  button::after {
    content: "";
    display: block;
    margin: auto;
    width: 10px;
    height: 10px;
    border: 1px solid black;
    border-radius: 50%;
    background: white;
  }
  button:focus-visible {
    outline: 2px solid white;
    box-shadow: 0 0 0 3px black;
  }
</style>
