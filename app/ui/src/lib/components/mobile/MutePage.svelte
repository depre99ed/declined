<!-- « Rendre ce salon muet » : pendant combien de temps. -->
<script lang="ts">
  import type { MenuItem } from "../../state/ui.svelte";
  import Page from "./Page.svelte";
  import { openUserSettings } from "../../open";
  import { ChevronRight } from "../../icons";
  let { title, subtitle, items, onclose }: { title: string; subtitle: string; items: MenuItem[]; onclose: () => void } = $props();
</script>

<Page {title} {subtitle} line={false} {onclose}>
  <div class="body scroll">
    <div class="m-group">
      {#each items as it, i (i)}
        {#if "label" in it}
          <button type="button" class="m-row" onclick={(e) => (onclose(), it.onclick?.(e))}>{it.label}</button>
        {/if}
      {/each}
    </div>
    <div class="m-group">
      <button type="button" class="m-row" onclick={() => openUserSettings("notifications")}>Paramètres de notification<span class="chev"><ChevronRight size={24} /></span></button>
    </div>
    <p>Les mentions sont toujours comptées sur l'icône du serveur.</p>
  </div>
</Page>

<style>
  .body {
    flex: 1;
    min-height: 0;
    padding: 16px 16px calc(24px + var(--safe-b));
    --m-card: var(--m-page-card);
  }
  .m-group {
    --m-inset: 12px;
    background: var(--m-page-card);
  }
  .m-group + .m-group {
    margin-top: 16px;
  }
  .m-row {
    padding: 8px 12px;
  }
  p {
    padding: 8px 12px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
</style>
