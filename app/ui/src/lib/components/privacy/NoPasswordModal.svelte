<!-- Ne plus demander le mot de passe au lancement. -->
<script lang="ts">
  import { vp } from "../../state/viewport.svelte";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Notice from "../ui/Notice.svelte";
  import PasswordInput from "../ui/PasswordInput.svelte";
  let { onclose }: { onclose: () => void } = $props();
  let password = $state("");
  let error = $state<string | undefined>();
  let busy = $state(false);

  async function save(e: SubmitEvent) {
    e.preventDefault();
    error = undefined;
    busy = true;
    try {
      await core.backend.setAskPassword({ ask: false, password });
      await core.setSettings({ autoLockMinutes: 0, lockWithWindows: false });
      await core.refreshAppState();
      ui.toast("success", "Declined s'ouvrira sans mot de passe.");
      onclose();
    } catch (err) {
      const code = err instanceof Error ? err.message : String(err);
      error = code === "wrong_password" ? "Mot de passe incorrect" : errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Ne plus demander le mot de passe" {onclose}>
  <form id="no-pw" onsubmit={save}>
    <Notice tone="warning">{vp.mobile ? "Toute personne qui déverrouille ton téléphone pourra lire tes messages et écrire à ta place. Protège au moins ton téléphone par un code." : "Toute personne qui ouvre ta session Windows pourra lire tes messages et écrire à ta place. Protège au moins Windows par un code."}</Notice>
    <p>Le verrouillage automatique est coupé aussi. Garde quand même ton mot de passe : il sert encore si tu verrouilles Declined toi-même, pour changer de mot de passe et sur certains réglages.</p>
    <PasswordInput label="Mot de passe" bind:value={password} {error} autocomplete="current-password" autofocus disabled={busy} />
  </form>
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="no-pw" size="lg" loading={busy} disabled={!password}>Ne plus demander</Button>
  {/snippet}
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  p {
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--interactive-normal);
  }
</style>
