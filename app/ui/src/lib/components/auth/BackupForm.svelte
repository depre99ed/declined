<!-- Création du fichier de secours chiffré (premier lancement et Paramètres > Compte). -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { core, errorText } from "../../state/core.svelte";
  import { MIN_PASSWORD, strength } from "../../util/password";
  import PasswordInput from "../ui/PasswordInput.svelte";
  import Button from "../ui/Button.svelte";
  import Toggle from "../ui/Toggle.svelte";
  import PasswordStrength from "./PasswordStrength.svelte";

  let { ondone, secondary }: { ondone: (path: string) => void; secondary?: Snippet } = $props();
  let password = $state("");
  let again = $state("");
  let includeMessages = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let touched = $state(false);

  const mismatch = $derived(touched && again !== password ? "Les deux mots de passe sont différents." : null);

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    touched = true;
    error = null;
    if (password.length < MIN_PASSWORD) return void (error = `Il faut au moins ${MIN_PASSWORD} caractères.`);
    if (strength(password).level === 0) return void (error = "Ce mot de passe est trop facile à deviner.");
    if (again !== password) return;
    const day = new Date().toISOString().slice(0, 10);
    const path = await core.backend.pickSavePath({ defaultName: `declined-secours-${day}.declined` });
    if (!path) return;
    busy = true;
    try {
      await core.backend.exportBackup({ path, backupPassword: password, includeMessages });
      if (core.security) core.security.lastBackupAt = Date.now();
      ondone(path);
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<form onsubmit={submit}>
  <PasswordInput label="Mot de passe du fichier" bind:value={password} hint="Différent de celui de l'appli : il protège le fichier s'il est copié." {error} autofocus disabled={busy} />
  <PasswordStrength {password} />
  <PasswordInput label="Confirmer le mot de passe" bind:value={again} error={mismatch} disabled={busy} />
  <div class="opt">
    <div>
      <div class="t">Inclure les messages</div>
      <p>Sans eux, le fichier contient ton identité, tes amis, tes serveurs, et tes capsules pas encore ouvertes avec leurs fichiers.</p>
    </div>
    <Toggle bind:checked={includeMessages} label="Inclure les messages" disabled={busy} />
  </div>
  <div class="actions">
    {@render secondary?.()}
    <Button type="submit" size="lg" loading={busy} disabled={!password || !again}>Choisir l'emplacement et créer</Button>
  </div>
</form>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .opt {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 24px;
  }
  .t {
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
  }
  .opt p {
    margin-top: 4px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 8px;
  }
  /* Téléphone étroit : le bouton au libellé long passe à la ligne au lieu de toucher les bords. */
  :global([data-mobile]) .actions {
    flex-wrap: wrap;
  }
</style>
