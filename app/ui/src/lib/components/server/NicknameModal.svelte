<!-- Pseudo propre à un serveur (le mien ou celui d'un autre membre). -->
<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import TextInput from "../ui/TextInput.svelte";
  let { serverId, userId, onclose }: { serverId: string; userId: string; onclose: () => void } = $props();
  const me = $derived(core.isMe(userId));
  const base = $derived(me ? core.me?.displayName : core.user(userId)?.displayName);
  // svelte-ignore state_referenced_locally
  let nick = $state(core.member(serverId, userId)?.nickname ?? "");
  let busy = $state(false);
  let error = $state<string | null>(null);
  async function save(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    try {
      await core.backend.setNickname({ serverId, userId, nickname: nick.trim() || null });
      onclose();
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Changer le pseudo" subtitle="{me ? 'Ton nom' : `Le nom de ${base}`} sur {core.server(serverId)?.name} seulement. Tous les membres du serveur le voient." {onclose}>
  <form id="nick" onsubmit={save}>
    <TextInput label="Pseudo" bind:value={nick} maxlength={32} placeholder={base} {error} data-autofocus autocomplete="off" />
    {#if nick}<button type="button" class="reset" onclick={() => (nick = "")}>Réinitialiser le pseudo</button>{/if}
  </form>
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="nick" size="lg" loading={busy}>Enregistrer</Button>
  {/snippet}
</Modal>

<style>
  .reset {
    margin-top: 8px;
    font-size: var(--fs-14);
    color: var(--link);
    border-radius: var(--r-4);
  }
  .reset:hover {
    text-decoration: underline;
  }
</style>
