<!-- Autocollants du serveur : ajout et suppression, avec la même permission que les émojis. -->
<script lang="ts">
  import type { Server, ServerSticker } from "../../../api/types";
  import { core } from "../../../state/core.svelte";
  import { MAX_SERVER_STICKERS } from "../../../state/myStickers.svelte";
  import { ui } from "../../../state/ui.svelte";
  import { tooltip } from "../../../actions/tooltip";
  import { Trash2 } from "../../../icons";
  import Button from "../../ui/Button.svelte";
  import Avatar from "../../ui/Avatar.svelte";
  import ConfirmModal from "../../ui/ConfirmModal.svelte";
  import StickerImage from "../../stickers/StickerImage.svelte";
  import { addServerSticker } from "../../stickers/pick";
  import PageHead from "./PageHead.svelte";

  let { server }: { server: Server } = $props();
  const left = $derived(MAX_SERVER_STICKERS - server.stickers.length);
  const remove = (s: ServerSticker) =>
    ui.openModal(ConfirmModal, {
      title: `Supprimer « ${s.name} »`,
      text: "Ceux déjà envoyés restent dans les conversations.",
      confirm: "Supprimer",
      danger: true,
      onconfirm: () => core.backend.deleteEmoji({ serverId: server.id, emojiId: s.id }),
    });
</script>

<PageHead title="Autocollants" text="Jusqu'à {MAX_SERVER_STICKERS} autocollants, fixes ou animés, pour tous les membres. Ils comptent avec les émojis : 100 en tout." />
<Button size="lg" onclick={() => addServerSticker(server.id)} disabled={left <= 0}>Ajouter un autocollant</Button>
<div class="sep"></div>
{#if server.stickers.length}
  <div class="cap">Autocollants · {left} emplacement{left > 1 ? "s" : ""} libre{left > 1 ? "s" : ""}</div>
  <div role="table" aria-label="Autocollants du serveur">
    {#each server.stickers as s (s.id)}
      <div class="tr" role="row">
        <StickerImage src={s.image.url} size={64} alt="" />
        <span class="ellipsis">{s.name}</span>
        <span class="by"><Avatar src={core.avatarUrl(s.createdBy)} size={24} alt="" /><span class="ellipsis">{core.displayName(s.createdBy, server.id)}</span></span>
        <button type="button" class="del" aria-label="Supprimer l'autocollant {s.name}" use:tooltip={"Supprimer"} onclick={() => remove(s)}><Trash2 size={18} /></button>
      </div>
    {/each}
  </div>
{:else}
  <div class="none">
    <h2>Aucun autocollant</h2>
    <p>Ajoute une image pour commencer.</p>
  </div>
{/if}

<style>
  .sep {
    height: 1px;
    margin: 24px 0 32px;
    background: var(--line);
  }
  .cap {
    margin-bottom: 8px;
    font-size: var(--fs-16);
    font-weight: 500;
  }
  .tr {
    display: grid;
    grid-template-columns: 80px minmax(0, 1fr) 200px 40px;
    align-items: center;
    min-height: 80px;
    border-bottom: 1px solid var(--line);
    font-size: var(--fs-14);
  }
  .by {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding-right: 16px;
  }
  .del {
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    color: var(--interactive-normal);
  }
  .del:hover {
    color: var(--danger-text);
    background: var(--bg-nav-hover);
  }
  .none {
    padding-top: 32px;
    color: var(--text-muted);
  }
  .none h2 {
    font-size: var(--fs-20);
    font-weight: 500;
  }
  .none p {
    margin-top: 4px;
    font-size: var(--fs-16);
  }
</style>
