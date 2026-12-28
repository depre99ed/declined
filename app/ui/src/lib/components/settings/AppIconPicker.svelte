<!-- Icône de l'appli : le même dessin, cinq couleurs. -->
<script lang="ts">
  import { onMount } from "svelte";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { APP_ICONS, APP_ICON_PATH } from "../../util/appIcons";
  import { isPhone } from "../../util/platform";
  import { Check } from "../../icons";

  let now = $state("");
  onMount(() => void core.backend.appIcon({}).then((n) => (now = n), () => {}));

  async function pick(id: string) {
    if (id === now) return;
    try {
      now = await core.backend.appIcon({ name: id });
      if (isPhone) ui.toast("info", "L'icône changera sur ton écran d'accueil quand tu quitteras l'appli.");
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }
</script>

<div class="icons" role="radiogroup" aria-label="Icône de l'appli">
  {#each APP_ICONS as i (i.id)}
    <button type="button" role="radio" aria-checked={now === i.id} class={{ on: now === i.id }} onclick={() => pick(i.id)}>
      <span class="ic" style:background={i.paper} style:color={i.ink}>
        <svg viewBox="0 0 753 743" aria-hidden="true"><path fill="currentColor" fill-rule="evenodd" d={APP_ICON_PATH} /></svg>
        {#if now === i.id}<span class="ck"><Check size={14} strokeWidth={3} /></span>{/if}
      </span>
      <span class="n">{i.label}</span>
    </button>
  {/each}
</div>

<style>
  .icons {
    display: flex;
    flex-wrap: wrap;
    gap: 16px;
  }
  button {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .on {
    color: var(--text-strong);
  }
  .ic {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 60px;
    height: 60px;
    border-radius: 14px;
    box-shadow: 0 0 0 1px var(--line-input);
  }
  .on .ic {
    box-shadow: 0 0 0 2px var(--accent);
  }
  svg {
    width: 38px;
    height: 38px;
  }
  .ck {
    position: absolute;
    right: -6px;
    top: -6px;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--white);
  }
</style>
