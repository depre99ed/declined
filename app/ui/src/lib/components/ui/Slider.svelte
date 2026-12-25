<!-- Curseur façon Discord : piste de 4 px, bouton rond blanc de 16 px. -->
<script lang="ts">
  let {
    value = $bindable(1),
    min = 0,
    max = 1,
    step = 0.01,
    label,
    format,
    describe,
    disabled = false,
    onchange,
    oninput,
  }: { value?: number; min?: number; max?: number; step?: number; label: string; format?: (v: number) => string; describe?: (v: number) => string; disabled?: boolean; onchange?: (v: number) => void; oninput?: (v: number) => void } = $props();
  const pct = $derived(((value - min) / (max - min)) * 100);
</script>

<div class="slider" class:disabled>
  <input type="range" {min} {max} {step} {disabled} bind:value aria-label={label} aria-valuetext={(describe ?? format)?.(value)} style="--pct:{pct}%" onchange={() => onchange?.(value)} oninput={() => oninput?.(value)} />
  {#if format}<span class="val tabular">{format(value)}</span>{/if}
</div>

<style>
  /* Téléphone : la piste reste fine, la zone touchée fait 44 px. */
  :global([data-mobile]) input {
    height: 44px;
    margin: -10px 0;
    padding: 20px 0;
    background-clip: content-box;
    touch-action: pan-y;
  }
  :global([data-mobile]) input::-webkit-slider-thumb {
    width: 20px;
    height: 20px;
  }
  .slider {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 24px;
  }
  .disabled {
    opacity: 0.5;
  }
  input {
    flex: 1;
    min-width: 0;
    margin: 0;
    appearance: none;
    height: 4px;
    border-radius: 2px;
    background: linear-gradient(to right, var(--accent) var(--pct), var(--interactive-muted) var(--pct));
    cursor: pointer;
  }
  input::-webkit-slider-thumb {
    appearance: none;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--white);
    border: 0;
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.4);
  }
  input:focus-visible {
    outline: none;
  }
  input:focus-visible::-webkit-slider-thumb {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .val {
    min-width: 44px;
    text-align: right;
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
</style>
