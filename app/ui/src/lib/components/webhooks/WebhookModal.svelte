<!-- Créer ou régler un webhook : photo, nom, et son salon dans un serveur. -->
<script lang="ts">
  import type { Webhook, WebhookPlace } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { describePath } from "../../util/files";
  import { monogramAvatar } from "../../util/avatar";
  import Avatar from "../ui/Avatar.svelte";
  import Button from "../ui/Button.svelte";
  import Checkbox from "../ui/Checkbox.svelte";
  import Modal from "../ui/Modal.svelte";
  import Select from "../ui/Select.svelte";
  import TextInput from "../ui/TextInput.svelte";

  let { place, webhook, ondone, onclose }: { place: WebhookPlace; webhook?: Webhook; ondone?: () => void; onclose: () => void } = $props();
  const server = $derived(place.serverId ? core.server(place.serverId) : undefined);
  const channels = $derived((server?.channels ?? []).filter((c) => c.kind === "text" && !c.forum).map((c) => ({ value: c.id, label: `# ${c.name}` })));
  // svelte-ignore state_referenced_locally
  let name = $state(webhook?.name ?? "");
  // svelte-ignore state_referenced_locally
  let channelId = $state(webhook?.channelId ?? channels[0]?.value ?? "");
  // svelte-ignore state_referenced_locally
  let everyone = $state(webhook?.everyone ?? false);
  /** Bots qui savent porter un webhook quand ce PC est éteint (`declined-bot webhooks`). */
  const gates = $derived((server?.bots ?? []).filter((b) => b.commands.some((c) => c.name === "passerelle")));
  let carrierId = $state<string | null>(null);
  /** `undefined` : photo inchangée ; `null` : retirée. */
  let path = $state<string | null | undefined>(undefined);
  let busy = $state(false);
  const ready = $derived(!!name.trim() && (!!place.dmId || !!channelId));
  const photo = $derived(path === undefined ? webhook?.avatar?.url : path ? (describePath(path).previewUrl ?? path) : undefined);

  async function pick() {
    const [p] = await core.backend.pickFiles({ multiple: false, images: true });
    if (p) path = p;
  }
  async function go(e: SubmitEvent) {
    e.preventDefault();
    if (!ready || busy) return;
    busy = true;
    const a = { ...place, name: name.trim(), avatarPath: path, ...(place.serverId ? { channelId, everyone } : {}) };
    try {
      if (webhook) await core.backend.updateWebhook({ ...a, webhookId: webhook.id });
      else await core.backend.createWebhook({ ...a, ...(carrierId ? { carrierId } : {}) });
      ondone?.();
      onclose();
    } catch (err) {
      ui.toast("error", errorText(err));
    } finally {
      busy = false;
    }
  }
</script>

<Modal title={webhook ? "Régler le webhook" : "Nouveau webhook"} size="cc" {onclose}>
  <form id="hook-form" onsubmit={go}>
    <div class="photo">
      <Avatar src={photo ?? monogramAvatar(name.trim() || "W", webhook?.id ?? "webhook")} size={64} alt="" />
      <div class="acts">
        <Button size="sm" variant="secondary" onclick={pick}>{photo ? "Changer la photo" : "Choisir une photo"}</Button>
        {#if photo}<Button size="sm" variant="ghost" onclick={() => (path = null)}>Retirer</Button>{/if}
      </div>
    </div>
    <TextInput label="Nom" bind:value={name} maxlength={80} placeholder="Clips Rewind" data-autofocus />
    {#if place.serverId}
      <div class="f">
        <span class="label">Salon</span>
        <Select label="Salon" bind:value={channelId} options={channels} />
      </div>
      {#if !webhook && gates.length}
        <div class="f">
          <span class="label">Porté par</span>
          <Select label="Porté par" bind:value={carrierId} options={[{ value: null, label: "Ce PC, quand Declined est ouvert" }, ...gates.map((b) => ({ value: b.userId, label: `${core.displayName(b.userId, place.serverId)} (passerelle, tout le temps)` }))]} />
        </div>
      {/if}
      <Checkbox bind:checked={everyone}>Peut prévenir tout le monde avec @everyone</Checkbox>
    {/if}
    <p class="hint">{carrierId ? "Ses messages partent du compte de la passerelle, chiffrés comme les autres. La personne qui la fait tourner peut lire ce qui y entre." : "Ses messages partent de ton compte, chiffrés comme les tiens. Il ne peut jamais faire plus que toi."}</p>
  </form>
  {#snippet footer()}
    <Button variant="secondary" onclick={onclose}>Annuler</Button>
    <Button type="submit" form="hook-form" loading={busy} disabled={!ready}>{webhook ? "Enregistrer" : "Créer"}</Button>
  {/snippet}
</Modal>

<style>
  form,
  .f {
    display: flex;
    flex-direction: column;
    gap: 24px;
  }
  .f {
    gap: 8px;
  }
  .photo,
  .acts {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .photo {
    gap: 16px;
  }
  .label {
    font-size: var(--fs-16);
    font-weight: 500;
  }
  .hint {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
</style>
