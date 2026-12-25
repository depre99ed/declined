<!--
  Panneau de la zone de saisie, à la place du clavier et de la même hauteur : photos et actions (« + »), ou émojis et
  autocollants. Se ferme en le tirant vers le bas ; la recherche l'agrandit.
-->
<script lang="ts">
  import type { Component } from "svelte";
  import type { EmojiRef } from "../../api/types";
  import { dragDown } from "../../actions/dragDown";
  import { pushLayer } from "../../state/layers";
  import { vp } from "../../state/viewport.svelte";
  import { Camera, Images } from "../../icons";
  import { core, errorText } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { isPhone } from "../../util/platform";
  import EmojiPicker from "../chat/EmojiPicker.svelte";
  import StickerPicker from "../chat/StickerPicker.svelte";

  export type PanelKind = "more" | "emoji" | "stickers";
  type Action = { label: string; icon: Component<any>; onclick: () => void };
  let {
    kind = $bindable(),
    serverId = null,
    persona = false,
    stickers = true,
    actions = [],
    onemoji,
    onsticker,
    onphotos,
    onpaths,
    onclose,
  }: {
    kind: PanelKind;
    serverId?: string | null;
    persona?: boolean;
    stickers?: boolean;
    actions?: Action[];
    onemoji: (e: EmojiRef) => void;
    onsticker: (id: string, from?: string) => void;
    /** Absent : pas le droit de joindre un fichier ici. */
    onphotos?: (files: File[]) => void;
    onpaths?: (paths: string[]) => void;
    onclose: () => void;
  } = $props();

  $effect(() => pushLayer(onclose));
  let searching = $state(false);
  const height = $derived(Math.max(0, Math.min(vp.keyboardHeight, vp.height * 0.62) - vp.covered));

  /** Android : le sélecteur du système et l'appareil photo, sans passer les fichiers par la page ni en laisser de copie. */
  async function native(camera: boolean) {
    try {
      if (camera) {
        const photo = await core.backend.phoneCamera();
        if (photo) onphotos?.([photo]);
      } else {
        const paths = await core.backend.phonePhotos();
        if (paths.length) onpaths?.(paths);
      }
    } catch (e) {
      ui.toast("error", errorText(e));
    }
  }

  function picked(e: Event & { currentTarget: HTMLInputElement }) {
    const list = Array.from(e.currentTarget.files ?? []);
    e.currentTarget.value = "";
    if (list.length) onphotos?.(list);
  }
</script>

<div
  class={["panel", { full: searching }]}
  style:height={searching ? undefined : height + "px"}
  role="dialog"
  aria-label={kind === "more" ? "Photos et actions" : "Émojis et autocollants"}
  use:dragDown={{ onclose }}
  onfocusin={(e) => (searching = (e.target as Element).matches("input:not([type=file])"))}
  onfocusout={() => (searching = false)}
>
  <div class="handle" aria-hidden="true"></div>
  {#if kind === "more"}
    <div class="photos">
      {#if onphotos}
        <span class="art"><Images size={40} /></span>
        <p>Choisis des photos ou des vidéos. Le lieu et l'appareil sont effacés avant l'envoi.</p>
        {#if isPhone}<button type="button" class="cam" onclick={() => native(true)}><Camera size={18} />Prendre une photo</button>
        {:else}<label class="cam"><Camera size={18} />Prendre une photo<input type="file" accept="image/*" capture="environment" onchange={picked} /></label>{/if}
      {:else}
        <p>Tu n'as pas la permission de joindre des fichiers ici.</p>
      {/if}
    </div>
    <div class="bar">
      {#if onphotos && isPhone}<button type="button" class="act" onclick={() => native(false)}><Images size={24} /><span>Photos</span></button>
      {:else if onphotos}<label class="act"><Images size={24} /><span>Photos</span><input type="file" accept="image/*,video/*" multiple onchange={picked} /></label>{/if}
      {#each actions as a (a.label)}
        <button type="button" class="act" onclick={a.onclick}><a.icon size={24} /><span class="ellipsis">{a.label}</span></button>
      {/each}
    </div>
  {:else}
    {#if stickers}
      <div class="seg" role="tablist" aria-label="Émojis ou autocollants">
        <button type="button" role="tab" aria-selected={kind === "emoji"} class={{ on: kind === "emoji" }} onclick={() => (kind = "emoji")}>Émoji</button>
        <button type="button" role="tab" aria-selected={kind === "stickers"} class={{ on: kind === "stickers" }} onclick={() => (kind = "stickers")}>Autocollants</button>
      </div>
    {/if}
    {#if kind === "emoji"}
      <EmojiPicker {serverId} onpick={(e) => onemoji(e)} />
    {:else}
      <StickerPicker {serverId} {persona} onpick={onsticker} onadd={() => {}} />
    {/if}
  {/if}
</div>

<style>
  .panel {
    position: relative;
    flex: none;
    display: flex;
    flex-direction: column;
    border-radius: var(--m-r-sheet) var(--m-r-sheet) 0 0;
    background: var(--wash, none) var(--m-sheet);
    overflow: hidden;
  }
  /* Recherche au clavier : le panneau prend toute la conversation. */
  .full {
    position: absolute;
    inset: 0;
    z-index: 10;
    border-radius: 0;
  }
  .handle {
    flex: none;
    width: 31px;
    height: 4px;
    margin: 8px auto 4px;
    border-radius: 2px;
    background: var(--m-handle-strong);
  }
  .seg {
    flex: none;
    display: flex;
    gap: 4px;
    height: 42px;
    margin: 0 8px 8px;
    padding: 4px;
    border-radius: var(--m-r);
    background: var(--m-tile);
  }
  .seg button {
    flex: 1;
    border-radius: 9px;
    font-size: var(--fs-14);
    font-weight: 500;
    text-align: center;
    color: var(--interactive-normal);
  }
  .seg .on {
    background: var(--m-seg-on);
    color: var(--text-normal);
  }
  .photos {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 14px;
    padding: 0 16px;
    text-align: center;
  }
  .art {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 72px;
    height: 72px;
    border-radius: 50%;
    background: var(--m-tile);
    color: var(--interactive-normal);
  }
  p {
    font-size: var(--fs-14);
    font-weight: 500;
    line-height: calc(18px * var(--font-scale));
    color: var(--interactive-normal);
  }
  input[type="file"] {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
  }
  .cam {
    position: relative;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 13px;
    border-radius: var(--r-8);
    background: var(--accent);
    color: var(--white);
    font-size: var(--fs-14);
    font-weight: 600;
  }
  .cam::after {
    content: "";
    position: absolute;
    inset: -6px;
  }
  .bar {
    flex: none;
    display: flex;
    height: 70px;
    margin: 8px 29px max(12px, var(--safe-b));
    padding: 0 4px;
    border: 1px solid #1f1f22;
    border-radius: 20px;
    background: #121214;
  }
  :global([data-theme="dark"]) .bar {
    border-color: #3a3c42;
    background: #232428;
  }
  .act {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    font-size: var(--fs-12);
    font-weight: 500;
    line-height: calc(16px * var(--font-scale));
    color: var(--text-normal);
  }
  .act span {
    max-width: 100%;
  }
  .act:active {
    color: var(--white);
  }
  @media (max-height: 640px) {
    .art {
      display: none;
    }
  }
</style>
