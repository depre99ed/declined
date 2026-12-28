<!-- Liste de webhooks et leurs actions, pour un serveur comme pour une conversation. -->
<script lang="ts">
  import type { Webhook, WebhookPlace } from "../../api/types";
  import { bots } from "../../state/bots.svelte";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { vp } from "../../state/viewport.svelte";
  import { copyText } from "../../util/clipboard";
  import { monogramAvatar } from "../../util/avatar";
  import Avatar from "../ui/Avatar.svelte";
  import { Trash2 } from "../../icons";
  import Button from "../ui/Button.svelte";
  import IconButton from "../ui/IconButton.svelte";
  import ConfirmModal from "../ui/ConfirmModal.svelte";
  import WebhookModal from "./WebhookModal.svelte";

  let { place, list, sub, onchange }: { place: WebhookPlace; list: Webhook[]; /** Ligne sous le nom. */ sub: (w: Webhook) => string; onchange?: () => void } = $props();
  let busy = $state<string | null>(null);

  /** Le bot passerelle qui porte ce webhook : lui seul connaît l'adresse, et la donne à qui gère le serveur. */
  const carrier = (w: Webhook) => (place.serverId ? core.server(place.serverId)?.bots.find((b) => b.userId === w.ownerId) : undefined);
  async function address(w: Webhook, fresh = false): Promise<string> {
    const b = carrier(w);
    if (!b) return core.backend[fresh ? "renewWebhookAddress" : "webhookAddress"]({ ...place, webhookId: w.id });
    const a = await bots.ask(w.channelId, b.userId, { kind: "webhook", webhookId: w.id, renew: fresh }, { quiet: true });
    if (a.type === "address") return a.url;
    throw new Error(a.type === "error" ? a.message : "La passerelle n'a pas répondu.");
  }
  async function copy(w: Webhook) {
    busy = w.id;
    try {
      if (await copyText(await address(w))) ui.toast("success", carrier(w) ? "Adresse copiée. Pour GitHub, ajoute /github à la fin." : "Adresse copiée. Elle marche pour les logiciels de ce PC.");
    } catch (e) {
      ui.toast("error", errorText(e));
    } finally {
      busy = null;
    }
  }
  const renew = (w: Webhook) =>
    ui.openModal(ConfirmModal, {
      title: "Changer l'adresse",
      text: `L'adresse actuelle de « ${w.name} » cesse de marcher aussitôt. La nouvelle est copiée.`,
      confirm: "Changer et copier",
      onconfirm: async () => {
        if (await copyText(await address(w, true))) ui.toast("success", "Nouvelle adresse copiée.");
      },
    });
  const remove = (w: Webhook) =>
    ui.openModal(ConfirmModal, {
      title: `Supprimer « ${w.name} »`,
      text: "Son adresse cesse de marcher. Les messages déjà envoyés restent.",
      confirm: "Supprimer",
      danger: true,
      onconfirm: async () => {
        await core.backend.deleteWebhook({ ...place, webhookId: w.id });
        onchange?.();
      },
    });
</script>

<ul>
  {#each list as w (w.id)}
    <li>
      <Avatar src={w.avatar?.url ?? monogramAvatar(w.name, w.id)} size={40} alt="" />
      <div class="who">
        <span class="name ellipsis">{w.name}</span>
        <span class="sub">{sub(w)}</span>
      </div>
      <div class="acts">
        {#if carrier(w) || (core.isMe(w.ownerId) && !vp.mobile)}
          <Button size="sm" onclick={() => copy(w)} loading={busy === w.id}>Copier l'adresse</Button>
          <Button size="sm" variant="secondary" onclick={() => renew(w)}>Changer l'adresse</Button>
        {/if}
        <Button size="sm" variant="secondary" onclick={() => ui.openModal(WebhookModal, { place, webhook: w, ondone: onchange })}>Régler</Button>
        <IconButton icon={Trash2} label="Supprimer {w.name}" danger onclick={() => remove(w)} />
      </div>
    </li>
  {/each}
</ul>

<style>
  li {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 12px 16px;
    padding: 16px 0;
    border-bottom: 1px solid var(--line);
  }
  .who {
    flex: 1 1 180px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .name {
    font-size: var(--fs-16);
    font-weight: 500;
  }
  .sub {
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
