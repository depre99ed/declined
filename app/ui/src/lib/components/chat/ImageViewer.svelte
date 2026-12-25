<!-- Visionneuse d'images (plein écran, flèches pour naviguer, Échap pour fermer). -->
<script lang="ts">
  import { vp } from "../../state/viewport.svelte";
  import type { Attachment } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { fileSize } from "../../util/format";
  import { trapFocus } from "../../actions/trapFocus";
  import { pushLayer } from "../../state/layers";
  import { X, ChevronLeft, ChevronRight, Download, ArrowUpRight } from "../../icons";
  let {
    images,
    index = 0,
    onclose,
    onjump,
    onshow,
  }: {
    images: Attachment[];
    index?: number;
    onclose: () => void;
    /** Album : bouton « Aller au message » du fichier montré. */
    onjump?: (a: Attachment) => void;
    onshow?: (i: number) => void;
  } = $props();
  let i = $state(index);
  const cur = $derived(images[Math.min(i, images.length - 1)]);
  const video = $derived(cur?.mime.startsWith("video/"));
  let broken = $state<string | null>(null);
  $effect(() => onshow?.(i));

  $effect(() => pushLayer(onclose));
  function key(e: KeyboardEvent) {
    if ((e.target as Element | null)?.closest?.("video")) return; // les flèches avancent la vidéo
    if (e.key === "ArrowRight") i = (i + 1) % images.length;
    if (e.key === "ArrowLeft") i = (i - 1 + images.length) % images.length;
  }
</script>

<svelte:window onkeydown={key} />

<div class="viewer" role="dialog" aria-modal="true" aria-label="Visionneuse d'images" use:trapFocus>
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="bg" onclick={onclose}></div>
  {#if video}
    {#if broken === cur.id}
      <p class="broken" role="alert">{vp.mobile ? "Ce téléphone" : "Ce PC"} ne sait pas lire cette vidéo. Télécharge-la pour l'ouvrir ailleurs.</p>
    {:else}
      {#key cur.id}
        <!-- svelte-ignore a11y_media_has_caption -->
        <video src={cur.preview?.url} controls autoplay onerror={() => (broken = cur.id)}></video>
      {/key}
    {/if}
  {:else}
    <img src={cur.preview?.url} alt={cur.name} />
  {/if}
  <div class="bar">
    <span class="name">{cur.name} · {fileSize(cur.size)}</span>
    {#if onjump}<button type="button" class="jump" onclick={() => onjump(cur)}><ArrowUpRight size={18} /> Aller au message</button>{/if}
    <button type="button" aria-label="Télécharger" onclick={() => core.backend.saveAttachment({ attachmentId: cur.id })}><Download size={20} /></button>
    <button type="button" aria-label="Fermer" data-autofocus onclick={onclose}><X size={20} /></button>
  </div>
  {#if images.length > 1}
    <button class="nav l" type="button" aria-label={onjump ? "Précédent" : "Image précédente"} onclick={() => (i = (i - 1 + images.length) % images.length)}><ChevronLeft size={28} /></button>
    <button class="nav r" type="button" aria-label={onjump ? "Suivant" : "Image suivante"} onclick={() => (i = (i + 1) % images.length)}><ChevronRight size={28} /></button>
  {/if}
</div>

<style>
  .viewer {
    position: fixed;
    inset: 0;
    z-index: 250;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .bg {
    position: absolute;
    inset: 0;
    background: rgba(0, 0, 0, 0.9);
  }
  .broken {
    position: relative;
    color: var(--text-normal);
    font-size: var(--fs-14);
  }
  .bar .jump {
    width: auto;
    gap: 6px;
    padding: 0 14px;
    border-radius: var(--r-8);
    font-size: var(--fs-14);
    font-weight: 500;
  }
  img,
  video {
    position: relative;
    max-width: 85vw;
    max-height: 80vh;
    border-radius: var(--r-8);
  }
  .bar {
    position: absolute;
    top: 16px;
    right: 16px;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .name {
    font-size: var(--fs-14);
    color: var(--text-normal);
    margin-right: 8px;
  }
  .bar button,
  .nav {
    width: 40px;
    height: 40px;
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.08);
    color: var(--white);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .bar button:hover,
  .nav:hover {
    background: rgba(255, 255, 255, 0.16);
  }
  .nav {
    position: absolute;
    top: 50%;
    width: 48px;
    height: 48px;
  }
  .l {
    left: 24px;
  }
  .r {
    right: 24px;
  }
</style>
