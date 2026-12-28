<!-- Un composant de message, et ceux qu'il contient. -->
<script lang="ts">
  import type { Attachment, Id, RichPart, RichSelect } from "../../api/types";
  import { bots } from "../../state/bots.svelte";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { fileSize } from "../../util/format";
  import { ChevronDown, ChevronRight, Ellipsis, ExternalLink, FileIcon } from "../../icons";
  import ExternalLinkModal from "../chat/ExternalLinkModal.svelte";
  import ImageViewer from "../chat/ImageViewer.svelte";
  import Markdown from "../chat/Markdown.svelte";
  import Spinner from "../ui/Spinner.svelte";
  import PartEmoji from "./PartEmoji.svelte";
  import PickButton from "./PickButton.svelte";
  import { picks, type Pick } from "./picks";
  import Self from "./RichPart.svelte";

  let { part: p, messageId, botId, channelId, serverId, attachments }: { part: RichPart; messageId: Id; botId: Id; channelId: Id; serverId: Id | null; attachments: Attachment[] } = $props();
  const ctx = $derived({ messageId, botId, channelId, serverId, attachments });
  const file = (m: string) => attachments.find((a) => `attachment://${a.name}` === m);
  const press = (id: string, values: string[] = []) => void bots.press(channelId, botId, messageId, id, values);
  const busy = (id: string) => bots.busy.has(`${messageId}/${id}`);
  let revealed = $state(false);
  // svelte-ignore state_referenced_locally
  let open = $state(p.type === "collapsible" && p.open);
  let uncovered = $state<Record<string, boolean>>({});

  const items = (s: RichSelect): Pick[] =>
    s.type === "select"
      ? (s.options ?? []).map((o) => ({ value: o.value, label: o.label, sub: o.description, emoji: o.emoji }))
      : picks(s.type === "userSelect" ? "user" : s.type === "roleSelect" ? "role" : s.type === "channelSelect" ? "channel" : "mentionable", serverId, core.dm(channelId));
  const first = (s: RichSelect) => s.values ?? (s.options ?? []).filter((o) => o.default).map((o) => o.value);
  function more(e: MouseEvent, l: { id: string; label: string; emoji?: string; danger: boolean }[]) {
    ui.openMenuAt((e.currentTarget as HTMLElement).getBoundingClientRect(), l.map((i) => ({ label: i.emoji && !i.emoji.startsWith("<") ? `${i.emoji} ${i.label}` : i.label, danger: i.danger, onclick: () => press(i.id) })), "Actions");
  }
</script>

{#snippet picture(m: { media: string; description?: string; spoiler: boolean }, cls: string)}
  {@const a = file(m.media)}
  {#if a?.preview}
    <button type="button" class={cls} class:covered={m.spoiler && !uncovered[m.media]} aria-label={m.description || a.name} onclick={() => (m.spoiler && !uncovered[m.media] ? (uncovered[m.media] = true) : ui.openModal(ImageViewer, { images: [a], index: 0 }))}>
      <img src={a.preview.url} alt={m.description ?? ""} loading="lazy" />
      {#if m.spoiler && !uncovered[m.media]}<span class="cover">Révéler</span>{/if}
    </button>
  {/if}
{/snippet}

{#if p.type === "row"}
  <div class="row">{#each p.components as c, i (i)}<Self part={c} {...ctx} />{/each}</div>
{:else if p.type === "button"}
  <button type="button" class="btn {p.style}" disabled={p.disabled || (!!p.id && busy(p.id))} onclick={() => (p.url ? ui.openModal(ExternalLinkModal, { href: p.url }) : press(p.id!))}>
    {#if p.id && busy(p.id)}<Spinner size={16} />{:else if p.emoji}<PartEmoji value={p.emoji} />{/if}
    {#if p.label}<span class="ellipsis">{p.label}</span>{/if}
    {#if p.url}<ExternalLink size={14} />{/if}
  </button>
{:else if p.type === "menu"}
  <button type="button" class="btn secondary" aria-label="Autres actions" data-menu-trigger onclick={(e) => more(e, p.items)}><Ellipsis size={18} /></button>
{:else if p.type === "text"}
  <div class="md"><Markdown content={p.content} {serverId} /></div>
{:else if p.type === "section"}
  <div class="section"><div class="md">{#each p.texts as t, i (i)}<Markdown content={t} {serverId} />{/each}</div><Self part={p.accessory} {...ctx} /></div>
{:else if p.type === "thumbnail"}
  {@render picture(p, "thumb")}
{:else if p.type === "gallery"}
  <div class="gallery" class:one={p.items.length === 1}>{#each p.items as m, i (i)}{@render picture(m, "pic")}{/each}</div>
{:else if p.type === "file"}
  {@const a = file(p.media)}
  {#if a}<button type="button" class="file" onclick={() => void core.backend.saveAttachment({ attachmentId: a.id })}><FileIcon size={24} /><span class="ellipsis">{a.name}</span><span class="sz">{fileSize(a.size)}</span></button>{/if}
{:else if p.type === "separator"}
  <div class="sep" class:line={p.line} class:large={p.large} role="separator"></div>
{:else if p.type === "container"}
  <div class="box" class:hidden={p.spoiler && !revealed} style:border-left-color={p.color}>
    {#each p.components as c, i (i)}<Self part={c} {...ctx} />{/each}
    {#if p.spoiler && !revealed}<button type="button" class="reveal" onclick={() => (revealed = true)}>Révéler</button>{/if}
  </div>
{:else if p.type === "collapsible"}
  <div class="fold">
    <button type="button" class="fh" aria-expanded={open} onclick={() => (open = !open)}>{#if open}<ChevronDown size={18} />{:else}<ChevronRight size={18} />{/if}{p.label}</button>
    {#if open}<div class="fb">{#each p.components as c, i (i)}<Self part={c} {...ctx} />{/each}</div>{/if}
  </div>
{:else if p.type === "select" || p.type === "userSelect" || p.type === "roleSelect" || p.type === "mentionableSelect" || p.type === "channelSelect"}
  <PickButton label={p.placeholder ?? "Choix"} placeholder={p.placeholder ?? "Choisis"} items={items(p)} value={first(p)} min={p.min} max={p.max} disabled={p.disabled || busy(p.id)} onpick={(v) => press(p.id, v)} />
{/if}

<style>
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-width: 44px;
    max-width: 100%;
    height: 34px;
    padding: 0 14px;
    border: 1px solid transparent;
    border-radius: var(--r-8);
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--white);
  }
  .btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .primary {
    background: var(--accent);
  }
  .secondary,
  .link {
    border-color: var(--line-input);
    background: var(--bg-card);
    color: var(--text-normal);
  }
  .secondary:hover:not(:disabled),
  .link:hover:not(:disabled) {
    background: var(--bg-hover);
  }
  .success {
    background: color-mix(in srgb, var(--success) 78%, black);
  }
  .danger {
    background: var(--danger);
  }
  .primary:hover:not(:disabled),
  .success:hover:not(:disabled),
  .danger:hover:not(:disabled) {
    filter: brightness(1.1);
  }
  .md {
    min-width: 0;
    flex: 1;
  }
  .section {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
  }
  .thumb,
  .pic {
    position: relative;
    display: block;
    overflow: hidden;
    border-radius: var(--r-8);
    background: var(--bg-hover);
    cursor: zoom-in;
  }
  .thumb {
    flex: none;
    width: 80px;
    height: 80px;
  }
  .gallery {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
    gap: 4px;
  }
  .pic {
    aspect-ratio: 1;
  }
  .one .pic {
    aspect-ratio: auto;
    max-height: 350px;
  }
  .thumb img,
  .pic img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .one .pic img {
    object-fit: contain;
    max-height: 350px;
  }
  .covered img {
    filter: blur(28px);
  }
  .cover {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--white);
  }
  .file {
    display: flex;
    align-items: center;
    gap: 8px;
    max-width: 100%;
    padding: 10px 12px;
    border: 1px solid var(--line-input);
    border-radius: var(--r-8);
    color: var(--link);
  }
  .sz {
    flex: none;
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
  .sep {
    height: 8px;
  }
  .sep.large {
    height: 24px;
  }
  .sep.line {
    background: linear-gradient(var(--line), var(--line)) center / 100% 1px no-repeat;
  }
  .box {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 16px;
    border: 1px solid var(--line);
    border-left: 4px solid var(--line-input);
    border-radius: var(--r-8);
    background: var(--bg-card);
  }
  .box.hidden > :global(*:not(.reveal)) {
    filter: blur(14px);
    pointer-events: none;
    user-select: none;
  }
  .reveal {
    position: absolute;
    inset: 0;
    font-weight: 500;
    color: var(--white);
  }
  .fold {
    border: 1px solid var(--line);
    border-radius: var(--r-8);
  }
  .fh {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    padding: 10px 12px;
    font-size: var(--fs-14);
    font-weight: 500;
    text-align: left;
    color: var(--text-normal);
  }
  .fb {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 0 12px 12px;
  }
</style>
