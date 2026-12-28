<!-- Message vocal : lecture, onde cliquable, durée, vitesse. -->
<script lang="ts">
  import type { Attachment } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { player } from "../../audio/player.svelte";
  import { clock } from "../../util/format";
  import { tooltip } from "../../actions/tooltip";
  import { Download, Pause, Play } from "../../icons";
  import Spinner from "../ui/Spinner.svelte";
  import Waveform from "./Waveform.svelte";

  let { attachment: a }: { attachment: Attachment } = $props();
  const id = $derived(a.id);
  const url = $derived(a.state === "available" || a.state === "uploading" ? a.preview?.url : undefined);
  const mine = $derived(player.id === id);
  const total = $derived(a.voice?.durationMs ?? 0);
  const shown = $derived(clock(mine && player.progress ? player.progress * total : total));
  /** Au-dessus du seuil automatique, ou pas encore chez moi : à demander. */
  const waiting = $derived(!url);

  async function fetchIt() {
    try {
      await core.backend.downloadAttachment({ attachmentId: id });
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }
  $effect(() => {
    const it = id;
    return () => player.stop(it);
  });
</script>

<div class="voice" role="group" aria-label="Message vocal de {clock(total)}">
  {#if waiting && a.state === "downloading"}
    <span class="play off"><Spinner size={18} /></span>
  {:else if waiting}
    <button type="button" class="play" aria-label="Télécharger le message vocal" use:tooltip={a.state === "failed" ? "Ce fichier n'a pas pu être enregistré, ou il est abîmé. Cliquer pour réessayer" : a.paused ? "Pas téléchargé ici. Cliquer pour le demander" : "En attente de l'appareil de l'expéditeur. Cliquer pour réessayer"} onclick={fetchIt}><Download size={18} /></button>
  {:else}
    <button type="button" class="play" aria-label={mine && player.playing ? "Mettre en pause" : "Lire le message vocal"} onclick={() => player.toggle(id, url!)}>
      {#if mine && player.playing}<Pause size={18} />{:else}<Play size={18} />{/if}
    </button>
  {/if}
  <Waveform peaks={a.voice?.peaks ?? []} progress={mine ? player.progress : 0} text={shown} onseek={url ? (at) => player.seek(id, url, at) : undefined} />
  <span class="time tabular">{shown}</span>
  {#if !waiting}
    <button type="button" class="rate tabular" aria-label="Vitesse de lecture : {String(player.rate).replace('.', ',')}×" use:tooltip={"Vitesse de lecture"} onclick={() => player.nextRate()}>{String(player.rate).replace(".", ",")}×</button>
  {/if}
</div>

<style>
  .voice {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 360px;
    max-width: 100%;
    height: 56px;
    margin-top: 4px;
    padding: 0 12px;
    border-radius: 28px;
    border: 1px solid var(--line-input);
    background: var(--bg-card);
  }
  .play {
    flex: none;
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 50%;
    background: var(--accent);
    color: var(--white);
    transition: background-color var(--t-fast) var(--ease);
  }
  .play:hover {
    background: var(--accent-hover);
  }
  .play.off {
    background: var(--bg-tab-selected);
  }
  .time {
    flex: none;
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
  .rate {
    flex: none;
    min-width: 36px;
    height: 24px;
    padding: 0 6px;
    border-radius: 12px;
    background: var(--bg-tab-selected);
    text-align: center;
    font-size: var(--fs-12);
    font-weight: 500;
    color: var(--text-normal);
  }
  .rate:hover {
    color: var(--text-strong);
  }
</style>
