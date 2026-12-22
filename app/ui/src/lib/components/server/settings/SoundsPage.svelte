<!-- Table de sons d'un serveur : ajout, écoute, suppression. -->
<script lang="ts">
  import type { Server, ServerSound } from "../../../api/types";
  import { core, errorText } from "../../../state/core.svelte";
  import { ui } from "../../../state/ui.svelte";
  import { board, soundsOf } from "../../../call/soundboard.svelte";
  import { readSound } from "../../../audio/importSound";
  import { tooltip } from "../../../actions/tooltip";
  import { Pause, Play, Trash2 } from "../../../icons";
  import Avatar from "../../ui/Avatar.svelte";
  import Button from "../../ui/Button.svelte";
  import ConfirmModal from "../../ui/ConfirmModal.svelte";
  import PageHead from "./PageHead.svelte";
  import SoundModal from "./SoundModal.svelte";

  let { server }: { server: Server } = $props();
  const MAX = 24;
  let input = $state<HTMLInputElement>();
  let busy = $state(false);
  const left = $derived(MAX - server.sounds.length);
  const list = $derived(soundsOf(server).map((b) => ({ b, s: server.sounds.find((x) => x.id === b.id)! })));

  async function open(file: File | undefined) {
    if (!file || busy) return;
    if (left <= 0) return ui.toast("warning", `La table de sons est pleine : ${MAX} au plus.`);
    busy = true;
    try {
      ui.openModal(SoundModal, { serverId: server.id, source: await readSound(file) });
    } catch (e) {
      ui.toast("error", e instanceof Error ? e.message : errorText(e));
    } finally {
      busy = false;
    }
  }
  const remove = (s: ServerSound) =>
    ui.openModal(ConfirmModal, {
      title: `Supprimer « ${s.name} »`,
      text: "Ce son disparaît de la table chez tous les membres.",
      confirm: "Supprimer",
      danger: true,
      onconfirm: () => core.backend.deleteSound({ serverId: server.id, soundId: s.id }),
    });
  $effect(() => () => board.silence());
</script>

<div class="zone">
  <PageHead title="Table de sons" text="Jusqu'à {MAX} sons de 5 secondes, que les membres peuvent jouer dans les salons vocaux de ce serveur." />
  <input
    bind:this={input}
    class="sr-only"
    type="file"
    accept="audio/*,.ogg,.opus,.mp3,.wav,.flac,.m4a"
    tabindex="-1"
    aria-hidden="true"
    onchange={(e) => {
      void open(e.currentTarget.files?.[0]);
      e.currentTarget.value = "";
    }}
  />
  <Button size="lg" onclick={() => input?.click()} loading={busy} disabled={left <= 0}>Ajouter un son</Button>
  <p class="tip">MP3, WAV, OGG, FLAC ou M4A. Un son plus long que 5 secondes se coupe à l'étape suivante.</p>
  <div class="sep"></div>
  {#if list.length}
    <div class="cap">Sons · {left} emplacement{left > 1 ? "s" : ""} libre{left > 1 ? "s" : ""}</div>
    <div role="table" aria-label="Sons du serveur">
      <div class="tr th" role="row"><span role="columnheader">Son</span><span role="columnheader">Nom</span><span role="columnheader">Volume</span><span role="columnheader">Ajouté par</span><span></span></div>
      {#each list as { b, s } (b.id)}
        <div class="tr" role="row">
          <button type="button" class="ear" disabled={b.missing} aria-label={board.preview === b.id ? `Arrêter ${b.name}` : `Écouter ${b.name}`} use:tooltip={b.missing ? "Pas encore arrivé" : "Écouter"} onclick={() => board.listen(b)}>
            {#if board.preview === b.id}<Pause size={18} />{:else}<Play size={18} />{/if}
          </button>
          <span class="name"><span class="emoji" aria-hidden="true">{b.emoji}</span><span class="ellipsis">{b.name}</span></span>
          <span class="tabular">{s.volume} %</span>
          <span class="by"><Avatar src={core.avatarUrl(s.createdBy, server.id)} size={24} alt="" /><span class="ellipsis">{core.displayName(s.createdBy, server.id)}</span></span>
          <button type="button" class="del" aria-label="Supprimer le son {b.name}" use:tooltip={"Supprimer"} onclick={() => remove(s)}><Trash2 size={18} /></button>
        </div>
      {/each}
    </div>
  {:else}
    <div class="none">
      <h2>Aucun son</h2>
      <p>Ajoute un son pour commencer. Six sons sont déjà livrés avec l'appli et marchent partout.</p>
    </div>
  {/if}
</div>

<style>
  .zone :global(.head) {
    margin-bottom: 24px;
  }
  .tip {
    margin-top: 24px;
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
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
    grid-template-columns: 56px 1fr 88px 180px 40px;
    align-items: center;
    min-height: 56px;
    border-bottom: 1px solid var(--line);
    font-size: var(--fs-14);
  }
  .th {
    min-height: 40px;
    font-weight: 500;
    color: var(--interactive-normal);
  }
  .ear,
  .del {
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--r-8);
    color: var(--interactive-normal);
  }
  .ear:hover:not(:disabled) {
    color: var(--interactive-hover);
    background: var(--bg-nav-hover);
  }
  .ear:disabled {
    opacity: 0.4;
  }
  .del:hover {
    color: var(--danger-text);
    background: var(--bg-nav-hover);
  }
  .name,
  .by {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding-right: 16px;
  }
  .name {
    font-size: var(--fs-16);
    color: var(--text-normal);
  }
  .emoji {
    flex: none;
    font-size: 18px;
    line-height: 1;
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
