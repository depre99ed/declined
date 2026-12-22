<!-- Changer le nom d'affichage ou le nom d'utilisateur. -->
<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import { normalizeUsername, usernameError } from "../../util/username";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import TextInput from "../ui/TextInput.svelte";
  let { field, onclose }: { field: "displayName" | "username"; onclose: () => void } = $props();
  const isUser = $derived(field === "username");
  // svelte-ignore state_referenced_locally
  let value = $state(core.me?.[field] ?? "");
  let error = $state<string | null>(null);
  let busy = $state(false);

  async function save(e: SubmitEvent) {
    e.preventDefault();
    const v = value.trim();
    if (isUser && usernameError(v)) return void (error = usernameError(v));
    if (!v) return void (error = "Ce nom ne peut pas être vide.");
    busy = true;
    try {
      core.me = await core.backend.updateProfile({ [field]: v });
      onclose();
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title={isUser ? "Changer ton nom de compte" : "Changer ton nom d'affichage"} subtitle="Tes contacts verront le nouveau nom à leur prochaine connexion." {onclose}>
  <form id="edit-name" onsubmit={save}>
    <TextInput label={isUser ? "Nom de compte" : "Nom d'affichage"} bind:value maxlength={32} {error} hint={isUser ? "2 à 32 caractères : lettres, chiffres, point et tiret bas. Le code #" + core.me?.tag + " reste le même." : "Celui que tes amis voient partout."} oninput={() => { error = null; if (isUser) { value = normalizeUsername(value); if (value) error = usernameError(value); } }} data-autofocus spellcheck="false" autocomplete="off" />
  </form>
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="edit-name" size="lg" loading={busy} disabled={!value.trim() || value.trim() === core.me?.[field]}>Enregistrer</Button>
  {/snippet}
</Modal>
