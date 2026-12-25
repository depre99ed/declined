<!-- Membres d'un salon, d'un fil ou d'un groupe : une carte par rôle affiché à part, puis en ligne, puis hors ligne. -->
<script lang="ts">
  import type { DmChannel, Server } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { styleOf } from "../../decor/style.svelte";
  import { userMenuItems } from "../../menus";
  import { memberGroups } from "../server/memberGroups";
  import { Crown } from "../../icons";
  import StyledName from "../../decor/StyledName.svelte";
  import Nameplate from "../../decor/Nameplate.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import EmojiGlyph from "../chat/EmojiGlyph.svelte";
  import SecurityBadges from "../user/SecurityBadges.svelte";
  import TimeoutMark from "../user/TimeoutMark.svelte";

  let { server, dm, memberIds, query = "" }: { server?: Server; dm?: DmChannel; memberIds?: string[]; query?: string } = $props();
  const q = $derived(query.trim().toLowerCase());
  const match = (id: string) => !q || (core.displayName(id, server?.id) + " " + (core.user(id)?.username ?? core.me?.username ?? "")).toLowerCase().includes(q);
  const groups = $derived.by(() => {
    if (server) return memberGroups(server, memberIds).map((g) => ({ id: g.id, title: g.title, offline: g.offline, ids: g.members.map((m) => m.userId).filter(match) })).filter((g) => g.ids.length);
    const ids = dm ? (dm.kind === "dm" ? [core.me!.userId, ...dm.memberIds] : dm.memberIds) : [];
    return [{ id: "all", title: "Membres", offline: false, ids: ids.filter(match) }];
  });
  const owner = $derived(server?.ownerId ?? dm?.ownerId);
</script>

{#each groups as g (g.id)}
  <h3 class="m-title">{g.title} — {g.ids.length}</h3>
  <div class="m-group">
    {#each g.ids as id (id)}
      {@const u = core.user(id)}
      {@const persona = !!server && core.asPersona(id, server.id)}
      {@const cs = persona || g.offline ? undefined : core.isMe(id) ? core.me?.customStatus : u?.customStatus}
      <button
        type="button"
        class={["m-row", { offline: g.offline }]}
        onclick={(e) => ui.openProfile(id, e.currentTarget, "left", server?.id)}
        oncontextmenu={(e) => ui.openContextMenu(e, userMenuItems(id, { serverId: server?.id }), core.displayName(id, server?.id), { title: core.displayName(id, server?.id), image: core.avatarUrl(id, server?.id), round: true })}
      >
        <Nameplate decor={persona ? undefined : styleOf(id)} height={56} />
        <Avatar src={core.avatarUrl(id, server?.id)} decor={persona ? undefined : styleOf(id)} size={32} status={g.offline ? null : core.status(id)} alt="" />
        <span class="txt">
          <span class="name">
            <span class="ellipsis"><StyledName name={core.displayName(id, server?.id)} decor={persona ? undefined : styleOf(id)} color={server ? core.roleColor(server.id, id) : null} color2={server ? core.roleColor2(server.id, id) : null} /></span>
            {#if owner === id}<span class="crown" role="img" aria-label="Propriétaire"><Crown size={14} /></span>{/if}
            {#if u}<SecurityBadges user={u} size={14} />{/if}
            {#if server}<TimeoutMark serverId={server.id} userId={id} />{/if}
          </span>
          {#if cs?.text || cs?.emoji}<span class="sub">{#if cs.emoji}<EmojiGlyph emoji={cs.emoji} size={14} />{/if}<span class="ellipsis">{cs.text}</span></span>{/if}
        </span>
      </button>
    {/each}
  </div>
{:else}
  <p class="none">Personne ne correspond à « {query} ».</p>
{/each}

<style>
  .m-row {
    isolation: isolate;
    gap: 12px;
    padding: 8px 12px;
  }
  .offline > :global(:not(.plate)) {
    opacity: 0.45;
  }
  .txt {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    font-weight: 600;
  }
  .crown {
    flex: none;
    display: flex;
    color: var(--warning);
  }
  .sub {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    font-size: var(--fs-12);
    font-weight: 400;
    line-height: calc(16px * var(--font-scale));
    color: var(--interactive-normal);
  }
  .none {
    padding: 48px 16px;
    font-size: var(--fs-14);
    text-align: center;
    color: var(--text-muted);
  }
</style>
