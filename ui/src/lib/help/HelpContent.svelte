<script lang="ts">
  import type { HelpOptions } from "./help.action";
  import HelpTipBody from "./HelpTipBody.svelte";

  interface Props {
    options: HelpOptions;
    level: 1 | 2;
    disabled: boolean;
    onguide: () => void;
  }
  let props: Props = $props();
</script>

<div class="box" class:long={props.level === 2}>
  <span class="arrow" data-arrow></span>
  <HelpTipBody {...props} />
</div>

<style>
  .box {
    max-width: 280px;
    padding: 8px 12px;
    border: 1px solid var(--border, #555);
    border-radius: 6px;
    background: var(--bg-elevated, #2a2a2a);
    color: var(--text-primary, #f2f2f2);
    font-size: 13px;
    line-height: 1.4;
  }
  .long {
    max-width: 360px;
  }
  .arrow {
    position: absolute;
    width: 8px;
    height: 8px;
    background: inherit;
    transform: rotate(45deg);
  }
  @media (prefers-reduced-motion: no-preference) {
    .box {
      animation: fade 120ms ease-out;
    }
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
</style>
