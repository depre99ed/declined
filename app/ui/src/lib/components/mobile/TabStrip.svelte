<!-- Onglets soulignés du téléphone (détails d'un salon, recherche, profil) : ils défilent de côté. -->
<script lang="ts" generics="V extends string">
  import { duration } from "../../util/slide";
  let { value = $bindable(), tabs, label }: { value: V; tabs: { value: V; label: string; badge?: number }[]; label: string } = $props();
  let box = $state<HTMLDivElement>();
  $effect(() => {
    const el = box?.querySelector<HTMLElement>(`[data-tab="${value}"]`);
    if (box && el) box.scrollTo({ left: el.offsetLeft - (box.clientWidth - el.offsetWidth) / 2, behavior: duration() ? "smooth" : "auto" });
  });
</script>

<div class="strip" role="tablist" aria-label={label} bind:this={box} data-no-swipe>
  {#each tabs as t (t.value)}
    <button type="button" role="tab" data-tab={t.value} class={{ on: value === t.value }} aria-selected={value === t.value} onclick={() => (value = t.value)}>
      <span>{t.label}{#if t.badge}<span class="n tabular">{t.badge}</span>{/if}</span>
    </button>
  {/each}
</div>

<style>
  .strip {
    position: relative;
    flex: none;
    display: flex;
    gap: 24px;
    padding: 0 16px;
    border-bottom: 1px solid var(--line);
    overflow-x: auto;
    scrollbar-width: none;
    overscroll-behavior-x: contain;
    -webkit-mask-image: linear-gradient(90deg, #000 calc(100% - 40px), transparent);
    mask-image: linear-gradient(90deg, #000 calc(100% - 40px), transparent);
  }
  .strip::-webkit-scrollbar {
    height: 0;
  }
  button {
    flex: none;
    height: 44px;
    font-size: var(--fs-14);
    font-weight: 600;
    color: var(--interactive-normal);
    white-space: nowrap;
  }
  span {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 100%;
    border-bottom: 2px solid transparent;
  }
  .on {
    color: var(--link);
  }
  .on > span {
    border-bottom-color: var(--link);
  }
  .n {
    height: 16px;
    min-width: 16px;
    justify-content: center;
    padding: 0 4px;
    border: 0;
    border-radius: 8px;
    background: var(--danger);
    color: var(--white);
    font-size: 11px;
  }
</style>
