<!-- Téléphone : changer la façon d'ouvrir Declined, avec le mot de passe. -->
<script lang="ts">
  import type { OpenMode } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Notice from "../ui/Notice.svelte";
  import PasswordInput from "../ui/PasswordInput.svelte";
  let { mode, ondone, onclose }: { mode: OpenMode; ondone: () => void; onclose: () => void } = $props();
  let password = $state("");
  let error = $state<string | undefined>();
  let busy = $state(false);
  const TEXT = {
    password: { title: "Demander le mot de passe", ok: "Le mot de passe sera demandé à chaque ouverture." },
    fingerprint: { title: "Ouvrir avec ton empreinte", ok: "Ton empreinte ouvre maintenant Declined." },
    none: { title: "Ne plus rien demander", ok: "Declined s'ouvrira sans rien demander." },
  };
  $effect(() => ondone);

  async function save(e: SubmitEvent) {
    e.preventDefault();
    error = undefined;
    busy = true;
    try {
      await core.backend.phoneOpenMode({ mode, password });
      if (mode === "none") await core.setSettings({ autoLockMinutes: 0, lockWithWindows: false });
      await core.refreshAppState();
      ui.toast("success", TEXT[mode].ok);
      onclose();
    } catch (err) {
      const code = err instanceof Error ? err.message : String(err);
      error = code === "wrong_password" ? "Mot de passe incorrect" : mode === "fingerprint" ? "Empreinte refusée ou annulée. Rien n'a changé." : errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title={TEXT[mode].title} {onclose}>
  <form id="open-mode" onsubmit={save}>
    {#if mode === "none"}
      <Notice tone="warning">Toute personne qui prend ton téléphone déverrouillé pourra lire tes messages et écrire à ta place. Le verrouillage automatique est coupé aussi.</Notice>
    {:else if mode === "fingerprint"}
      <p>Android te demandera ton doigt. Si une nouvelle empreinte est ajoutée au téléphone, Declined redemandera ton mot de passe.</p>
    {/if}
    <PasswordInput label="Mot de passe" bind:value={password} {error} autocomplete="current-password" autofocus disabled={busy} />
  </form>
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="open-mode" size="lg" loading={busy} disabled={!password}>Continuer</Button>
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
