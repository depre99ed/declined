<!-- Membres d'un MP de groupe (panneau de droite). -->
<script lang="ts">
  import StyledName from "../../decor/StyledName.svelte";
  import { styleOf } from "../../decor/style.svelte";
  import type { DmChannel } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { tooltip } from "../../actions/tooltip";
  import { userMenuItems } from "../../menus";
  import { Crown } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import SecurityBadges from "../user/SecurityBadges.svelte";
  let { dm }: { dm: DmChannel } = $props();
</script>

<aside class="members scroll-thin" aria-label="Membres du groupe">
  <h3>Membres — {dm.memberIds.length}</h3>
  {#each dm.memberIds as id (id)}
    {@const u = core.user(id)}
    <button
      class="row"
      type="button"
      onclick={(e) => ui.openProfile(id, e.currentTarget, "left")}
      oncontextmenu={(e) => ui.openContextMenu(e, userMenuItems(id), core.displayName(id))}
    >
      <Avatar src={core.avatarUrl(id)} decor={styleOf(id)} size={32} status={core.status(id)} alt="" />
      <span class="name ellipsis"><StyledName name={core.displayName(id)} decor={styleOf(id)} /></span>
      {#if dm.ownerId === id}<span class="crown" use:tooltip={"Propriétaire du groupe"}><Crown size={14} /></span>{/if}
      {#if u}<SecurityBadges user={u} size={14} />{/if}
    </button>
  {/each}
</aside>

<style>
  .members {
    width: var(--members-w);
    padding: 0 8px 16px;
    border-left: 1px solid var(--line);
    background: var(--wash, none) var(--bg-sidebar);
  }
  h3 {
    padding: 24px 8px 8px;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--channel-default);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    height: 42px;
    margin-bottom: 2px;
    padding: 0 8px;
    border-radius: var(--r-8);
    text-align: left;
  }
  .row:hover {
    background: var(--bg-item-hover);
  }
  .name {
    font-size: var(--fs-16);
    font-weight: 500;
    color: var(--text-normal);
    min-width: 0;
  }
  .crown {
    display: flex;
    color: var(--status-idle);
  }
</style>
