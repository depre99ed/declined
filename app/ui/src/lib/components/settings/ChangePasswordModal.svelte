<!-- Changer le mot de passe du coffre. -->
<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { MIN_PASSWORD, strength } from "../../util/password";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import PasswordInput from "../ui/PasswordInput.svelte";
  import PasswordStrength from "../auth/PasswordStrength.svelte";
  let { onclose }: { onclose: () => void } = $props();
  let current = $state("");
  let next = $state("");
  let again = $state("");
  let errs = $state<{ current?: string; next?: string; again?: string }>({});
  let busy = $state(false);

  async function save(e: SubmitEvent) {
    e.preventDefault();
    errs = {};
    if (next.length < MIN_PASSWORD) errs.next = `Il faut au moins ${MIN_PASSWORD} caractères.`;
    else if (strength(next).level === 0) errs.next = "Ce mot de passe est trop facile à deviner.";
    else if (again !== next) errs.again = "Les deux mots de passe sont différents.";
    if (errs.next || errs.again) return;
    busy = true;
    try {
      await core.backend.changePassword({ current, next });
      ui.toast("success", "Mot de passe changé.");
      onclose();
    } catch (err) {
      const code = err instanceof Error ? err.message : String(err);
      if (code === "same_password") errs.next = "Choisis un autre mot de passe.";
      else errs.current = code === "wrong_password" ? "Mot de passe incorrect" : errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Changer ton mot de passe" subtitle="Tes fichiers de secours gardent leur propre mot de passe." {onclose}>
  <form id="change-pw" onsubmit={save}>
    <PasswordInput label="Mot de passe actuel" bind:value={current} error={errs.current} autocomplete="current-password" autofocus disabled={busy} />
    <PasswordInput label="Nouveau mot de passe" bind:value={next} error={errs.next} disabled={busy} />
    <PasswordStrength password={next} />
    <PasswordInput label="Confirmer le nouveau mot de passe" bind:value={again} error={errs.again} disabled={busy} />
  </form>
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="change-pw" size="lg" loading={busy} disabled={!current || !next || !again}>Changer le mot de passe</Button>
  {/snippet}
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
</style>
