<script lang="ts">
  import { vp } from "../../state/viewport.svelte";
  import type { MdNode } from "../../util/markdown";
  import MdNodes from "./MdNodes.svelte";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { Hash } from "../../icons";

  let { nodes, serverId = null, jumbo = false }: { nodes: MdNode[]; serverId?: string | null; jumbo?: boolean } = $props();
  let revealed = $state<Record<number, boolean>>({});

  function openChannel(id: string) {
    const s = core.serverOfChannel(id);
    if (s) nav.openChannel(s.id, id);
  }
  /** Une date écrite par un bot (`<t:secondes:style>`), à l'heure de qui la lit. */
  function when(at: number, style: string) {
    const d = new Date(at);
    if (Number.isNaN(d.getTime())) return "date inconnue";
    if (style === "R") {
      const s = Math.round((at - core.now) / 1000);
      const unit = ([["year", 31_557_600], ["month", 2_629_800], ["day", 86_400], ["hour", 3600], ["minute", 60]] as const).find(([, n]) => Math.abs(s) >= n) ?? (["second", 1] as const);
      return new Intl.RelativeTimeFormat("fr", { numeric: "auto" }).format(Math.round(s / unit[1]), unit[0]);
    }
    const o: Record<string, Intl.DateTimeFormatOptions> = { t: { timeStyle: "short" }, T: { timeStyle: "medium" }, d: { dateStyle: "short" }, D: { dateStyle: "long" }, f: { dateStyle: "long", timeStyle: "short" }, F: { dateStyle: "full", timeStyle: "short" } };
    return new Intl.DateTimeFormat("fr", o[style]).format(d);
  }
  function roleOf(id: string) {
    return core.server(serverId)?.roles.find((r) => r.id === id);
  }
</script>

{#each nodes as n, i (i)}
  {#if n.t === "text"}{n.v}{:else if n.t === "emoji"}<span class="emoji e" class:jumbo>{n.v}</span>{:else if n.t === "br"}<br />{:else if n.t === "b"}<strong><MdNodes nodes={n.c} {serverId} /></strong>{:else if n.t === "i"}<em><MdNodes nodes={n.c} {serverId} /></em>{:else if n.t === "u"}<u><MdNodes nodes={n.c} {serverId} /></u>{:else if n.t === "s"}<s><MdNodes nodes={n.c} {serverId} /></s>{:else if n.t === "code"}<code class="inline">{n.v}</code>{:else if n.t === "codeblock"}<pre class="block"><code>{n.v}</code></pre>{:else if n.t === "spoiler"}<button
      type="button"
      class="spoiler"
      class:shown={revealed[i]}
      aria-label={revealed[i] ? undefined : vp.mobile ? "Divulgâcheur, appuyer pour afficher" : "Divulgâcheur, cliquer pour afficher"}
      onclick={() => (revealed[i] = true)}><span class="sp-inner"><MdNodes nodes={n.c} {serverId} /></span></button
    >{:else if n.t === "quote"}<blockquote><MdNodes nodes={n.c} {serverId} /></blockquote>{:else if n.t === "h"}{#if n.level === 1}<h1><MdNodes nodes={n.c} {serverId} /></h1>{:else if n.level === 2}<h2><MdNodes nodes={n.c} {serverId} /></h2>{:else}<h3><MdNodes nodes={n.c} {serverId} /></h3>{/if}{:else if n.t === "sub"}<small class="sub"><MdNodes nodes={n.c} {serverId} /></small>{:else if n.t === "list"}{#if n.ordered}<ol start={n.start}>{#each n.items as it, j (j)}<li><MdNodes nodes={it} {serverId} /></li>{/each}</ol>{:else}<ul>{#each n.items as it, j (j)}<li><MdNodes nodes={it} {serverId} /></li>{/each}</ul>{/if}{:else if n.t === "p"}<p><MdNodes nodes={n.c} {serverId} {jumbo} /></p>{:else if n.t === "link"}<a
      href={n.href}
      rel="noreferrer noopener"
      onclick={(e) => {
        e.preventDefault();
        ui.openLink(n.href);
      }}><MdNodes nodes={n.c} {serverId} /></a
    >{:else if n.t === "mention"}{#if n.kind === "user"}<button
        type="button"
        class="mention"
        onclick={(e) => ui.openProfile(n.id, e.currentTarget, "right", serverId)}>@{core.displayName(n.id, serverId)}</button
      >{:else if n.kind === "channel"}{@const c = core.channel(n.id) ?? core.threads[n.id]}<button type="button" class="mention ch" onclick={() => openChannel(n.id)}><Hash size={14} strokeWidth={2.5} />{c?.name ?? "salon-inconnu"}</button>{:else if n.kind === "role"}{@const r = roleOf(n.id)}<span class="mention" style:color={r?.color ?? undefined}>@{r?.name ?? "rôle-inconnu"}</span>{:else}<span class="mention">@{n.id}</span>{/if}{:else if n.t === "date"}<time class="date" title={when(n.at, "F")}>{when(n.at, n.style)}</time>{:else if n.t === "cemoji"}{@const e = core.customEmoji(n.id)}{#if e}<img class="ce" class:jumbo src={e.image.url} alt=":{n.name}:" title=":{n.name}:" draggable="false" />{:else}:{n.name}:{/if}{/if}
{/each}

<style>
  .e {
    font-size: 1.375em;
    line-height: 1;
    vertical-align: -0.2em;
  }
  .e.jumbo {
    font-size: calc(48px * var(--font-scale));
    line-height: calc(56px * var(--font-scale));
  }
  .ce {
    display: inline-block;
    width: 1.375em;
    height: 1.375em;
    vertical-align: bottom;
    object-fit: contain;
  }
  .ce.jumbo {
    width: 48px;
    height: 48px;
  }
  .date {
    padding: 0 2px;
    border-radius: 3px;
    background: var(--bg-code);
  }
  strong {
    font-weight: 700;
  }
  p {
    margin: 0;
  }
  code.inline {
    font-family: var(--font-code);
    font-size: 0.85em;
    line-height: 1.125rem;
    padding: 0.1em 0.3em;
    border-radius: 4px;
    background: var(--bg-code);
    border: 1px solid var(--line-input);
    white-space: pre-wrap;
  }
  pre.block {
    margin: 6px 0 0;
    padding: 8px 10px;
    max-width: 90%;
    border-radius: 4px;
    background: var(--bg-code);
    border: 1px solid var(--line-input);
    font-family: var(--font-code);
    font-size: calc(14px * var(--font-scale));
    line-height: calc(18px * var(--font-scale));
    color: var(--text-normal);
    white-space: pre-wrap;
    overflow-x: auto;
  }
  blockquote {
    margin: 0;
    padding: 0 8px 0 12px;
    border-left: 4px solid var(--interactive-muted);
    border-radius: 4px;
  }
  h1,
  h2,
  h3 {
    margin: 8px 0 0;
    font-weight: 700;
    line-height: 1.375;
    color: var(--text-strong);
  }
  h1 {
    font-size: calc(24px * var(--font-scale));
  }
  h2 {
    font-size: calc(20px * var(--font-scale));
  }
  h3 {
    font-size: calc(16px * var(--font-scale));
  }
  .sub {
    display: block;
    font-size: calc(13px * var(--font-scale));
    line-height: 1.11rem;
    color: var(--text-muted);
  }
  ul,
  ol {
    margin: 4px 0 0 16px;
    padding-left: 8px;
    white-space: normal;
  }
  ul {
    list-style: disc;
  }
  ol {
    list-style: decimal;
  }
  a {
    color: var(--link);
    word-break: break-all;
  }
  .mention {
    display: inline-flex;
    align-items: center;
    gap: 1px;
    padding: 0 2px;
    border-radius: 3px;
    background: var(--mention-bg);
    color: var(--mention-fg);
    font-weight: 500;
    font-size: inherit;
    line-height: inherit;
    vertical-align: baseline;
    cursor: pointer;
    transition: background-color 50ms ease-out;
  }
  .mention:hover {
    background: var(--mention-bg-hover);
    color: var(--white);
  }
  .mention.ch :global(svg) {
    align-self: center;
  }
  .spoiler {
    display: inline;
    padding: 0 2px;
    border-radius: 4px;
    background: var(--spoiler);
    color: transparent;
    font: inherit;
    cursor: pointer;
  }
  .spoiler:hover {
    background: var(--spoiler-hover);
  }
  .spoiler :global(*) {
    visibility: hidden;
  }
  .spoiler.shown {
    background: var(--bg-hover);
    color: inherit;
    cursor: text;
  }
  .spoiler.shown :global(*) {
    visibility: visible;
  }
</style>
