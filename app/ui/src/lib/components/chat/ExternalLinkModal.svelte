<!-- Confirmation avant d'ouvrir un lien hors de l'appli (aucun aperçu n'est jamais chargé). -->
<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import { copyText } from "../../util/clipboard";
  let { href, onclose }: { href: string; onclose: () => void } = $props();
  const host = $derived.by(() => {
    try {
      return new URL(href).host;
    } catch {
      return href;
    }
  });

  async function open() {
    try {
      await core.backend.openExternal({ url: href });
      onclose();
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }
</script>

<Modal title="Quitter l'appli ?" {onclose}>
  <p class="t">Ce lien t'emmène vers un site extérieur. Ton adresse IP sera visible par ce site.</p>
  <div class="url selectable"><span class="host">{host}</span>{href.slice(href.indexOf(host) + host.length)}</div>
  {#snippet footer()}
    <Button variant="ghost" onclick={() => { copyText(href); onclose(); }}>Copier le lien</Button>
    <Button variant="secondary" onclick={onclose}>Retour</Button>
    <Button onclick={open} data-autofocus>Ouvrir le lien</Button>
  {/snippet}
</Modal>

<style>
  .t {
    font-size: var(--fs-14);
    color: var(--text-normal);
    line-height: calc(20px * var(--font-scale));
  }
  .url {
    margin-top: 12px;
    padding: 10px 12px;
    border-radius: var(--r-8);
    background: var(--bg-input-alt);
    border: 1px solid var(--line-field);
    font-size: var(--fs-14);
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
  .host {
    color: var(--text-strong);
    font-weight: 600;
  }
</style>
