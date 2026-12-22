<!-- Créer un fil depuis un message (le fil s'ouvre ensuite dans le panneau de droite). -->
<script lang="ts">
  import type { Message } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import TextInput from "../ui/TextInput.svelte";
  import { excerpt, openThread } from "./messageActions";

  let { message, channelId, onclose }: { message: Message | null; channelId: string; onclose: () => void } = $props();
  let name = $state(message ? (message.poll?.question ?? excerpt(message.content, null)).slice(0, 40) || "Nouveau fil" : "");
  let busy = $state(false);

  async function go(e: SubmitEvent) {
    e.preventDefault();
    if (!name.trim()) return;
    busy = true;
    try {
      const t = await core.backend.createThread({ channelId, messageId: message?.id ?? null, name: name.trim() });
      core.threads[t.id] = t;
      onclose();
      openThread(t.id);
    } catch (err) {
      ui.toast("error", errorText(err));
    } finally {
      busy = false;
    }
  }
</script>

<Modal title="Créer un fil" subtitle="Les fils permettent de discuter d'un sujet sans encombrer le salon." {onclose}>
  <form id="ct-form" onsubmit={go}>
    <TextInput label="Nom du fil" bind:value={name} maxlength={100} data-autofocus data-select />
  </form>
  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="ct-form" loading={busy} disabled={!name.trim()}>Créer</Button>
  {/snippet}
</Modal>
