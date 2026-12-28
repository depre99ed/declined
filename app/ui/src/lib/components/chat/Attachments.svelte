<!--
  Pièces jointes : grille d'images (ouvre une visionneuse), lecteur vidéo intégré, carte de fichier
  avec taille et états de transfert (envoi, téléchargement, en attente du pair, échec).
-->
<script lang="ts">
  import type { Attachment } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { vp } from "../../state/viewport.svelte";
  import { fileSize } from "../../util/format";
  import { tooltip } from "../../actions/tooltip";
  import { FileText, FileArchive, FileVideo, FileAudio, FileIcon, Download, X, RefreshCw, Clock, Play } from "../../icons";
  import Button from "../ui/Button.svelte";
  import ImageViewer from "./ImageViewer.svelte";
  import VoiceMessage from "./VoiceMessage.svelte";

  let { attachments }: { attachments: Attachment[] } = $props();
  const media = $derived(attachments.filter((a) => a.preview && (a.mime.startsWith("image/") || a.mime.startsWith("video/"))));
  const images = $derived(media.filter((a) => a.mime.startsWith("image/")));
  const videos = $derived(media.filter((a) => a.mime.startsWith("video/")));
  const voices = $derived(attachments.filter((a) => a.voice));
  const files = $derived(attachments.filter((a) => !media.includes(a) && !a.voice));
  let playing = $state<Record<string, boolean>>({});
  let videoError = $state<Record<string, boolean>>({});
  /** Dimensions lues dans la vidéo elle-même : l'expéditeur ne les connaît pas toujours. */
  let videoSize = $state<Record<string, { width: number; height: number }>>({});
  /** Même chose pour une image dont l'expéditeur n'a pas pu lire la taille (HEIC, AVIF, immense). */
  let imageSize = $state<Record<string, { width: number; height: number }>>({});
  function measure(a: Attachment, img: HTMLImageElement) {
    if (!a.width && img.naturalWidth) imageSize[a.id] = { width: img.naturalWidth, height: img.naturalHeight };
  }
  const still = (a: Attachment) => !a.preview?.mime.startsWith("video/");

  // Mosaïque de cinq images et plus : la première rangée prend le reste, les suivantes vont par trois.
  function span(i: number, n: number) {
    const head = n % 3;
    return i < head ? 6 / head : 2;
  }

  function iconFor(a: Attachment) {
    if (a.mime.startsWith("video/")) return FileVideo;
    if (a.mime.startsWith("audio/")) return FileAudio;
    if (a.mime.includes("zip") || a.mime.includes("compressed")) return FileArchive;
    if (a.mime.includes("pdf") || a.mime.startsWith("text/")) return FileText;
    return FileIcon;
  }

  async function save(a: Attachment) {
    try {
      await core.backend.saveAttachment({ attachmentId: a.id });
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }

  // Le cœur laisse « en attente » les fichiers au-dessus du seuil automatique : à moi de les demander.
  const manual = (a: Attachment) => a.state === "waiting_peer" && (a.paused || !!a.held);
  const big = (a: Attachment) => a.size > (core.settings?.autoVideoMaxMb ?? 200) * 1024 * 1024;
  const why = (a: Attachment) => (a.paused ? "pas téléchargé ici" : vp.mobile && a.mime.startsWith("video/") && !big(a) ? "arrivera toute seule en Wi-Fi" : "au-dessus de ta limite de téléchargement automatique");
  async function download(a: Attachment) {
    try {
      await core.backend.downloadAttachment({ attachmentId: a.id });
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }

  // Dimensions façon Discord : 550 sur 350 au plus. La hauteur suit la largeur (`aspect-ratio`) : sur un écran
  // étroit, l'image rétrécit en entier au lieu d'être coupée sur le côté.
  function fit(a: Attachment, maxW: number, maxH = 350) {
    const w = a.width ?? a.preview?.width ?? 400;
    const h = a.height ?? a.preview?.height ?? 300;
    const r = Math.min(1, maxW / w, maxH / h);
    return { w: Math.round(w * r), ratio: `${w} / ${h}` };
  }
</script>

{#if images.length}
  <div class="grid {images.length > 4 ? 'many' : `n${images.length}`}">
    {#each images as a, i (a.id)}
      {@const d = images.length === 1 ? fit({ ...a, ...imageSize[a.id] }, 550) : null}
      <button
        type="button"
        class="img"
        style:width={d ? `${d.w}px` : undefined}
        style:grid-column={images.length > 4 ? `span ${span(i, images.length)}` : undefined}
        style:aspect-ratio={d ? d.ratio : images.length > 4 && span(i, images.length) === 6 ? "2" : undefined}
        aria-label="Ouvrir l'image {a.name}"
        onclick={() => ui.openModal(ImageViewer, { images, index: i })}
      >
        <img src={a.preview!.url} alt={a.name} draggable="false" loading="lazy" onload={(e) => measure(a, e.currentTarget as HTMLImageElement)} />
        {#if a.state === "uploading" || a.state === "downloading"}
          <span class="prog"><span style:width="{a.progress * 100}%"></span></span>
        {/if}
      </button>
    {/each}
  </div>
{/if}

{#each videos as v (v.id)}
  {@const d = fit({ ...v, ...videoSize[v.id] }, 550)}
  <div class="video" style:width="{d.w}px" style:aspect-ratio={d.ratio}>
    {#if playing[v.id] && !videoError[v.id]}
      <!-- svelte-ignore a11y_media_has_caption -->
      <video src={v.preview?.url} controls autoplay onerror={() => (videoError[v.id] = true)}></video>
    {:else}
      {#if still(v)}
        <img src={v.preview?.url} alt="" onerror={(e) => ((e.currentTarget as HTMLElement).style.visibility = "hidden")} />
      {:else}
        <!-- Première image de la vidéo ; fond noir si ce PC ne sait pas la lire. -->
        <video src="{v.preview?.url}#t=0.1" preload="metadata" muted tabindex="-1" aria-hidden="true" onloadedmetadata={(e) => e.currentTarget.videoWidth && (videoSize[v.id] = { width: e.currentTarget.videoWidth, height: e.currentTarget.videoHeight })}></video>
      {/if}
      {#if videoError[v.id]}
        <span class="verr">Lecture impossible : la vidéo n'est pas encore disponible sur cet appareil.</span>
      {:else}
        <button class="play" type="button" aria-label="Lire {v.name}" onclick={() => (playing[v.id] = true)}><Play size={28} fill="currentColor" /></button>
      {/if}
      <span class="vname">{v.name} · {fileSize(v.size)}</span>
    {/if}
  </div>
{/each}

{#each voices as a (a.id)}<VoiceMessage attachment={a} />{/each}

{#each files as a (a.id)}
  {@const Icon = iconFor(a)}
  <div class="file" class:failed={a.state === "failed"}>
    <span class="ficon"><Icon size={36} strokeWidth={1.5} /></span>
    <div class="finfo">
      <button class="fname ellipsis" type="button" disabled={a.state !== "available"} onclick={() => save(a)}>{a.name}</button>
      {#if a.state === "available"}
        <span class="fsize">{fileSize(a.size)}</span>
      {:else if a.state === "uploading" || a.state === "downloading"}
        <span class="bar"><span style:width="{a.progress * 100}%"></span></span>
        <span class="fsize tabular">{a.state === "uploading" ? "Envoi" : "Téléchargement"} · {fileSize(a.size * a.progress)} sur {fileSize(a.size)}</span>
      {:else if manual(a)}
        <span class="fsize">{fileSize(a.size)} · {why(a)}</span>
      {:else if a.state === "waiting_peer"}
        <span class="fsize"><Clock size={12} /> En attente de l'appareil de l'expéditeur</span>
      {:else}
        <span class="fsize err">Échec du transfert</span>
      {/if}
    </div>
    {#if manual(a)}
      <Button size="sm" variant="secondary" onclick={() => download(a)}>Télécharger</Button>
    {:else if a.state === "available"}
      <button class="fbtn" type="button" aria-label="Enregistrer {a.name}" use:tooltip={"Enregistrer sous"} onclick={() => save(a)}><Download size={20} /></button>
    {:else if a.state === "uploading" || a.state === "downloading"}
      <button class="fbtn" type="button" aria-label="Annuler le transfert" use:tooltip={"Annuler"} onclick={() => core.backend.cancelTransfer({ attachmentId: a.id })}><X size={20} /></button>
    {:else if a.state === "failed"}
      <button class="fbtn" type="button" aria-label="Réessayer" use:tooltip={"Réessayer"} onclick={() => download(a)}><RefreshCw size={20} /></button>
    {/if}
  </div>
{/each}

<style>
  .grid {
    display: grid;
    gap: 4px;
    max-width: 550px;
    margin-top: 4px;
    border-radius: var(--r-8);
    overflow: hidden;
  }
  .grid.n1 {
    grid-template-columns: minmax(0, 1fr);
  }
  .grid.n2 {
    grid-template-columns: 1fr 1fr;
    grid-template-rows: minmax(0, 1fr);
    aspect-ratio: 550 / 280;
  }
  .grid.n3 {
    grid-template-columns: 2fr 1fr;
    grid-template-rows: repeat(2, minmax(0, 1fr));
    aspect-ratio: 550 / 350;
  }
  .grid.n3 .img:first-child {
    grid-row: span 2;
  }
  .grid.n4 {
    grid-template-columns: 1fr 1fr;
    grid-template-rows: repeat(2, minmax(0, 1fr));
    aspect-ratio: 550 / 350;
  }
  .grid.many {
    grid-template-columns: repeat(6, 1fr);
  }
  .grid.many .img {
    aspect-ratio: 1;
  }
  .img {
    position: relative;
    display: block;
    min-height: 0;
    overflow: hidden;
    border-radius: 0;
    background: var(--bg-hover);
    cursor: zoom-in;
  }
  .grid.n1 .img {
    max-width: 100%;
    border-radius: var(--r-8);
  }
  .img img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .prog {
    position: absolute;
    left: 8px;
    right: 8px;
    bottom: 8px;
    height: 4px;
    border-radius: 2px;
    background: rgba(0, 0, 0, 0.5);
  }
  .prog span,
  .bar span {
    display: block;
    height: 100%;
    border-radius: 2px;
    background: var(--accent);
    transition: width var(--t-mid) var(--ease);
  }
  .video {
    position: relative;
    margin-top: 4px;
    max-width: 100%;
    border-radius: var(--r-8);
    overflow: hidden;
    background: #000;
  }
  .video img,
  .video video {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .video video:fullscreen {
    object-fit: contain;
  }
  .play {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 56px;
    height: 56px;
    margin: -28px 0 0 -28px;
    border-radius: 50%;
    background: rgba(0, 0, 0, 0.6);
    color: var(--white);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .play:hover {
    background: rgba(0, 0, 0, 0.8);
  }
  .vname {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    padding: 8px 12px;
    font-size: var(--fs-12);
    color: var(--white);
    background: rgba(0, 0, 0, 0.45);
  }
  .verr {
    position: absolute;
    left: 12px;
    right: 12px;
    bottom: 12px;
    padding: 8px;
    border-radius: var(--r-4);
    background: rgba(0, 0, 0, 0.7);
    font-size: var(--fs-12);
    color: var(--white);
  }
  .file {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 432px;
    max-width: 100%;
    margin-top: 4px;
    padding: 12px;
    border-radius: var(--r-8);
    border: 1px solid var(--line-input);
    background: var(--bg-card);
  }
  .file.failed {
    border-color: var(--danger);
  }
  .ficon {
    display: flex;
    color: var(--accent-text);
    flex: none;
  }
  .finfo {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .fname {
    font-size: var(--fs-16);
    font-weight: 400;
    color: var(--link);
    text-align: left;
    max-width: 100%;
  }
  .fname:hover:not(:disabled) {
    text-decoration: underline;
  }
  .fname:disabled {
    color: var(--text-normal);
    cursor: default;
  }
  .fsize {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
  .fsize.err {
    color: var(--danger-text);
  }
  .bar {
    height: 6px;
    border-radius: 3px;
    background: var(--interactive-muted);
    overflow: hidden;
  }
  .fbtn {
    display: flex;
    color: var(--interactive-normal);
    border-radius: var(--r-4);
  }
  .fbtn:hover {
    color: var(--interactive-hover);
  }
</style>
