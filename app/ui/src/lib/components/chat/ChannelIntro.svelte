<!-- Début de l'historique (salon, MP, groupe, fil). -->
<script lang="ts">
  import { avatarOf } from "../../util/avatar";
  import StyledName from "../../decor/StyledName.svelte";
  import { openChannelSettings } from "../../open";
  import { core } from "../../state/core.svelte";
  import { ui } from "../../state/ui.svelte";
  import { vp } from "../../state/viewport.svelte";
  import { ChevronRight, Hash, MessagesSquare, Pencil, Timer, Lock, UserPlus } from "../../icons";
  import ServerInviteModal from "../server/ServerInviteModal.svelte";
  import Avatar from "../ui/Avatar.svelte";
  import Button from "../ui/Button.svelte";
  import { getChat } from "./chatContext.svelte";
  import { userMenuItems } from "../../menus";
  import { ephemeralLabel, EPHEMERAL_NOTE } from "../../util/ephemeral";
  import UserTag from "../user/UserTag.svelte";
  import GroupIcon from "../ui/GroupIcon.svelte";
  import Starter from "../forum/Starter.svelte";

  const ctx = getChat();
  const other = $derived(ctx.dm ? core.dmOther(core.dm(ctx.dm.id) ?? ctx.dm) : undefined);
  const eph = $derived(ctx.dm ? core.dm(ctx.dm.id)?.ephemeralSeconds : core.channel(ctx.channel?.id)?.ephemeralSeconds);
</script>

<div class="intro">
  {#if ctx.thread}
    <span class="circle"><MessagesSquare size={36} /></span>
    <h1>{ctx.thread.name}</h1>
    <p>Commencé par <strong>{core.displayName(ctx.thread.ownerId, ctx.serverId)}</strong></p>
    {#if ctx.channel?.forum && ctx.serverId}
      <Starter channel={ctx.channel} serverId={ctx.serverId} rootId={ctx.thread.rootMessageId} threadId={ctx.thread.id} />
    {/if}
  {:else if ctx.dm && ctx.dm.kind === "dm" && other}
    <Avatar src={avatarOf(other)} decor={other.style} size={80} />
    <h1><StyledName name={other.displayName} decor={other.style} /></h1>
    <h2><UserTag username={other.username} tag={other.tag} copy /></h2>
    <p>C'est le début de l'historique de tes messages privés avec <strong>{other.displayName}</strong>. Rien ne quitte vos deux appareils en clair.</p>
    <div class="acts">
      {#if other.relationship === "friend"}
        <Button size="sm" variant="secondary" onclick={(e) => ui.openContextMenu(e, userMenuItems(other.userId), other.displayName)}>Options</Button>
      {/if}
    </div>
  {:else if ctx.dm}
    <GroupIcon dm={core.dm(ctx.dm.id) ?? ctx.dm} size={68} />
    <h1>{core.dmTitle(ctx.dm)}</h1>
    <p>Bienvenue au début du groupe <strong>{core.dmTitle(ctx.dm)}</strong>.</p>
  {:else if ctx.channel}
    <span class="circle">{#if ctx.channel.private}<Lock size={36} />{:else}<Hash size={40} />{/if}</span>
    <h1>Bienvenue dans #{ctx.channel.name} !</h1>
    <p>C'est le début du salon #{ctx.channel.name}.{#if ctx.channel.topic}{" " + ctx.channel.topic}{/if}</p>
    {#if vp.mobile && ctx.serverId}
      {@const server = core.server(ctx.serverId)}
      <div class="cards">
        {#if server && core.can(server.id, "CREATE_INVITE")}<button type="button" onclick={() => ui.openModal(ServerInviteModal, { server, channelId: ctx.channelId })}><UserPlus size={24} />Inviter des amis<ChevronRight size={24} /></button>{/if}
        {#if ctx.can("MANAGE_CHANNELS")}<button type="button" onclick={() => openChannelSettings(ctx.channel!.id)}><Pencil size={24} />Modifier le salon<ChevronRight size={24} /></button>{/if}
      </div>
    {:else if ctx.serverId && ctx.can("MANAGE_CHANNELS")}
      <button class="edit" type="button" onclick={() => openChannelSettings(ctx.channel!.id)}><Pencil size={16} /> Modifier le salon</button>
    {/if}
  {/if}
  {#if eph}
    <p class="eph"><Timer size={16} /> Messages éphémères : effacés chez tout le monde après {ephemeralLabel(eph)}. {EPHEMERAL_NOTE}</p>
  {/if}
</div>

<style>
  :global([data-mobile]) .intro {
    margin: 16px 12px 8px;
  }
  :global([data-mobile]) .circle {
    width: 64px;
    height: 64px;
    background: var(--m-page-card);
    color: var(--text-normal);
  }
  :global([data-mobile]) h1 {
    margin: 18px 0 8px;
    font-size: var(--fs-24);
    font-weight: 600;
    line-height: calc(30px * var(--font-scale));
    color: var(--text-normal);
  }
  :global([data-mobile]) p {
    line-height: calc(20px * var(--font-scale));
    color: var(--text-normal);
  }
  .cards {
    display: flex;
    flex-direction: column;
    gap: 9px;
    margin-top: 16px;
  }
  .cards button {
    display: flex;
    align-items: center;
    gap: 16px;
    height: 57px;
    padding: 0 16px;
    border: 1px solid #27272a;
    border-radius: var(--m-r);
    background: var(--bg-selected);
    font-size: var(--fs-16);
    font-weight: 600;
    color: var(--text-normal);
    text-align: left;
  }
  .cards button:active {
    background: var(--bg-tab-selected);
  }
  .cards :global(svg:last-child) {
    margin-left: auto;
    color: var(--interactive-normal);
  }
  .intro {
    margin: 16px 16px 8px;
    padding-top: 16px;
  }
  .circle {
    width: 68px;
    height: 68px;
    border-radius: 50%;
    background: var(--bg-tab-selected);
    color: var(--text-strong);
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: calc(28px * var(--font-scale));
    font-weight: 600;
  }
  h1 {
    margin: 8px 0;
    font-size: calc(32px * var(--font-scale));
    font-weight: 700;
    line-height: calc(40px * var(--font-scale));
    color: var(--text-strong);
  }
  h2 {
    margin: -4px 0 16px;
    font-size: var(--fs-20);
    font-weight: 500;
    color: var(--text-normal);
  }
  p {
    font-size: var(--fs-16);
    line-height: calc(22px * var(--font-scale));
    color: var(--text-muted);
  }
  strong {
    font-weight: 600;
    color: var(--text-normal);
  }
  .acts {
    display: flex;
    gap: 8px;
    margin-top: 16px;
  }
  .edit {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-top: 12px;
    font-size: var(--fs-14);
    font-weight: 500;
    color: var(--link);
  }
  .edit:hover {
    text-decoration: underline;
  }
  .eph {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 12px;
    font-size: var(--fs-14);
  }
</style>
