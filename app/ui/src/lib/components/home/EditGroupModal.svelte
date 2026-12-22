<!-- Nom et icône d'un groupe. -->
<script lang="ts">
  import { core, errorText } from "../../state/core.svelte";
  import { describePath } from "../../util/files";
  import { Camera } from "../../icons";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import GroupIcon from "../ui/GroupIcon.svelte";
  let { dmId, onclose }: { dmId: string; onclose: () => void } = $props();
  const dm = $derived(core.dm(dmId));
  // svelte-ignore state_referenced_locally
  let name = $state(core.dm(dmId)?.name ?? "");
  let icon = $state<string | null | undefined>(undefined); // undefined = inchangée
  let busy = $state(false);
  let error = $state<string | null>(null);
  const preview = $derived(icon ? (describePath(icon).previewUrl ?? icon) : null);
  async function save(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    try {
      await core.backend.updateGroupDm({ dmId, name: name.trim(), iconPath: icon });
      onclose();
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
  async function pick() {
    const [p] = await core.backend.pickFiles({ multiple: false, images: true });
    if (p) icon = p;
  }
</script>

{#if dm}
  <Modal title="Modifier le groupe" subtitle="Tous les membres voient ce nom et cette icône." {onclose}>
    <form id="edit-group" onsubmit={save}>
      <div class="ic">
        <button type="button" class="av" aria-label="Choisir une icône" onclick={pick}>
          {#if preview}<img src={preview} alt="" />{:else if icon === null}<GroupIcon dm={{ ...dm, icon: undefined }} size={80} />{:else}<GroupIcon {dm} size={80} />{/if}
          <span class="cam"><Camera size={20} /></span>
        </button>
        {#if preview || (dm.icon && icon !== null)}<Button variant="link" onclick={() => (icon = null)}>Retirer l'icône</Button>{/if}
      </div>
      <TextInput label="Nom du groupe" bind:value={name} maxlength={100} placeholder={core.dmTitle({ ...dm, name: undefined })} {error} data-autofocus autocomplete="off" />
    </form>
    {#snippet footer()}
      <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
      <Button type="submit" form="edit-group" size="lg" loading={busy}>Enregistrer</Button>
    {/snippet}
  </Modal>
{/if}

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .ic {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
  }
  .av {
    position: relative;
    border-radius: 50%;
  }
  img {
    width: 80px;
    height: 80px;
    border-radius: 50%;
    object-fit: cover;
  }
  .cam {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 50%;
    background: rgba(0, 0, 0, 0.55);
    color: var(--white);
    opacity: 0;
    transition: opacity var(--t-fast) var(--ease);
  }
  .av:hover .cam,
  .av:focus-visible .cam {
    opacity: 1;
  }
</style>
