<!-- Appareil ajouté : quitter le compte, tout effacer ici. -->
<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Notice from "../ui/Notice.svelte";
  import PasswordInput from "../ui/PasswordInput.svelte";
  let { onclose }: { onclose: () => void } = $props();
  let password = $state("");
  let error = $state<string | undefined>();
  let busy = $state(false);

  async function leave(e: SubmitEvent) {
    e.preventDefault();
    error = undefined;
    busy = true;
    try {
      await core.backend.leaveAccount({ password });
      onclose();
    } catch (err) {
      error = (err instanceof Error ? err.message : String(err)) === "wrong_password" ? "Mot de passe incorrect" : errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Quitter ce compte" {onclose}>
  <form id="leave-account" onsubmit={leave}>
    <Notice tone="warning">Tes messages, tes fichiers et les clés de cet appareil seront effacés. Tes autres appareils et tes amis gardent tout.</Notice>
    <p>Si ton appareil principal est éteint, vérifie plus tard que celui-ci n'apparaît plus dans sa liste.</p>
    <PasswordInput label="Mot de passe" bind:value={password} {error} autocomplete="current-password" autofocus disabled={busy} />
  </form>
  {#snippet footer()}
    <Button variant="secondary" size="lg" disabled={busy} onclick={onclose}>Annuler</Button>
    <Button type="submit" form="leave-account" variant="danger" size="lg" loading={busy} disabled={!password}>Quitter et effacer</Button>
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
