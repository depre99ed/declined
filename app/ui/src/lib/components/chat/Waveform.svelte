<!-- Onde d'un message vocal. Avec `onseek`, c'est un curseur : clic, glisser, flèches. -->
<script lang="ts">
  let { peaks, progress = 0, bars = 46, label = "Position", text, onseek }: { peaks: number[]; progress?: number; bars?: number; label?: string; text?: string; onseek?: (at: number) => void } = $props();
  let el = $state<HTMLDivElement>();

  const heights = $derived(
    Array.from({ length: bars }, (_, i) => {
      if (!peaks.length) return 0;
      let max = 0;
      for (let k = Math.floor((i * peaks.length) / bars); k < Math.max(Math.floor((i * peaks.length) / bars) + 1, Math.floor(((i + 1) * peaks.length) / bars)); k++) max = Math.max(max, peaks[k] ?? 0);
      return max / 255;
    }),
  );
  const at = (e: PointerEvent) => {
    const r = el!.getBoundingClientRect();
    return Math.max(0, Math.min(1, (e.clientX - r.left) / r.width));
  };
  function key(e: KeyboardEvent) {
    const step = { ArrowRight: 0.05, ArrowUp: 0.05, ArrowLeft: -0.05, ArrowDown: -0.05 }[e.key];
    if (step === undefined && e.key !== "Home") return;
    e.preventDefault();
    onseek?.(step === undefined ? 0 : Math.max(0, Math.min(1, progress + step)));
  }
</script>

{#snippet wave()}
  {#each heights as h, i (i)}<span class:on={(i + 0.5) / bars <= progress} style:height="{Math.max(12, h * 100)}%"></span>{/each}
{/snippet}

{#if onseek}
  <div
    class="wave seek"
    bind:this={el}
    role="slider"
    tabindex="0"
    aria-label={label}
    aria-valuemin="0"
    aria-valuemax="100"
    aria-valuenow={Math.round(progress * 100)}
    aria-valuetext={text}
    onpointerdown={(e) => {
      if (e.button) return;
      el?.setPointerCapture(e.pointerId);
      onseek(at(e));
    }}
    onpointermove={(e) => el?.hasPointerCapture(e.pointerId) && onseek(at(e))}
    onkeydown={key}
  >
    {@render wave()}
  </div>
{:else}
  <div class="wave" bind:this={el} aria-hidden="true">{@render wave()}</div>
{/if}

<style>
  .wave {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 32px;
    overflow: hidden;
  }
  .seek {
    cursor: pointer;
    border-radius: var(--r-4);
    touch-action: none;
  }
  span {
    flex: 0 1 3px;
    min-width: 1px;
    border-radius: 2px;
    background: var(--interactive-normal);
    opacity: 0.55;
  }
  .on {
    background: var(--accent-text);
    opacity: 1;
  }
</style>
