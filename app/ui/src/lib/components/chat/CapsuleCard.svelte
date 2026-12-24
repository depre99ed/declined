<!-- Capsule temporelle : carte scellée avec son compte à rebours ; son auteur voit ce qu'elle contient et peut l'annuler. -->
<script lang="ts">
  import type { Message } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { fileSize, fullDate, remaining } from "../../util/format";
  import { LockKeyhole, FileIcon } from "../../icons";
  import Button from "../ui/Button.svelte";
  import ConfirmModal from "../ui/ConfirmModal.svelte";

  let { message: m }: { message: Message } = $props();
  const c = $derived(m.capsule!);
  const mine = $derived(core.isMe(m.authorId));
  const left = $derived(c.opensAt - core.now);
  const status = $derived(
    c.opened ? "Ouverte" : left > 0 ? `Dans ${remaining(left)}` : mine ? "S'ouvre dans un instant" : `S'ouvrira quand l'appli de ${core.displayName(m.authorId)} sera allumée`,
  );

  function cancel() {
    ui.openModal(ConfirmModal, {
      title: "Annuler la capsule",
      text: "La carte sera supprimée chez tout le monde et son contenu ne partira jamais.",
      confirm: "Annuler la capsule",
      cancel: "Garder",
      danger: true,
      onconfirm: () => core.backend.cancelCapsule({ channelId: m.channelId, messageId: m.id }),
    });
  }
</script>

<div class="card">
  <div class="head">
    <LockKeyhole size={20} />
    <div>
      <p class="title">Capsule temporelle</p>
      <p class="when">{c.opened ? "Scellée jusqu'au" : "À ouvrir le"} {fullDate(c.opensAt)}</p>
    </div>
  </div>
  <p class="status tabular">{status}</p>
  {#if mine && !c.opened}
    {#if c.content || c.files?.length}
      <div class="inside">
        <p class="only">Toi seul vois ce qu'elle contient.</p>
        {#if c.content}<p class="text">{c.content}</p>{/if}
        {#each c.files ?? [] as f}
          <p class="file"><FileIcon size={16} /> <span class="ellipsis">{f.name}</span> <span class="size">{fileSize(f.size)}</span></p>
        {/each}
      </div>
    {/if}
    <div class="actions"><Button size="sm" variant="secondary" onclick={cancel}>Annuler la capsule</Button></div>
  {/if}
</div>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-width: 432px;
    margin-top: 4px;
    padding: 12px 16px;
    border: 1px solid var(--line);
    border-radius: var(--r-8);
    background: var(--bg-hover);
    white-space: normal;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 12px;
    color: var(--interactive-normal);
  }
  .title {
    font-weight: 600;
    color: var(--text-strong);
  }
  .when,
  .status,
  .only,
  .size {
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .inside {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-top: 8px;
    border-top: 1px solid var(--line);
  }
  .text {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    max-height: 120px;
    overflow-y: auto;
  }
  .file {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    font-size: var(--fs-14);
  }
  .size {
    flex: none;
  }
  .actions {
    display: flex;
  }
</style>
