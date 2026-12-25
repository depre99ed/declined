<!-- Nom de cet appareil, vu seulement sur les miens. -->
<script lang="ts">
  import { untrack } from "svelte";
  import { core, errorText } from "../../state/core.svelte";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import TextInput from "../ui/TextInput.svelte";
  let { name, onclose }: { name: string; onclose: () => void } = $props();
  let value = $state(untrack(() => name));
  let error = $state<string | null>(null);
  let busy = $state(false);

  async function save(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    try {
      await core.backend.renameDevice({ name: value.trim() });
      onclose();
    } catch (err) {
      error = errorText(err);
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Renommer cet appareil" {onclose}>
  <form id="rename-device" onsubmit={save}>
    <TextInput label="Nom de l'appareil" hint="Seuls tes propres appareils le voient." bind:value maxlength={40} {error} autocomplete="off" data-autofocus disabled={busy} />
  </form>
  {#snippet footer()}
    <Button variant="secondary" size="lg" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="rename-device" size="lg" loading={busy} disabled={!value.trim()}>Enregistrer</Button>
  {/snippet}
</Modal>
