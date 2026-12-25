<!-- Boîte de réception : mentions récentes dans tous mes serveurs, et messages privés non lus. -->
<script lang="ts">
  import { styleOf } from "../../decor/style.svelte";
  import type { Message } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { ui } from "../../state/ui.svelte";
  import { messageTimestamp } from "../../util/format";
  import { plainText } from "../../util/markdown";
  import { Inbox, AtSign } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import EmptyState from "../ui/EmptyState.svelte";

  let { onpick = () => (ui.popout = null), bare = false }: { onpick?: () => void; /** Sans cadre ni titre : page du téléphone. */ bare?: boolean } = $props();

  // Le cœur regarde dans tous mes serveurs ; ce qui arrive pendant que c'est ouvert vient des salons chargés.
  let found = $state.raw<Message[]>([]);
  $effect(() => {
    core.backend.listMentions().then((l) => (found = l), () => {});
  });
  const mentions = $derived(
    [...new Map([...found, ...Object.values(core.channels).flatMap((c) => c.messages)].map((m) => [m.id, m])).values()]
      .filter((m) => m.mentionsMe && !core.isMe(m.authorId))
      .sort((a, b) => b.createdAt - a.createdAt)
      .slice(0, 30),
  );
  const unreadDms = $derived(core.dms.filter((d) => d.mentionCount > 0 && !d.isRequest));

  function where(channelId: string) {
    const dm = core.dm(channelId);
    if (dm) return core.dmTitle(dm);
    const c = core.channel(channelId);
    const s = core.serverOfChannel(channelId);
    return c ? `#${c.name} · ${s?.name ?? ""}` : "";
  }
  import { veil } from "../../privacy/veil.svelte";
</script>

<div class={["inbox", { bare }]}>
  <header><Inbox size={20} /><h2>Boîte de réception</h2></header>
  <div class="list scroll">
    {#each unreadDms as d (d.id)}
      <button class="row" type="button" onclick={() => { nav.openDm(d.id); onpick(); }}>
        <Avatar src={d.kind === "dm" ? core.avatarUrl(d.memberIds[0]) : undefined} size={32} />
        <div class="txt">
          <div class="who">{core.dmTitle(d)}</div>
          <div class="what">{d.mentionCount} nouveau{d.mentionCount > 1 ? "x" : ""} message{d.mentionCount > 1 ? "s" : ""}</div>
        </div>
      </button>
    {/each}
    {#each mentions as m (m.id)}
      <button class="row" type="button" onclick={() => { onpick(); nav.jumpTo(m.channelId, m.id); }}>
        <Avatar src={core.avatarUrl(m.authorId)} decor={styleOf(m.authorId)} size={32} />
        <div class="txt">
          <div class="who">{core.displayName(m.authorId)} <span class="when">{messageTimestamp(m.createdAt)}</span></div>
          <div class="where">{where(m.channelId)}</div>
          <div class="what ellipsis">{veil.on ? "Message masqué" : plainText(m.content, (n) => (n.t === "mention" && n.kind === "user" ? "@" + core.displayName(n.id) : undefined))}</div>
        </div>
      </button>
    {/each}
    {#if !mentions.length && !unreadDms.length}
      <EmptyState icon={AtSign} title="Rien de nouveau" text="Les mentions et les nouveaux messages privés apparaîtront ici." />
    {/if}
  </div>
</div>

<style>
  .inbox {
    width: 480px;
    max-height: 70vh;
    display: flex;
    flex-direction: column;
    background: var(--bg-elevated);
    border: 1px solid var(--line-menu);
    border-radius: var(--r-8);
    box-shadow: var(--shadow-high);
  }
  .inbox.bare {
    width: 100%;
    max-height: none;
    border: 0;
    border-radius: 0;
    background: none;
    box-shadow: none;
  }
  .inbox.bare header {
    display: none;
  }
  .inbox.bare .list {
    padding: 0;
    overflow: visible;
  }
  .inbox.bare .row {
    padding: 10px 16px;
    border-radius: 0;
  }
  .inbox.bare .row:active {
    background: var(--bg-selected);
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 16px;
    border-bottom: 1px solid var(--line-menu);
    color: var(--interactive-normal);
  }
  h2 {
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-strong);
  }
  .list {
    padding: 8px;
    min-height: 120px;
  }
  .row {
    display: flex;
    gap: 12px;
    width: 100%;
    padding: 8px;
    border-radius: var(--r-8);
    text-align: left;
  }
  .row:hover {
    background: var(--bg-menu-hover);
  }
  .txt {
    min-width: 0;
    flex: 1;
  }
  .who {
    font-weight: 600;
    font-size: var(--fs-14);
    color: var(--text-strong);
  }
  .when,
  .where {
    font-size: var(--fs-12);
    color: var(--text-faint);
    font-weight: 400;
  }
  .what {
    font-size: var(--fs-14);
    color: var(--text-normal);
  }
</style>
