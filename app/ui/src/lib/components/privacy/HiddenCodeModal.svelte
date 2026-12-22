<!-- Changer ou supprimer le code des conversations cachées (accessible seulement quand elles sont ouvertes). -->
<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { hiddenCodeError } from "../../privacy/code";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import PasswordInput from "../ui/PasswordInput.svelte";
  let { remove = false, onclose }: { remove?: boolean; onclose: () => void } = $props();
  let current = $state("");
  let code = $state("");
  let again = $state("");
  let errs = $state<{ current?: string; code?: string; again?: string }>({});
  let busy = $state(false);

  async function save(e: SubmitEvent) {
    e.preventDefault();
    errs = {};
    if (!remove) {
      const bad = hiddenCodeError(code);
      if (bad) return void (errs.code = bad);
      if (again !== code) return void (errs.again = "Les deux codes sont différents.");
    }
    busy = true;
    try {
      await core.backend.setHiddenCode({ current, code: remove ? null : code });
      await core.refreshProtection();
      ui.toast("success", remove ? "Code supprimé : toutes tes conversations sont visibles." : "Code changé.");
      onclose();
    } catch (err) {
      errs.current = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title={remove ? "Supprimer le code" : "Changer le code"} subtitle={remove ? "Toutes les conversations cachées redeviennent visibles, pour tous ceux qui regardent ton écran." : undefined} {onclose}>
  <form id="hidden-code" onsubmit={save}>
    <PasswordInput label="Code actuel" bind:value={current} error={errs.current} autocomplete="current-password" autofocus disabled={busy} />
    {#if !remove}
      <PasswordInput label="Nouveau code" bind:value={code} error={errs.code} disabled={busy} />
      <PasswordInput label="Confirmer le nouveau code" bind:value={again} error={errs.again} disabled={busy} />
    {/if}
  </form>
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="hidden-code" size="lg" variant={remove ? "danger" : "primary"} loading={busy} disabled={!current || (!remove && (!code || !again))}>{remove ? "Supprimer le code" : "Changer le code"}</Button>
  {/snippet}
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
</style>
