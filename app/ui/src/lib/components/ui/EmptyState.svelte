<!-- État vide / erreur : icône Lucide dans un cercle + texte (pas d'illustration de marque). -->
<script lang="ts">
  import type { Component, Snippet } from "svelte";
  let { icon: Icon, title, text, tone = "neutral", children }: { icon?: Component<any>; title?: string; text?: string; tone?: "neutral" | "error"; children?: Snippet } = $props();
</script>

<div class="empty" class:error={tone === "error"} role={tone === "error" ? "alert" : undefined}>
  {#if Icon}
    <div class="art"><Icon size={40} strokeWidth={1.5} /></div>
  {/if}
  {#if title}<h3>{title}</h3>{/if}
  {#if text}<p>{text}</p>{/if}
  {@render children?.()}
</div>

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 8px;
    padding: 32px 16px;
    color: var(--text-muted);
    max-width: 440px;
    margin: auto;
  }
  .art {
    width: 96px;
    height: 96px;
    border-radius: 50%;
    background: var(--bg-hover);
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--interactive-normal);
    margin-bottom: 8px;
  }
  .error .art {
    color: var(--danger);
  }
  h3 {
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-normal);
  }
  p {
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
  }
</style>
