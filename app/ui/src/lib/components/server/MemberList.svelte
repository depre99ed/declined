<!-- Liste des membres (capture 21) : groupes par rôle affiché séparément, puis En ligne, puis Hors ligne. -->
<script lang="ts">
  import Nameplate from "../../decor/Nameplate.svelte";
  import StyledName from "../../decor/StyledName.svelte";
  import { styleOf } from "../../decor/style.svelte";
  import type { Server } from "../../api/types";
  import { memberGroups } from "./memberGroups";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { userMenuItems } from "../../menus";
  import { Crown } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import BotTag from "../user/BotTag.svelte";
  import SecurityBadges from "../user/SecurityBadges.svelte";
  import TimeoutMark from "../user/TimeoutMark.svelte";
  import EmojiGlyph from "../chat/EmojiGlyph.svelte";

  let { server, memberIds }: { server: Server; memberIds?: string[] } = $props();

  const groups = $derived(memberGroups(server, memberIds));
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
                <BotTag userId={m.userId} serverId={server.id} />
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
