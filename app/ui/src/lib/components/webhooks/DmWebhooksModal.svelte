<!-- Webhooks à moi dans un MP ou un groupe. Les autres ne les connaissent que par leurs messages. -->
<script lang="ts">
  import type { DmChannel, Webhook } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import Button from "../ui/Button.svelte";
  import Modal from "../ui/Modal.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import WebhookList from "./WebhookList.svelte";
  import WebhookModal from "./WebhookModal.svelte";

  let { dm, onclose }: { dm: DmChannel; onclose: () => void } = $props();
  const MAX = 10;
  // svelte-ignore state_referenced_locally
  const place = { dmId: dm.id };
  let list = $state<Webhook[] | null>(null);
  async function load() {
    try {
      list = await core.backend.listWebhooks(place);
    } catch (e) {
      ui.toast("error", errorText(e));
      onclose();
    }
  }
  void load();
  const create = () => ui.openModal(WebhookModal, { place, ondone: load });
</script>

<Modal title="Webhooks" subtitle="Un logiciel de ce PC peut poster ici : des clips de Rewind, par exemple. {dm.kind === "dm" ? core.dmTitle(dm) : "Le groupe"} verra l'étiquette « Webhook » et saura que ça vient de toi." {onclose}>
  {#if !list}
    <div class="wait"><Spinner /></div>
  {:else if list.length}
    <WebhookList {place} {list} sub={() => "Toi seul connais son adresse"} onchange={load} />
  {:else}
    <p class="none">Aucun webhook ici. Crées-en un, copie son adresse, puis colle-la dans le logiciel qui doit poster.</p>
  {/if}
  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>Fermer</Button>
    <Button onclick={create} disabled={!list || list.length >= MAX}>Nouveau webhook</Button>
  {/snippet}
</Modal>

<style>
  .wait {
    display: flex;
    justify-content: center;
    padding: 24px;
  }
  .none {
    font-size: var(--fs-16);
    line-height: calc(22px * var(--font-scale));
    color: var(--text-muted);
  }
</style>
