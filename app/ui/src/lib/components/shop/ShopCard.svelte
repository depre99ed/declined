<!-- Case du catalogue : la décoration en vrai sur mon avatar ou mon nom ; un clic ouvre l'essayage. -->
<script lang="ts">
  import type { DecorationKind } from "../../api/types";
  import { Check } from "../../icons";
  import { kindLabel } from "../../decor/catalog";
  import DecorPreview from "../../decor/DecorPreview.svelte";
  import type { Resolved } from "../../decor/style.svelte";
  let { kind, decor, name, worn, onclick }: { kind: DecorationKind; decor: Resolved | null; name: string; worn: boolean; onclick: () => void } = $props();
</script>

<button type="button" class="card" {onclick} aria-label="{name}, {kindLabel(kind)}{worn ? ', porté' : ''}">
  <span class="pv {kind}"><DecorPreview {kind} {decor} /></span>
  <span class="meta">
    <span class="n ellipsis">{name}</span>
    <span class="k">{#if worn}<span class="on"><Check size={12} strokeWidth={3} /> Porté</span>{:else}{kindLabel(kind)}{/if}</span>
  </span>
</button>

<style>
  .card {
    display: flex;
    flex-direction: column;
    min-width: 0;
    border-radius: var(--r-8);
    background: var(--bg-panel);
    overflow: hidden;
    text-align: left;
    transition: background-color var(--t-fast) var(--ease);
  }
  .card:hover {
    background: var(--bg-tab-selected);
  }
  .pv {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 176px;
    padding: 0 16px;
    overflow: hidden;
  }
  .pv.banner {
    padding: 0;
  }
  .pv.profile_effect {
    padding: 12px 0 0;
    align-items: flex-start;
  }
  .meta {
    padding: 12px 16px 16px;
  }
  .n,
  .k {
    display: block;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
  }
  .n {
    font-weight: 500;
    color: var(--text-strong);
  }
  .k {
    margin-top: 2px;
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
  .on {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--accent-text);
    font-weight: 500;
  }
</style>
