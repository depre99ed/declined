<!-- Réduire / agrandir / fermer (fenêtre Tauri sans cadre). -->
<script lang="ts">
  import { isPhone } from "../../util/platform";
  import { isTauri } from "../../api";
  import { Minus, Square, X } from "../../icons";
  async function win(action: "minimize" | "toggleMaximize" | "close") {
    if (!isTauri) return;
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow()[action]();
  }
</script>

{#if !isPhone}
<div class="winctl">
  <button type="button" aria-label="Réduire" tabindex="-1" onclick={() => win("minimize")}><Minus size={16} /></button>
  <button type="button" aria-label="Agrandir" tabindex="-1" onclick={() => win("toggleMaximize")}><Square size={12} /></button>
  <button type="button" class="close" aria-label="Fermer la fenêtre" tabindex="-1" onclick={() => win("close")}><X size={16} /></button>
</div>
{/if}

<style>
  .winctl {
    display: flex;
  }
  button {
    width: 36px;
    height: var(--titlebar-h);
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--interactive-normal);
  }
  button:hover {
    background: var(--bg-hover);
    color: var(--interactive-hover);
  }
  .close:hover {
    background: var(--danger-strong);
    color: var(--white);
  }
</style>
