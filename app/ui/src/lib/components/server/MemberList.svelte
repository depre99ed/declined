<!-- Liste des membres (capture 21) : groupes par rôle affiché séparément, puis En ligne, puis Hors ligne. -->
<script lang="ts">
  import Nameplate from "../../decor/Nameplate.svelte";
  import StyledName from "../../decor/StyledName.svelte";
  import { styleOf } from "../../decor/style.svelte";
  import type { Server, Member } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { userMenuItems } from "../../menus";
  import { Crown } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import SecurityBadges from "../user/SecurityBadges.svelte";
  import TimeoutMark from "../user/TimeoutMark.svelte";
  import EmojiGlyph from "../chat/EmojiGlyph.svelte";

  let { server, memberIds }: { server: Server; memberIds?: string[] } = $props();

  const groups = $derived.by(() => {
    const members = memberIds ? server.members.filter((m) => memberIds.includes(m.userId)) : server.members;
    const hoisted = server.roles.filter((r) => r.hoist && r.id !== server.id).sort((a, b) => b.position - a.position);
    const out: { id: string; title: string; members: Member[]; offline?: boolean }[] = hoisted.map((r) => ({ id: r.id, title: r.name, members: [] }));
    const online: Member[] = [];
    const offline: Member[] = [];
    for (const m of members) {
      if (core.status(m.userId) === "offline") {
        offline.push(m);
        continue;
      }
      const top = hoisted.find((r) => m.roleIds.includes(r.id));
      if (top) out.find((g) => g.id === top.id)!.members.push(m);
      else online.push(m);
    }
    const byName = (a: Member, b: Member) => core.displayName(a.userId, server.id).localeCompare(core.displayName(b.userId, server.id), "fr");
    out.push({ id: "online", title: "En ligne", members: online });
    out.push({ id: "offline", title: "Hors ligne", members: offline, offline: true });
    return out.filter((g) => g.members.length).map((g) => ({ ...g, members: g.members.sort(byName) }));
  });
</script>

<aside class="members scroll-thin" aria-label="Membres">
  {#each groups as g (g.id)}
    <h3>{g.title} — {g.members.length}</h3>
    <ul>
      {#each g.members as m (m.userId)}
        {@const u = core.user(m.userId)}
        {@const persona = core.asPersona(m.userId, server.id)}
        {@const color = core.roleColor(server.id, m.userId)}
        <li>
          <button
            class="row"
            class:offline={g.offline}
            class:active={ui.profile?.userId === m.userId}
            type="button"
            onclick={(e) => ui.openProfile(m.userId, e.currentTarget, "left", server.id)}
            oncontextmenu={(e) => ui.openContextMenu(e, userMenuItems(m.userId, { serverId: server.id }), core.displayName(m.userId, server.id))}
          >
            <Nameplate decor={persona ? undefined : styleOf(m.userId)} />
            <Avatar src={core.avatarUrl(m.userId, server.id)} decor={persona ? undefined : styleOf(m.userId)} size={32} status={g.offline ? null : core.status(m.userId)} alt="" />
            <span class="txt">
              <span class="name">
                <span class="ellipsis"><StyledName name={core.displayName(m.userId, server.id)} decor={persona ? undefined : styleOf(m.userId)} {color} color2={core.roleColor2(server.id, m.userId)} /></span>
                {#if server.ownerId === m.userId}<span class="crown" use:tooltip={"Propriétaire du serveur"}><Crown size={14} /></span>{/if}
                {#if u}<SecurityBadges user={u} size={14} />{/if}
                <TimeoutMark serverId={server.id} userId={m.userId} />
              </span>
              {#if !g.offline && !persona && (u?.customStatus || (core.isMe(m.userId) && core.me?.customStatus))}
                {@const cs = core.isMe(m.userId) ? core.me?.customStatus : u?.customStatus}
                <span class="sub ellipsis">{#if cs?.emoji}<EmojiGlyph emoji={cs.emoji} size={14} />{/if}{cs?.text}</span>
              {/if}
            </span>
          </button>
        </li>
      {/each}
    </ul>
  {/each}
</aside>

<style>
  .members {
    flex: none;
    width: var(--members-w);
    padding: 0 8px 16px 8px;
    border-left: 1px solid var(--line);
    background: var(--wash, none) var(--bg-sidebar);
  }
  h3 {
    padding: 24px 8px 4px;
    height: 44px;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--channel-default);
  }
  .row {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    height: 42px;
    margin-bottom: 2px;
    padding: 0 8px;
    border-radius: var(--r-8);
    text-align: left;
    color: var(--channel-default);
  }
  .row:hover,
  .row.active {
    background: var(--bg-item-hover);
  }
  .row.offline {
    opacity: 0.35;
  }
  .row.offline:hover {
    opacity: 1;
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
    font-size: var(--fs-16);
    font-weight: 500;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .crown {
    display: flex;
    color: var(--status-idle);
    flex: none;
  }
  .sub {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: var(--fs-12);
    line-height: calc(16px * var(--font-scale));
    color: var(--text-muted);
  }
</style>
