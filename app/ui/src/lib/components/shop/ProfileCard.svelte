<!-- Ma carte de profil avec un style donné (essayage, sans interaction). -->
<script lang="ts">
  import { avatarOf } from "../../util/avatar";
  import type { ProfileStyle } from "../../api/types";
  import { core } from "../../state/core.svelte";
  import ProfileEffect from "../../decor/ProfileEffect.svelte";
  import StyledName from "../../decor/StyledName.svelte";
  import Markdown from "../chat/Markdown.svelte";
  import ProfileHeader from "../profile/ProfileHeader.svelte";
  import UserTag from "../user/UserTag.svelte";
  let { style }: { style: ProfileStyle } = $props();
  const me = $derived(core.me!);
</script>

<div class="card" style:--card-bg="var(--bg-elevated)" aria-hidden="true">
  <ProfileEffect decor={style} foot={false} />
  <ProfileHeader seed={me.username} avatar={avatarOf(me)} banner={me.banner?.url} bannerColor={me.bannerColor} status={core.status(me.userId)} decor={style} />
  <div class="body">
    <div class="name ellipsis"><StyledName name={me.displayName} decor={style} play="always" /></div>
    <p class="user"><UserTag username={me.username} tag={me.tag} />{#if me.pronouns}{" · " + me.pronouns}{/if}</p>
    {#if me.bio}<div class="bio"><Markdown content={me.bio} /></div>{/if}
  </div>
</div>

<style>
  .card {
    position: relative;
    isolation: isolate;
    width: 300px;
    height: 440px;
    border: 1px solid var(--line-menu);
    border-radius: var(--r-8);
    background: var(--bg-elevated);
    overflow: hidden;
    pointer-events: none;
  }
  .body {
    position: relative;
    z-index: 1;
    padding: 0 16px;
  }
  .name {
    font-size: var(--fs-20);
    font-weight: 600;
    line-height: calc(26px * var(--font-scale));
    color: var(--text-strong);
  }
  .user {
    margin-top: 2px;
    font-size: var(--fs-14);
  }
  .bio {
    margin-top: 12px;
    max-height: 90px;
    overflow: hidden;
  }
  .bio :global(.md) {
    font-size: var(--fs-14);
    line-height: calc(18px * var(--font-scale));
  }
</style>
