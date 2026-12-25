<!-- Qui parle en ce moment dans mes serveurs : une carte par salon vocal occupé, à faire défiler de côté. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { nav } from "../../state/nav.svelte";
  import { styleOf } from "../../decor/style.svelte";
  import { Volume2 } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";

  const rooms = $derived(
    core.servers
      .filter((s) => !s.separateIdentity && !s.muted)
      .flatMap((s) => s.channels.filter((c) => c.kind === "voice").map((c) => ({ s, c, people: (core.voice[c.id] ?? []).filter((v) => !core.isMe(v.userId)) })))
      .filter((r) => r.people.length)
      .map((r) => ({ ...r, live: r.people.find((v) => v.streaming) }))
      .sort((a, b) => Number(!!b.live) - Number(!!a.live) || b.people.length - a.people.length),
  );
  const names = (ids: string[], serverId: string) => (ids.length < 2 ? "" : ids.length === 2 ? "et " + core.displayName(ids[1], serverId) : `et ${ids.length - 1} autres`);
</script>

{#if rooms.length}
  <div class="strip" role="list" aria-label="En vocal en ce moment">
    {#each rooms as r (r.c.id)}
      {@const first = r.live ?? r.people[0]}
      {@const ids = [first, ...r.people.filter((p) => p !== first)].map((p) => p.userId)}
      <div role="listitem">
        <button type="button" class="card" onclick={() => nav.openChannel(r.s.id, r.c.id)}>
          <span class="room">
            {#if r.live}<span class="live">EN DIRECT</span>{/if}
            <Volume2 size={24} />
            <span class="ellipsis">{r.c.name}</span>
          </span>
          <span class="who">
            <Avatar src={core.avatarUrl(first.userId, r.s.id)} decor={core.asPersona(first.userId, r.s.id) ? undefined : styleOf(first.userId)} size={24} alt="" />
            <span class="n ellipsis">{core.displayName(first.userId, r.s.id)}</span>
            <span class="d ellipsis">{names(ids, r.s.id) || r.s.name}</span>
          </span>
        </button>
      </div>
    {/each}
  </div>
{/if}

<style>
  .strip {
    display: flex;
    gap: 9px;
    margin: 0 -8px 21px;
    padding: 0 16px;
    overflow-x: auto;
    scrollbar-width: none;
    overscroll-behavior-x: contain;
  }
  .card {
    display: flex;
    gap: 12px;
    width: 263px;
    height: max(87px, calc(87px * var(--font-scale)));
    padding: 7px 8px;
    border: 1px solid #27272a;
    border-radius: 16px;
    background: var(--bg-selected);
    text-align: left;
  }
  .card:active {
    background: var(--bg-tab-selected);
  }
  .room {
    position: relative;
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    width: 128px;
    padding: 0 8px;
    border-radius: 10px;
    background: var(--bg-chat);
    color: var(--interactive-normal);
    font-size: var(--fs-12);
  }
  .room > .ellipsis {
    max-width: 100%;
  }
  .live {
    position: absolute;
    left: 4px;
    top: 4px;
    padding: 0 6px;
    border-radius: 8px;
    background: var(--danger-strong);
    color: var(--white);
    font-size: 10px;
    font-weight: 600;
    line-height: 16px;
  }
  .who {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: center;
    gap: 3px;
  }
  .n,
  .d {
    max-width: 100%;
  }
  .n {
    margin-top: 2px;
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .d {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
    color: var(--text-muted);
  }
</style>
