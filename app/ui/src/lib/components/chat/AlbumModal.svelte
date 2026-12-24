<!-- Album d'une conversation : photos et vidéos, des plus récentes aux plus anciennes, par mois. -->
<script lang="ts">
  import { tick, untrack } from "svelte";
  import type { Attachment, CoreEvent, MediaItem } from "../../api/types";
  import { core, errorText } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { clock, fullDate } from "../../util/format";
  import { Images, ImageIcon, Play, Download, ArrowUpRight } from "../../icons";
  import Modal from "../ui/Modal.svelte";
  import Button from "../ui/Button.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import EmptyState from "../ui/EmptyState.svelte";
  import ImageViewer from "./ImageViewer.svelte";

  let { channelId, serverId, onclose }: { channelId: string; serverId: string | null; onclose: () => void } = $props();

  let items = $state<MediaItem[]>([]);
  let next = $state<string | null>(null);
  let loading = $state(true);
  let failed = $state("");
  let viewing = $state<string | null>(null);
  let box = $state<HTMLDivElement>();

  const key = (i: MediaItem) => `${i.messageId}/${i.attachment.id}`;
  const ready = (i: MediaItem) => i.attachment.state === "available" && !!i.attachment.preview;
  const shown = $derived(items.filter(ready));
  const shownFiles = $derived(shown.map((i) => i.attachment));
  const months = $derived.by(() => {
    const out: { label: string; items: MediaItem[] }[] = [];
    for (const i of items) {
      const label = new Date(i.createdAt).toLocaleDateString("fr-FR", { month: "long", year: "numeric" });
      if (out.at(-1)?.label === label) out.at(-1)!.items.push(i);
      else out.push({ label, items: [i] });
    }
    return out;
  });

  async function load(first = false) {
    if (!first && (loading || !next)) return;
    loading = true;
    failed = "";
    try {
      const page = await core.backend.listMedia({ channelId, before: first ? undefined : next!, limit: 30 });
      items = first ? page.items : [...items, ...page.items];
      next = page.nextBefore;
    } catch (e) {
      failed = errorText(e);
    } finally {
      loading = false;
    }
    await tick();
    // La page ne remplit pas la fenêtre : rien à faire défiler, on prend la suite tout de suite.
    if (!failed && next && box && box.scrollHeight <= box.clientHeight) void load();
  }

  function scrolled() {
    if (box && box.scrollHeight - box.scrollTop - box.clientHeight < 240) void load();
  }

  function onEvent(e: CoreEvent) {
    if (e.type === "transfer.progress") {
      for (const i of items) {
        if (i.attachment.id !== e.attachmentId) continue;
        i.attachment.state = e.state;
        i.attachment.progress = e.progress;
      }
    } else if (e.type === "message.deleted" && e.channelId === channelId) {
      items = items.filter((i) => i.messageId !== e.messageId);
    } else if (e.type === "message.updated" && e.message.channelId === channelId) {
      // Le fichier est arrivé : son adresse devient lisible.
      for (const i of items) {
        const a = i.messageId === e.message.id && e.message.attachments.find((x) => x.id === i.attachment.id);
        if (a) i.attachment = a;
      }
    }
  }

  $effect(() => {
    const stop = untrack(() => {
      void load(true);
      return core.backend.subscribe(onEvent);
    });
    return stop;
  });

  async function open(i: MediaItem) {
    if (ready(i)) {
      viewing = key(i);
    } else if (i.attachment.state !== "downloading") {
      try {
        await core.backend.downloadAttachment({ attachmentId: i.attachment.id });
      } catch (e) {
        ui.toast("error", errorText(e));
      }
    }
  }

  function jump(item: MediaItem) {
    viewing = null;
    onclose();
    nav.jumpTo(channelId, item.messageId);
  }
  const jumpFile = (a: Attachment) => {
    const item = shown.find((i) => i.attachment === a || i.attachment.id === a.id);
    if (item) jump(item);
  };

  /** La vraie photo si elle est là et pas énorme, sinon la petite image reçue avec le message. */
  const picture = (i: MediaItem) => (ready(i) && !i.attachment.mime.startsWith("video/") && i.attachment.size < 12 << 20 ? i.attachment.preview!.url : i.thumb);
  const kind = (i: MediaItem) => (i.attachment.mime.startsWith("video/") ? "Vidéo" : "Photo");
  const label = (i: MediaItem) => `${kind(i)} de ${core.displayName(i.authorId, serverId)}, ${fullDate(i.createdAt)}${ready(i) ? "" : " (à télécharger)"}`;
</script>

<Modal title="Album" size="lg" {onclose}>
  <div class="box scroll-thin" bind:this={box} onscroll={scrolled}>
    {#each months as month (month.label)}
      <h3>{month.label}</h3>
      <div class="grid">
        {#each month.items as i (key(i))}
          <div class="cell">
            <button type="button" class="tile" aria-label={label(i)} onclick={() => open(i)}>
              {#if picture(i)}
                <img src={picture(i)} alt="" loading="lazy" decoding="async" draggable="false" />
              {:else if i.attachment.mime.startsWith("video/") && ready(i)}
                <video src="{i.attachment.preview?.url}#t=0.1" preload="metadata" muted tabindex="-1" aria-hidden="true"></video>
              {:else if !i.attachment.mime.startsWith("video/")}
                <ImageIcon size={24} />
              {/if}
              {#if i.attachment.mime.startsWith("video/")}
                <span class="badge tabular"><Play size={12} />{#if i.attachment.durationMs}{clock(i.attachment.durationMs)}{:else}Vidéo{/if}</span>
              {/if}
              {#if !ready(i)}
                <span class="dl"><Download size={16} /></span>
                {#if i.attachment.state === "downloading"}<span class="prog"><span style:width="{i.attachment.progress * 100}%"></span></span>{/if}
              {/if}
            </button>
            <button type="button" class="go" aria-label="Aller au message" title="Aller au message" onclick={() => jump(i)}><ArrowUpRight size={16} /></button>
          </div>
        {/each}
      </div>
    {/each}

    {#if loading}
      <div class="state"><Spinner label="Chargement" /></div>
    {:else if failed}
      <EmptyState tone="error" title="Album indisponible" text={failed}>
        <Button size="sm" variant="secondary" onclick={() => load(!items.length)}>Réessayer</Button>
      </EmptyState>
    {:else if !items.length}
      <EmptyState icon={Images} title="Aucune photo ni vidéo" text="Ce qui sera envoyé dans cette conversation apparaîtra ici." />
    {:else if next}
      <div class="state"><Button size="sm" variant="secondary" onclick={() => load()}>Voir plus</Button></div>
    {/if}
  </div>
</Modal>

{#if viewing !== null && shown.some((i) => key(i) === viewing)}
  <ImageViewer
    images={shownFiles}
    index={shown.findIndex((i) => key(i) === viewing)}
    onjump={jumpFile}
    onshow={(n) => n >= shown.length - 3 && untrack(() => void load())}
    onclose={() => (viewing = null)}
  />
{/if}

<style>
  .box {
    height: 60vh;
    overflow-y: auto;
  }
  h3 {
    margin: 16px 0 8px;
    font-size: var(--fs-14);
    font-weight: 600;
    color: var(--text-strong);
  }
  h3:first-child {
    margin-top: 0;
  }
  h3::first-letter {
    text-transform: uppercase;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(120px, 1fr));
    gap: 4px;
  }
  .cell {
    position: relative;
  }
  .tile {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    aspect-ratio: 1;
    overflow: hidden;
    border-radius: var(--r-4);
    background: var(--bg-hover);
    color: var(--interactive-normal);
  }
  .tile img,
  .tile video {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .badge,
  .dl,
  .go {
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(0, 0, 0, 0.7);
    color: var(--white);
    border-radius: var(--r-4);
  }
  .badge {
    position: absolute;
    left: 4px;
    bottom: 4px;
    gap: 4px;
    padding: 2px 6px;
    font-size: var(--fs-12);
  }
  .dl {
    position: absolute;
    right: 4px;
    bottom: 4px;
    width: 24px;
    height: 24px;
  }
  .go {
    position: absolute;
    top: 4px;
    right: 4px;
    width: 28px;
    height: 28px;
    opacity: 0;
    transition: opacity var(--t-mid) var(--ease);
  }
  .cell:hover .go,
  .go:focus-visible {
    opacity: 1;
  }
  .prog {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 2px;
    background: var(--line);
  }
  .prog span {
    display: block;
    height: 100%;
    background: var(--accent);
  }
  .state {
    display: flex;
    justify-content: center;
    padding: 16px;
  }
  @media (prefers-reduced-motion: reduce) {
    .go {
      transition: none;
    }
  }
</style>
