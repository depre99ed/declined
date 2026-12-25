<!-- Solidité estimée sur ce PC : quatre segments, un mot, un conseil. -->
<script lang="ts">
  import { words } from "../../util/words";
  import { strength } from "../../util/password";
  let { password }: { password: string } = $props();
  const s = $derived(strength(password));
  const tone = $derived(s.level <= 1 ? "bad" : s.level === 2 ? "mid" : "good");
</script>

<div class="st" aria-live="polite">
  <div class="bars {tone}" aria-hidden="true">
    {#each [1, 2, 3, 4] as i (i)}<span class:on={!!password && s.level >= i - (s.level === 0 && i === 1 ? 1 : 0)}></span>{/each}
  </div>
  <p>
    {#if password}<strong>{s.label}</strong>{#if s.advice}{" · " + s.advice}{/if}{:else}Estimation faite sur {words.here}.{/if}
  </p>
</div>

<style>
  .st {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .bars {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 4px;
  }
  span {
    height: 4px;
    border-radius: 2px;
    background: var(--interactive-muted);
    transition: background-color var(--t-mid) var(--ease);
  }
  .bad .on {
    background: var(--danger);
  }
  .mid .on {
    background: var(--warning);
  }
  .good .on {
    background: var(--success);
  }
  p {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
  strong {
    font-weight: 500;
    color: var(--text-normal);
  }
</style>
