<!-- Nommer l'image choisie avant d'en faire un autocollant. -->
<script lang="ts">
  import { errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { describePath } from "../../util/files";
  import Button from "../ui/Button.svelte";
  import Modal from "../ui/Modal.svelte";
  import TextInput from "../ui/TextInput.svelte";

  let { path, onsave, onclose }: { path: string; onsave: (name: string) => Promise<unknown>; onclose: () => void } = $props();
  // svelte-ignore state_referenced_locally
  const file = describePath(path);
  const base = file.name.replace(/\.[^.]+$/, "");
  // « 1000000019 », « IMG_20261227_1830 » : un numéro d'appareil photo n'est pas un nom.
  let name = $state(/^(\d+|(IMG|PXL|DSC|VID|Screenshot|Capture|WhatsApp Image)[\s_-]?.*\d{3,}.*)$/i.test(base) ? "" : base.slice(0, 32));
  let busy = $state(false);

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (!name.trim() || busy) return;
    busy = true;
    try {
      await onsave(name.trim());
      onclose();
    } catch (err) {
      ui.toast("error", errorText(err));
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Ajouter un autocollant" size="cc" {onclose}>
  <form id="name-sticker" onsubmit={save}>
    {#if file.previewUrl}<img src={file.previewUrl} alt="" />{/if}
    <TextInput label="Nom de l'autocollant" bind:value={name} maxlength={32} data-autofocus />
    <p>Image réduite à 320 pixels, sans ses données cachées.</p>
  </form>
  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="name-sticker" loading={busy} disabled={!name.trim()}>Ajouter</Button>
  {/snippet}
</Modal>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  img {
    align-self: center;
    width: 160px;
    height: 160px;
    object-fit: contain;
  }
  p {
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
</style>
