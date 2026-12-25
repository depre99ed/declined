<!-- La cloche : demandes d'ami, conversations non lues, mentions. -->
<script lang="ts">
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { avatarOf } from "../../util/avatar";
  import { openUserSettings } from "../../open";
  import { Check, Settings, X } from "../../icons";
  import Avatar from "../ui/Avatar.svelte";
  import StyledName from "../../decor/StyledName.svelte";
  import UserTag from "../user/UserTag.svelte";
  import VerifyModal from "../verify/VerifyModal.svelte";
  import InboxPopout from "../layout/InboxPopout.svelte";
  import Page from "./Page.svelte";
  let { onclose }: { onclose: () => void } = $props();
  const asks = $derived(Object.values(core.users).filter((u) => u.relationship === "pending_in"));
</script>

{#snippet action()}
  <button type="button" class="set" aria-label="Réglages des notifications" onclick={() => openUserSettings("notifications")}><Settings size={22} /></button>
{/snippet}

<Page title="Notifications" left {onclose} {action}>
  <div class="body scroll">
    {#if asks.length}
      <h3>Demandes d'ami — {asks.length}</h3>
      {#each asks as u (u.userId)}
        <div class="ask">
          <Avatar src={avatarOf(u)} decor={u.style} size={40} alt="" />
          <span class="t"><span class="n ellipsis"><StyledName name={u.displayName} decor={u.style} /></span><span class="u"><UserTag username={u.username} tag={u.tag} /></span></span>
          <button type="button" class="ok" aria-label="Accepter {u.displayName}" onclick={() => ui.openModal(VerifyModal, { mode: "accept", userId: u.userId })}><Check size={20} /></button>
          <button type="button" aria-label="Refuser {u.displayName}" onclick={() => core.backend.declineFriendRequest({ userId: u.userId })}><X size={20} /></button>
        </div>
      {/each}
    {/if}
    <InboxPopout onpick={() => ui.reset()} bare />
  </div>
</Page>

<style>
  .set {
    color: var(--interactive-normal) !important;
  }
  .body {
    flex: 1;
    min-height: 0;
    padding: 8px 0 calc(24px + var(--safe-b));
  }
  h3 {
    padding: 12px 16px 4px;
    font-size: var(--fs-14);
    font-weight: 600;
    color: var(--interactive-normal);
  }
  .ask {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 64px;
    padding: 8px 16px;
  }
  .t {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .n {
    font-size: var(--fs-16);
    font-weight: 600;
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .u {
    font-size: var(--fs-14);
    color: var(--text-muted);
  }
  .ask button {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 44px;
    border-radius: 50%;
    background: var(--bg-selected);
    color: var(--text-normal);
  }
  .ask .ok {
    background: #248046;
    color: var(--white);
  }
</style>
