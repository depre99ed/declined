<!-- Confirmation simple (quitter, supprimer, retirer un ami...). -->
<script lang="ts">
  import { haptic } from "../../util/haptics";
  import { here } from "../../util/platform";
  import Modal from "./Modal.svelte";
  import Button from "./Button.svelte";
  import { ui } from "../../state/ui.svelte";
  import { errorText } from "../../state/core.svelte";

  let {
    title,
    text,
    confirm = "Confirmer",
    cancel = "Annuler",
    danger = false,
    onconfirm,
    onclose,
    ongone,
  }: { title: string; text: string; confirm?: string; cancel?: string; danger?: boolean; onconfirm: () => unknown; onclose: () => void; /** Fenêtre partie, quelle que soit la réponse. */ ongone?: () => void } = $props();
  $effect(() => () => ongone?.());
  let busy = $state(false);

  async function go() {
    busy = true;
    try {
      await onconfirm();
      if (danger) haptic("suppression");
      onclose();
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      busy = false;
    }
  }
</script>

<Modal {title} {onclose}>
  <p class="text">{here(text)}</p>
  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>{cancel}</Button>
    <Button variant={danger ? "danger" : "primary"} loading={busy} onclick={go} data-autofocus>{confirm}</Button>
  {/snippet}
</Modal>

<style>
  .text {
    font-size: var(--fs-16);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
</style>
