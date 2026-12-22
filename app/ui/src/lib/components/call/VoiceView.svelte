<!-- Salon vocal : aperçu avant d'entrer (capture 10), puis la scène de l'appel (capture 5). -->
<script lang="ts">
  import { styleOf } from "../../decor/style.svelte";
  import type { Channel, Server } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { call } from "../../call/call.svelte";
  import { MessageCircle, Volume2, Monitor } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import IconButton from "../ui/IconButton.svelte";
  import CallStage from "./CallStage.svelte";
  import VoiceChatPanel from "./VoiceChatPanel.svelte";

  let { server, channel }: { server: Server; channel: Channel } = $props();
  let chat = $state(false);
  const canRead = $derived(core.canIn(channel.id, "READ_HISTORY"));
  const inside = $derived(call.isIn(channel.id));
  const states = $derived(core.voice[channel.id] ?? []);
  const names = $derived(states.map((s) => core.displayName(s.userId, server.id)));
  const full = $derived(channel.userLimit > 0 && states.length >= channel.userLimit && !core.canIn(channel.id, "MOVE_MEMBERS"));
  const allowed = $derived(core.canIn(channel.id, "CONNECT"));
  const excluded = $derived(!!core.me && !!core.timeoutUntil(server.id, core.me.userId));
  const summary = $derived(
    names.length === 0
      ? "Personne n'est dans ce salon pour l'instant."
      : names.length <= 2
        ? `${names.join(" et ")} ${names.length > 1 ? "sont" : "est"} actuellement dans le salon vocal.`
        : `${names.slice(0, 2).join(", ")} et ${names.length - 2} autre${names.length > 3 ? "s" : ""} sont actuellement dans le salon vocal.`,
  );
  const shown = $derived(states.length > 4 ? states.slice(0, 3) : states);
  const tint = (id: string) => (core.isMe(id) ? core.me?.bannerColor : core.user(id)?.bannerColor) ?? "var(--tile)";
</script>

<header class="hdr">
  <Volume2 size={20} />
  <h1>{channel.name}</h1>
  <span class="sp"></span>
  <IconButton icon={MessageCircle} label={chat ? "Masquer la discussion" : "Afficher la discussion"} active={chat} disabled={!canRead} onclick={() => (chat = !chat)} />
</header>

<div class="body">
<div class="main">
{#if inside}
  <CallStage {server} />
{:else}
  <div class="preview">
    {#if states.length}
      <div class="tiles" class:one={states.length === 1}>
        {#each shown as s (s.userId)}
          <div class="tile" style:background={tint(s.userId)}>
            <Avatar src={core.avatarUrl(s.userId)} decor={styleOf(s.userId)} size={40} alt={core.displayName(s.userId, server.id)} />
            {#if s.streaming}<span class="mark"><Monitor size={14} fill="currentColor" /></span>{/if}
          </div>
        {/each}
        {#if states.length > 4}<div class="tile more tabular">+{states.length - 3}</div>{/if}
      </div>
    {/if}
    <h2>{channel.name}</h2>
    <p>{summary}</p>
    <button class="join" type="button" disabled={full || !allowed || call.joining !== null} aria-busy={call.joining === channel.id} onclick={() => call.joinChannel(channel.id)}>
      {excluded ? "Tu es exclu temporairement" : !allowed ? "Tu n'as pas la permission de rejoindre ce salon" : full ? "Salon complet" : call.joining === channel.id ? "Connexion…" : "Rejoindre le salon vocal"}
    </button>
  </div>
{/if}
</div>
{#if chat && canRead}
  {#key channel.id}<VoiceChatPanel {server} {channel} onclose={() => (chat = false)} />{/key}
{/if}
</div>

<style>
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .hdr {
    flex: none;
    height: calc(var(--header-h) + 1px);
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 16px;
    color: var(--interactive-normal);
  }
  h1 {
    font-size: var(--fs-16);
    font-weight: 500;
    color: var(--text-normal);
  }
  .sp {
    flex: 1;
  }
  .preview {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 24px 24px 48px;
    text-align: center;
  }
  .tiles {
    --tile: color-mix(in srgb, var(--bg-app) 88%, #fff); /* #1f1f1f sur le thème noir, comme la référence */
    display: grid;
    grid-template-columns: repeat(2, 160px);
    gap: 8px;
    margin-bottom: 32px;
  }
  .tiles.one {
    grid-template-columns: 160px;
  }
  .tile {
    position: relative;
    height: 90px;
    border-radius: var(--r-8);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .more {
    background: var(--tile);
    font-size: var(--fs-16);
    font-weight: 500;
    color: var(--text-normal);
  }
  .mark {
    position: absolute;
    right: 8px;
    bottom: 8px;
    color: var(--white);
  }
  h2 {
    font-size: calc(32px * var(--font-scale));
    font-weight: 600;
    line-height: 1.25;
    color: var(--text-strong);
  }
  p {
    font-size: var(--fs-14);
    color: var(--text-normal);
  }
  .join {
    margin-top: 16px;
    height: 40px;
    padding: 0 16px;
    border-radius: var(--r-8);
    background: var(--white);
    color: #000;
    font-size: var(--fs-16);
    font-weight: 500;
    transition: background-color var(--t-fast) var(--ease);
  }
  .join:hover:not(:disabled) {
    background: #e0e0e3;
  }
  .join:disabled {
    opacity: 0.6;
  }
</style>
