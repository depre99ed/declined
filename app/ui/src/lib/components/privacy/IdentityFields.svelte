<!-- « Utiliser une identité séparée » : case, puis nom d'affichage et nom de compte. -->
<script lang="ts">
  import type { IdentityDraft } from "../../privacy/identity.svelte";
  import { normalizeUsername, usernameError } from "../../util/username";
  import Checkbox from "../ui/Checkbox.svelte";
  import TextInput from "../ui/TextInput.svelte";
  let { draft, disabled = false }: { draft: IdentityDraft; disabled?: boolean } = $props();
  $effect(() => {
    if (!draft.touched) draft.username = normalizeUsername(draft.displayName);
  });
</script>

<div class="id">
  <Checkbox bind:checked={draft.on} {disabled}>
    <span class="t">Utiliser une identité séparée</span>
    <span class="d">Les membres de ce serveur voient une autre personne, sans lien avec ton profil.</span>
  </Checkbox>
  {#if draft.on}
    <div class="two">
      <TextInput label="Nom d'affichage" bind:value={draft.displayName} maxlength={32} autocomplete="off" {disabled} error={draft.shown && !draft.displayName.trim() ? "Choisis un nom." : null} />
      <TextInput
        label="Nom de compte"
        bind:value={draft.username}
        maxlength={32}
        autocomplete="off"
        spellcheck="false"
        {disabled}
        error={draft.shown || (draft.touched && draft.username) ? usernameError(draft.username) : null}
        oninput={() => {
          draft.touched = true;
          draft.username = normalizeUsername(draft.username);
        }}
      />
    </div>
    <p class="d">Choisis des noms que tu n'utilises nulle part. Être en ligne aux mêmes heures sous les deux identités peut encore les rapprocher. Sans Tor, un relais qui voit les deux voit aussi la même adresse IP.</p>
  {/if}
</div>

<style>
  .id {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .t {
    display: block;
    font-weight: 500;
  }
  .d {
    display: block;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }
</style>
