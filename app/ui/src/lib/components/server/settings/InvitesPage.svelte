<!-- Invitations (capture 30) : codes actifs, usages, expiration, révocation. -->
<script lang="ts">
  import type { Invite, Server } from "../../../api/types";
  import { core, errorText } from "../../../state/core.svelte";
  import { ui } from "../../../state/ui.svelte";
  import { copyText } from "../../../util/clipboard";
  import { remaining } from "../../../util/format";
  import { Copy, Hash } from "../../../icons";
  import Avatar from "../../ui/Avatar.svelte";
  import Button from "../../ui/Button.svelte";
  import Spinner from "../../ui/Spinner.svelte";
  import ConfirmModal from "../../ui/ConfirmModal.svelte";
  import ServerInviteModal from "../ServerInviteModal.svelte";
  import PageHead from "./PageHead.svelte";

  let { server }: { server: Server } = $props();
  let list = $state<Invite[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);

  async function load() {
    error = null;
    try {
      list = await core.backend.listServerInvites({ serverId: server.id });
    } catch (e) {
      error = errorText(e);
    } finally {
      loading = false;
    }
  }
  // Rechargé quand la fenêtre de création ou de révocation se ferme.
  $effect(() => {
    void ui.modals.length;
    void load();
  });
  const active = $derived(list.filter((i) => !i.revoked && (i.expiresAt === null || i.expiresAt > core.now) && (i.maxUses === 0 || i.uses < i.maxUses)));
  const revoke = (i: Invite) =>
    ui.openModal(ConfirmModal, {
      title: "Révoquer cette invitation",
      text: `Le code ${i.code.slice(0, 14)}… ne permettra plus de rejoindre le serveur. Les personnes déjà entrées restent membres.`,
      confirm: "Révoquer",
      danger: true,
      onconfirm: () => core.backend.revokeInvite({ code: i.code }),
    });
</script>

<PageHead title="Invitations" text="Chaque code se transmet hors de l'appli. Avant d'entrer, la personne compare des mots de vérification avec celle qui l'invite." />
<div class="top">
  <span>{loading ? "" : active.length ? `${active.length} invitation${active.length > 1 ? "s" : ""} active${active.length > 1 ? "s" : ""}` : "Aucune invitation active"}</span>
  <Button size="lg" onclick={() => ui.openModal(ServerInviteModal, { server })}>Créer une invitation</Button>
</div>
{#if loading}
  <div class="load"><Spinner /></div>
{:else if error}
  <p class="err" role="alert">{error} <Button variant="link" onclick={load}>Réessayer</Button></p>
{:else if active.length}
  <div role="table" aria-label="Invitations actives">
    <div class="tr th" role="row"><span role="columnheader">Invité par</span><span role="columnheader">Code</span><span role="columnheader">Usages</span><span role="columnheader">Expire dans</span><span></span></div>
    {#each active as i (i.code)}
      <div class="tr" role="row">
        <span class="by"><Avatar src={core.avatarUrl(i.createdBy)} size={24} alt="" /><span class="nn"><span class="ellipsis">{core.displayName(i.createdBy, server.id)}</span>{#if core.channel(i.channelId)}<small><Hash size={12} />{core.channel(i.channelId)?.name}</small>{/if}</span></span>
        <button
          type="button"
          class="code"
          aria-label="Copier le code {i.code}"
          onclick={async () => {
            await copyText(i.code);
            ui.toast("success", "Code copié.");
          }}><code>{i.code}</code><Copy size={14} /></button
        >
        <span class="tabular">{i.uses}{i.maxUses ? ` / ${i.maxUses}` : ""}</span>
        <span class="tabular">{i.expiresAt ? remaining(i.expiresAt - core.now) : "Jamais"}</span>
        <span class="rv"><Button size="sm" variant="danger-outline" onclick={() => revoke(i)}>Révoquer</Button></span>
      </div>
    {/each}
  </div>
{/if}

<style>
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 24px;
    font-size: var(--fs-14);
    color: var(--interactive-normal);
  }
  .load {
    display: flex;
    justify-content: center;
    padding: 48px;
  }
  .tr {
    display: grid;
    grid-template-columns: 1fr 220px 60px 84px 96px;
    align-items: center;
    gap: 12px;
    min-height: 56px;
    border-bottom: 1px solid var(--line);
    font-size: var(--fs-14);
  }
  .th {
    min-height: 40px;
    font-weight: 500;
    color: var(--interactive-normal);
  }
  .by {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .nn {
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  small {
    display: flex;
    align-items: center;
    gap: 2px;
    font-size: var(--fs-12);
    color: var(--interactive-normal);
  }
  .code {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--interactive-normal);
    border-radius: var(--r-4);
  }
  .code:hover {
    color: var(--interactive-hover);
  }
  code {
    max-width: 190px;
    overflow: hidden;
    text-overflow: ellipsis;
    font-family: var(--font-code);
    color: var(--text-normal);
  }
  .rv {
    display: flex;
    justify-content: flex-end;
  }
  .err {
    font-size: var(--fs-14);
    color: var(--danger-text);
  }
</style>
