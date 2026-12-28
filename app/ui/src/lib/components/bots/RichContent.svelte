<!-- Encarts et composants d'un bot ou d'un webhook, sous le texte du message. -->
<script lang="ts">
  import type { Attachment, Id, Rich } from "../../api/types";
  import { ui } from "../../state/ui.svelte";
  import { fullDate } from "../../util/format";
  import ExternalLinkModal from "../chat/ExternalLinkModal.svelte";
  import ImageViewer from "../chat/ImageViewer.svelte";
  import Markdown from "../chat/Markdown.svelte";
  import RichPart from "./RichPart.svelte";
  let { rich, messageId, botId, channelId, serverId, attachments = [] }: { rich: Rich; messageId: Id; botId: Id; channelId: Id; serverId: Id | null; attachments?: Attachment[] } = $props();
  const file = (m?: string) => (m ? attachments.find((a) => `attachment://${a.name}` === m && a.preview) : undefined);
  const go = (href: string) => ui.openModal(ExternalLinkModal, { href });
</script>

<div class="rich">
  {#each rich.embeds ?? [] as e, i (i)}
    {@const thumb = file(e.thumbnail)}
    {@const image = file(e.image)}
    <article class="embed" style:border-left-color={e.color}>
      <div class="top">
        <div class="main">
          {#if e.author}<p class="author">{#if e.author.url}<button type="button" onclick={() => go(e.author!.url!)}>{e.author.name}</button>{:else}{e.author.name}{/if}</p>{/if}
          {#if e.title}<h4>{#if e.url}<button type="button" class="lk" onclick={() => go(e.url!)}>{e.title}</button>{:else}{e.title}{/if}</h4>{/if}
          {#if e.description}<div class="desc"><Markdown content={e.description} {serverId} /></div>{/if}
          {#if e.fields?.length}
            <dl>{#each e.fields as f, k (k)}<div class:inline={f.inline}><dt>{f.name}</dt><dd><Markdown content={f.value} {serverId} /></dd></div>{/each}</dl>
          {/if}
        </div>
        {#if thumb}<button type="button" class="thumb" aria-label={thumb.name} onclick={() => ui.openModal(ImageViewer, { images: [thumb], index: 0 })}><img src={thumb.preview!.url} alt="" /></button>{/if}
      </div>
      {#if image}<button type="button" class="image" aria-label={image.name} onclick={() => ui.openModal(ImageViewer, { images: [image], index: 0 })}><img src={image.preview!.url} alt="" /></button>{/if}
      {#if e.footer || e.timestamp}<p class="foot">{e.footer}{#if e.footer && e.timestamp}{" · "}{/if}{#if e.timestamp}{fullDate(e.timestamp)}{/if}</p>{/if}
    </article>
  {/each}
  {#each rich.components ?? [] as c, i (i)}<RichPart part={c} {messageId} {botId} {channelId} {serverId} {attachments} />{/each}
</div>

<style>
  .rich {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-width: 550px;
    margin-top: 4px;
  }
  .embed {
    padding: 12px 16px;
    border: 1px solid var(--line);
    border-left: 4px solid var(--line-input);
    border-radius: var(--r-8);
    background: var(--bg-card);
  }
  .top {
    display: flex;
    gap: 16px;
  }
  .main {
    flex: 1;
    min-width: 0;
  }
  .author,
  dt {
    font-size: var(--fs-14);
    font-weight: 500;
  }
  h4 {
    font-size: var(--fs-16);
    font-weight: 600;
  }
  .lk {
    font: inherit;
    text-align: left;
    color: var(--link);
  }
  .lk:hover,
  .author button:hover {
    text-decoration: underline;
  }
  .author button {
    font: inherit;
    color: inherit;
  }
  .desc,
  dd {
    font-size: var(--fs-14);
  }
  dd {
    margin: 0;
  }
  .desc {
    margin-top: 4px;
  }
  dl {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 16px;
    margin-top: 8px;
  }
  dl > div {
    flex: 1 1 100%;
    min-width: 0;
  }
  dl > .inline {
    flex: 1 1 28%;
  }
  .thumb {
    flex: none;
    width: 80px;
    height: 80px;
    overflow: hidden;
    border-radius: var(--r-8);
  }
  .image {
    display: block;
    max-width: 100%;
    margin-top: 12px;
    overflow: hidden;
    border-radius: var(--r-8);
  }
  img {
    display: block;
    width: 100%;
    height: 100%;
    max-height: 350px;
    object-fit: cover;
  }
  .image img {
    object-fit: contain;
  }
  .foot {
    margin-top: 8px;
    font-size: var(--fs-12);
    color: var(--text-muted);
  }
</style>
