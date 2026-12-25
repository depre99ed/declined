<!-- Mot de passe de contrainte : le définir, le changer ou le retirer. Les limites sont dites avant la validation. -->
<script lang="ts">
  import { words } from "../../util/words";
  import { tick } from "svelte";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { errorCode } from "../../privacy/actions";
  import { MIN_PASSWORD, strength } from "../../util/password";
  import { normalizeUsername, usernameError } from "../../util/username";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Checkbox from "../ui/Checkbox.svelte";
  import Notice from "../ui/Notice.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import PasswordInput from "../ui/PasswordInput.svelte";
  import PasswordStrength from "../auth/PasswordStrength.svelte";

  let { remove = false, onclose }: { remove?: boolean; onclose: () => void } = $props();
  let current = $state("");
  let duress = $state("");
  let again = $state("");
  let displayName = $state("");
  let username = $state("");
  let touched = $state(false);
  let understood = $state(false);
  let busy = $state(false);
  let errs = $state<{ current?: string; duress?: string; again?: string; name?: string; user?: string }>({});

  $effect(() => {
    if (!touched) username = normalizeUsername(displayName);
  });

  /** La fenêtre défile : on amène le premier champ à corriger sous les yeux. */
  function showError() {
    void tick().then(() => document.querySelector<HTMLElement>('#duress [aria-invalid="true"]')?.focus());
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    errs = {};
    if (!remove) {
      if (duress.length < MIN_PASSWORD) errs.duress = `Il faut au moins ${MIN_PASSWORD} caractères.`;
      else if (strength(duress).level === 0) errs.duress = "Ce mot de passe est trop facile à deviner.";
      else if (duress === current) errs.duress = "Choisis un mot de passe différent du vrai.";
      else if (again !== duress) errs.again = "Les deux mots de passe sont différents.";
      if (!displayName.trim()) errs.name = "Choisis un nom d'affichage.";
      const u = usernameError(username);
      if (u) errs.user = u;
      if (Object.keys(errs).length) return showError();
    }
    busy = true;
    try {
      await core.backend.setDuressPassword({ current, duress: remove ? null : duress, username, displayName: displayName.trim() });
      await core.refreshProtection();
      ui.toast("success", remove ? "Mot de passe de contrainte retiré." : "Mot de passe de contrainte défini.");
      onclose();
    } catch (err) {
      const code = errorCode(err);
      if (code === "same_password") errs.duress = "Choisis un mot de passe différent du vrai.";
      else errs.current = errorText(err);
    } finally {
      busy = false;
      showError();
    }
  }
</script>

<Modal title={remove ? "Retirer le mot de passe de contrainte" : "Mot de passe de contrainte"} size="md" {onclose}>
  <form id="duress" onsubmit={save} novalidate>
    {#if !remove}
      <Notice tone="warning">
        <ul>
          <li>Il efface définitivement ton identité, tes messages et tes fichiers de {words.here}, sans demander de confirmation.</li>
          <li>Il ordonne aussi à tes contacts d'effacer les messages que tu leur as envoyés.</li>
          <li>Détruire des données pendant une enquête peut être puni par la loi.</li>
        </ul>
      </Notice>
    {/if}
    <PasswordInput label="Ton mot de passe actuel" bind:value={current} error={errs.current} autocomplete="current-password" autofocus disabled={busy} />
    {#if !remove}
      <PasswordInput label="Mot de passe de contrainte" bind:value={duress} error={errs.duress} hint="Choisis-en un que tu retiendras sous pression, sans pouvoir le confondre avec le vrai." disabled={busy} />
      <PasswordStrength password={duress} />
      <PasswordInput label="Confirmer le mot de passe de contrainte" bind:value={again} error={errs.again} disabled={busy} />
      <div class="line"></div>
      <p class="p">Après l'effacement, une appli vide s'ouvre sous ces noms. Choisis-les crédibles.</p>
      <div class="two">
        <TextInput label="Nom d'affichage" bind:value={displayName} maxlength={32} error={errs.name} autocomplete="off" disabled={busy} />
        <TextInput
          label="Nom de compte"
          bind:value={username}
          maxlength={32}
          error={errs.user}
          autocomplete="off"
          spellcheck="false"
          disabled={busy}
          oninput={() => {
            touched = true;
            username = normalizeUsername(username);
          }}
        />
      </div>
      <p class="p">Sa limite : quelqu'un qui aurait copié ton disque avant, et qui obtient ce mot de passe, apprend les adresses réseau de tes contacts. Il n'apprend ni leurs noms, ni un seul message.</p>
      <Checkbox bind:checked={understood} disabled={busy}>J'ai compris que tout sera effacé et que rien ne pourra être récupéré sans fichier de secours.</Checkbox>
    {/if}
  </form>
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    {#if remove}
      <Button type="submit" form="duress" variant="danger" size="lg" loading={busy} disabled={!current}>Retirer</Button>
    {:else}
      <Button type="submit" form="duress" size="lg" loading={busy} disabled={!current || !duress || !again || !understood}>Définir</Button>
    {/if}
  {/snippet}
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  ul {
    list-style: disc;
    padding-left: 16px;
  }
  li + li {
    margin-top: 4px;
  }
  .line {
    height: 1px;
    background: var(--line);
  }
  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
  }
  .p {
    font-size: var(--fs-14);
    line-height: calc(20px * var(--font-scale));
    color: var(--text-muted);
  }
</style>
